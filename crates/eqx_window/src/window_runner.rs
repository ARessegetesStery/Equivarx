//! Dedicated `winit`-backed [`Runner`] implementation and primary window state.

use std::num::NonZeroU8;
use std::sync::Arc;

use eqx_core::app::App;
use eqx_core::events::EventTracker;
use eqx_core::exit::AppExit;
use eqx_core::resources::{Resource, ResourcePermission};
use eqx_core::runner::Runner;
use eqx_utils::input::{
    CursorMoved, KeyboardInput, KeyboardState, MouseButtonInput, MouseMotion, MouseState,
    MouseWheel,
};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{DeviceEvent, DeviceId, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
#[cfg(target_os = "windows")]
use winit::platform::windows::WindowAttributesExtWindows;
use winit::window::{Window as WinitWindow, WindowId};

use crate::events::{
    CursorCaptureRequest, CursorCaptureState, CursorGrabMode, WindowCloseRequested, WindowFocused,
    WindowResized, WindowScaleFactorChanged,
};
use crate::winit_event_bridge;

const ERROR_EXIT_CODE: NonZeroU8 = NonZeroU8::MIN;

/// Startup configuration for the primary OS window created by [`WindowRunner`].
///
/// Dimensions are expressed in physical pixels so requested extents match
/// [`WindowResized`], [`PrimaryWindow::inner_size`], and GPU render target sizes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowConfig {
    /// Initial window title.
    pub title: String,
    /// Initial inner client-area width in physical pixels.
    pub width: u32,
    /// Initial inner client-area height in physical pixels.
    pub height: u32,
    /// Whether the user may resize the window.
    pub resizable: bool,
    /// Whether an OS close request automatically emits [`AppExit::Success`] and exits.
    pub close_on_request: bool,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            title: "Equivarx".to_owned(),
            width: 1280,
            height: 720,
            resizable: true,
            close_on_request: true,
        }
    }
}

impl WindowConfig {
    /// Sets the initial window title.
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// Sets the initial inner client-area size in physical pixels.
    pub fn with_size(mut self, width: u32, height: u32) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    /// Sets whether the window can be resized by the user.
    pub fn with_resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    /// Sets whether an OS close request triggers immediate clean shutdown.
    pub fn with_close_on_request(mut self, close_on_request: bool) -> Self {
        self.close_on_request = close_on_request;
        self
    }
}

/// `Runner`-owned read-only resource exposing `winit`-free queries for the
/// primary OS window.
///
/// Live during [`eqx_core::module::Module::init`] and
/// [`eqx_core::module::Module::update`] while [`WindowRunner`] owns the event
/// loop; removed before [`WindowRunner`] returns so the OS window is destroyed
/// before [`App::run`] finishes.
pub struct PrimaryWindow {
    window: Arc<WinitWindow>,
    focused: bool,
}

impl PrimaryWindow {
    pub(crate) fn new(window: Arc<WinitWindow>, focused: bool) -> Self {
        Self { window, focused }
    }

    /// Returns the window's inner client-area dimensions `(width, height)` in
    /// physical pixels.
    pub fn inner_size(&self) -> (u32, u32) {
        let size = self.window.inner_size();
        (size.width, size.height)
    }

    /// Returns the window's inner client-area width in physical pixels.
    pub fn width(&self) -> u32 {
        self.window.inner_size().width
    }

    /// Returns the window's inner client-area height in physical pixels.
    pub fn height(&self) -> u32 {
        self.window.inner_size().height
    }

    /// Returns the window's OS DPI scale factor (physical pixels per logical point).
    pub fn scale_factor(&self) -> f64 {
        self.window.scale_factor()
    }

    /// Returns `true` while the primary window currently holds OS input focus.
    pub fn is_focused(&self) -> bool {
        self.focused
    }

    pub(crate) fn winit_window(&self) -> &Arc<WinitWindow> {
        &self.window
    }

    pub(crate) fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }
}

impl Resource for PrimaryWindow {}

/// Pluggable [`Runner`] hosting a primary OS window via `winit`'s event loop.
///
/// Translates OS window and device events into engine-native events and
/// persistent input resources, drives [`App::tick`] on each redraw, and drains
/// [`CursorCaptureRequest`] events after each tick.
pub struct WindowRunner {
    config: WindowConfig,
}

impl WindowRunner {
    /// Creates a new windowed runner configured by `config`.
    pub fn new(config: WindowConfig) -> Self {
        Self { config }
    }
}

impl Runner for WindowRunner {
    fn run(self: Box<Self>, app: &mut App) -> AppExit {
        if app.module_count() == 0 {
            log::warn!("WindowRunner started with zero registered modules; exiting immediately");
            return AppExit::Success;
        }

        let event_loop = match EventLoop::new() {
            Ok(event_loop) => event_loop,
            Err(err) => {
                log::error!("Failed to create winit event loop: {err}");
                return AppExit::Error(ERROR_EXIT_CODE);
            }
        };

        let close_on_request = self.config.close_on_request;
        let mut handler = WinitAppHandler {
            app,
            config: self.config,
            driver: RunnerDriver::new(close_on_request),
            window: None,
        };

        let loop_result = event_loop.run_app(&mut handler);
        let mut exit = handler.driver.exit;
        drop(handler);

        // Drop the runner's PrimaryWindow resource so no Arc<WinitWindow>
        // lingers in AppContext after App::run finishes.
        let _ = app.context_mut().remove_resource::<PrimaryWindow>();

        if let Err(err) = loop_result {
            log::error!("winit event loop failed: {err}");
            merge_exit(&mut exit, AppExit::Error(ERROR_EXIT_CODE));
        }

        if let Some(app_exit) = app.exit_status() {
            merge_exit(&mut exit, app_exit);
        }

        exit.unwrap_or(AppExit::Success)
    }
}

/// Pure crate-internal state machine driving input/window events, ticks, and
/// cursor capture against [`App`], kept separate from [`EventLoop`] so headless
/// tests can verify runner behavior deterministically.
struct RunnerDriver {
    is_focused: bool,
    close_on_request: bool,
    cursor_capture_tracker: EventTracker<CursorCaptureRequest>,
    exit: Option<AppExit>,
}

impl RunnerDriver {
    fn new(close_on_request: bool) -> Self {
        Self {
            is_focused: false,
            close_on_request,
            cursor_capture_tracker: EventTracker::new(),
            exit: None,
        }
    }

    fn record_exit(&mut self, incoming: AppExit) {
        merge_exit(&mut self.exit, incoming);
    }

    fn insert_input_and_capture_resources(&mut self, app: &mut App) -> Result<(), AppExit> {
        let ctx = app.context_mut();
        if let Err(err) = ctx.insert_resource(KeyboardState::new(), ResourcePermission::ReadOnly) {
            log::error!("WindowRunner failed to insert KeyboardState resource: {err}");
            let exit = AppExit::Error(ERROR_EXIT_CODE);
            self.record_exit(exit);
            return Err(exit);
        }
        if let Err(err) = ctx.insert_resource(MouseState::new(), ResourcePermission::ReadOnly) {
            log::error!("WindowRunner failed to insert MouseState resource: {err}");
            let exit = AppExit::Error(ERROR_EXIT_CODE);
            self.record_exit(exit);
            return Err(exit);
        }
        if let Err(err) =
            ctx.insert_resource(CursorCaptureState::default(), ResourcePermission::ReadOnly)
        {
            log::error!("WindowRunner failed to insert CursorCaptureState resource: {err}");
            let exit = AppExit::Error(ERROR_EXIT_CODE);
            self.record_exit(exit);
            return Err(exit);
        }
        Ok(())
    }

    fn init_modules(&mut self, app: &mut App) -> Option<AppExit> {
        app.init_modules();
        if let Some(exit) = app.exit_status() {
            self.record_exit(exit);
        }
        self.exit
    }

    fn handle_keyboard_input(&mut self, app: &mut App, event: KeyboardInput) {
        let ctx = app.context_mut();
        ctx.send_event(event);
        if let Ok(Some(keyboard)) = ctx.resource_mut::<KeyboardState>() {
            keyboard.handle_event(event);
        }
    }

    fn handle_mouse_button(&mut self, app: &mut App, event: MouseButtonInput) {
        let ctx = app.context_mut();
        ctx.send_event(event);
        if let Ok(Some(mouse)) = ctx.resource_mut::<MouseState>() {
            mouse.handle_button_event(event);
        }
    }

    fn handle_cursor_moved(&mut self, app: &mut App, event: CursorMoved) {
        let ctx = app.context_mut();
        ctx.send_event(event);
        if let Ok(Some(mouse)) = ctx.resource_mut::<MouseState>() {
            mouse.handle_cursor_moved(event);
        }
    }

    fn handle_cursor_left(&mut self, app: &mut App) {
        if let Ok(Some(mouse)) = app.context_mut().resource_mut::<MouseState>() {
            mouse.clear_position();
        }
    }

    fn handle_mouse_motion(&mut self, app: &mut App, event: MouseMotion) {
        if !self.is_focused {
            return;
        }
        let ctx = app.context_mut();
        ctx.send_event(event);
        if let Ok(Some(mouse)) = ctx.resource_mut::<MouseState>() {
            mouse.handle_motion(event);
        }
    }

    fn handle_mouse_wheel(&mut self, app: &mut App, event: MouseWheel) {
        let ctx = app.context_mut();
        ctx.send_event(event);
        if let Ok(Some(mouse)) = ctx.resource_mut::<MouseState>() {
            mouse.handle_wheel(event);
        }
    }

    fn handle_window_resized(&mut self, app: &mut App, event: WindowResized) {
        app.context_mut().send_event(event);
    }

    fn handle_window_focused(&mut self, app: &mut App, event: WindowFocused) {
        self.is_focused = event.focused;
        let ctx = app.context_mut();
        ctx.send_event(event);
        if let Ok(Some(primary)) = ctx.resource_mut::<PrimaryWindow>() {
            primary.set_focused(event.focused);
        }
        if !event.focused {
            if let Ok(Some(keyboard)) = ctx.resource_mut::<KeyboardState>() {
                keyboard.clear();
            }
            if let Ok(Some(mouse)) = ctx.resource_mut::<MouseState>() {
                mouse.clear();
            }
        }
    }

    fn handle_scale_factor_changed(&mut self, app: &mut App, event: WindowScaleFactorChanged) {
        app.context_mut().send_event(event);
    }

    fn handle_close_requested(&mut self, app: &mut App) -> bool {
        let ctx = app.context_mut();
        ctx.send_event(WindowCloseRequested::new());
        if self.close_on_request {
            ctx.send_event(AppExit::Success);
            self.record_exit(AppExit::Success);
            true
        } else {
            false
        }
    }

    fn tick_frame<F>(&mut self, app: &mut App, mut apply_cursor_capture: F) -> Option<AppExit>
    where
        F: FnMut(CursorGrabMode, bool) -> Result<(), String>,
    {
        if let Some(exit) = app.tick() {
            self.record_exit(exit);
        }

        let requests = app
            .context()
            .collect_events(&mut self.cursor_capture_tracker);
        if let Some(&req) = requests.last() {
            let grab_result = apply_cursor_capture(req.mode, req.visible);
            if let Ok(Some(capture)) = app.context_mut().resource_mut::<CursorCaptureState>() {
                match grab_result {
                    Ok(()) => capture.mode = req.mode,
                    Err(err) => {
                        log::warn!("Failed to set cursor grab mode {:?}: {err}", req.mode);
                    }
                }
                capture.visible = req.visible;
            }
        }

        let ctx = app.context_mut();
        if let Ok(Some(keyboard)) = ctx.resource_mut::<KeyboardState>() {
            keyboard.clear_transitions();
        }
        if let Ok(Some(mouse)) = ctx.resource_mut::<MouseState>() {
            mouse.clear_transitions();
        }

        if let Some(exit) = app.exit_status() {
            self.record_exit(exit);
        }

        self.exit
    }
}

struct WinitAppHandler<'a> {
    app: &'a mut App,
    config: WindowConfig,
    driver: RunnerDriver,
    window: Option<Arc<WinitWindow>>,
}

impl ApplicationHandler for WinitAppHandler<'_> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() || self.driver.exit.is_some() {
            return;
        }

        let attributes = WinitWindow::default_attributes()
            .with_title(self.config.title.clone())
            .with_inner_size(PhysicalSize::new(self.config.width, self.config.height))
            .with_resizable(self.config.resizable);
        // Disable the Win32 GDI redirection bitmap so live drag-resize does not
        // flash a white GDI backdrop while the swapchain catches up.
        #[cfg(target_os = "windows")]
        let attributes = attributes.with_no_redirection_bitmap(true);

        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(err) => {
                log::error!("Failed to create primary window: {err}");
                self.driver.record_exit(AppExit::Error(ERROR_EXIT_CODE));
                event_loop.exit();
                return;
            }
        };

        let initial_focused = window.has_focus();

        if let Err(err) = self.app.context_mut().insert_resource(
            PrimaryWindow::new(Arc::clone(&window), initial_focused),
            ResourcePermission::ReadOnly,
        ) {
            log::error!("WindowRunner failed to insert PrimaryWindow resource: {err}");
            self.driver.record_exit(AppExit::Error(ERROR_EXIT_CODE));
            event_loop.exit();
            return;
        }

        if self
            .driver
            .insert_input_and_capture_resources(self.app)
            .is_err()
        {
            event_loop.exit();
            return;
        }

        self.driver.is_focused = initial_focused;

        if self.driver.init_modules(self.app).is_some() {
            event_loop.exit();
            return;
        }

        self.window = Some(window);
        if let Some(window) = self.window.as_ref() {
            window.request_redraw();
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        if self.driver.exit.is_some() {
            return;
        }
        let Some(window) = self.window.as_ref() else {
            return;
        };
        if window_id != window.id() {
            return;
        }

        match event {
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                if let Some(native) = winit_event_bridge::translate_key_event(&event, is_synthetic)
                {
                    self.driver.handle_keyboard_input(self.app, native);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let native = MouseButtonInput::new(
                    winit_event_bridge::translate_mouse_button(button),
                    winit_event_bridge::translate_button_state(state),
                );
                self.driver.handle_mouse_button(self.app, native);
            }
            WindowEvent::CursorMoved { position, .. } => {
                let native = winit_event_bridge::translate_cursor_moved(position);
                self.driver.handle_cursor_moved(self.app, native);
            }
            WindowEvent::CursorLeft { .. } => {
                self.driver.handle_cursor_left(self.app);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let native = winit_event_bridge::translate_scroll_delta(delta);
                self.driver.handle_mouse_wheel(self.app, native);
            }
            WindowEvent::Resized(size) => {
                let native = winit_event_bridge::translate_window_resized(size);
                self.driver.handle_window_resized(self.app, native);
                window.request_redraw();
            }
            WindowEvent::Focused(focused) => {
                let native = winit_event_bridge::translate_window_focused(focused);
                self.driver.handle_window_focused(self.app, native);
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                let native = winit_event_bridge::translate_window_scale_factor(scale_factor);
                self.driver.handle_scale_factor_changed(self.app, native);
            }
            WindowEvent::CloseRequested => {
                if self.driver.handle_close_requested(self.app) {
                    event_loop.exit();
                }
            }
            WindowEvent::RedrawRequested => {
                let exit = self.driver.tick_frame(self.app, |mode, visible| {
                    let grab_res = window
                        .set_cursor_grab(winit_event_bridge::translate_cursor_grab_mode(mode))
                        .map_err(|err| err.to_string());
                    window.set_cursor_visible(visible);
                    grab_res
                });

                if exit.is_some() {
                    event_loop.exit();
                } else {
                    // Pause continuous redraws while minimized (0 x 0) so the CPU
                    // does not spin unthrottled when surface presentation is skipped;
                    // WindowEvent::Resized wakes the loop back up on restore.
                    let size = window.inner_size();
                    if size.width > 0 && size.height > 0 {
                        window.request_redraw();
                    }
                }
            }
            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        if self.window.is_none() || self.driver.exit.is_some() {
            return;
        }
        if let DeviceEvent::MouseMotion { delta } = event {
            let native = winit_event_bridge::translate_mouse_motion(delta);
            self.driver.handle_mouse_motion(self.app, native);
        }
    }
}

fn merge_exit(slot: &mut Option<AppExit>, incoming: AppExit) {
    *slot = Some(slot.map_or(incoming, |current| current.merge(incoming)));
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU8;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use eqx_core::app::App;
    use eqx_core::context::AppContext;
    use eqx_core::events::EventTracker;
    use eqx_core::exit::AppExit;
    use eqx_core::module::Module;
    use eqx_core::resources::{Error as ResourceError, ResourcePermission};
    use eqx_core::runner::Runner;
    use eqx_core::time::FrameClock;
    use eqx_utils::input::{
        ButtonState, CursorMoved, KeyCode, KeyboardInput, KeyboardState, MouseButton,
        MouseButtonInput, MouseMotion, MouseScrollUnit, MouseState, MouseWheel, ScrollDelta,
    };

    use super::*;
    use crate::window_display::WindowDisplay;

    #[derive(Debug, Clone)]
    enum ScriptStep {
        Key(KeyboardInput),
        MouseButton(MouseButtonInput),
        CursorMoved(CursorMoved),
        CursorLeft,
        MouseMotion(MouseMotion),
        MouseWheel(MouseWheel),
        Resized(WindowResized),
        Focused(WindowFocused),
        ScaleFactor(WindowScaleFactorChanged),
        CloseRequested,
        Tick,
    }

    struct MockWindowRunner {
        close_on_request: bool,
        initial_focused: bool,
        steps: Vec<ScriptStep>,
        cursor_capture_handler: Box<dyn FnMut(CursorGrabMode, bool) -> Result<(), String>>,
    }

    impl MockWindowRunner {
        fn new(close_on_request: bool, steps: Vec<ScriptStep>) -> Self {
            Self {
                close_on_request,
                initial_focused: false,
                steps,
                cursor_capture_handler: Box::new(|_, _| Ok(())),
            }
        }

        fn with_initial_focused(mut self, focused: bool) -> Self {
            self.initial_focused = focused;
            self
        }

        fn with_cursor_capture_handler(
            mut self,
            handler: impl FnMut(CursorGrabMode, bool) -> Result<(), String> + 'static,
        ) -> Self {
            self.cursor_capture_handler = Box::new(handler);
            self
        }
    }

    impl Runner for MockWindowRunner {
        fn run(mut self: Box<Self>, app: &mut App) -> AppExit {
            let mut driver = RunnerDriver::new(self.close_on_request);
            driver.is_focused = self.initial_focused;

            if let Err(exit) = driver.insert_input_and_capture_resources(app) {
                return exit;
            }
            if let Some(exit) = driver.init_modules(app) {
                return exit;
            }

            for step in self.steps {
                if driver.exit.is_some() {
                    break;
                }
                match step {
                    ScriptStep::Key(ev) => driver.handle_keyboard_input(app, ev),
                    ScriptStep::MouseButton(ev) => driver.handle_mouse_button(app, ev),
                    ScriptStep::CursorMoved(ev) => driver.handle_cursor_moved(app, ev),
                    ScriptStep::CursorLeft => driver.handle_cursor_left(app),
                    ScriptStep::MouseMotion(ev) => driver.handle_mouse_motion(app, ev),
                    ScriptStep::MouseWheel(ev) => driver.handle_mouse_wheel(app, ev),
                    ScriptStep::Resized(ev) => driver.handle_window_resized(app, ev),
                    ScriptStep::Focused(ev) => driver.handle_window_focused(app, ev),
                    ScriptStep::ScaleFactor(ev) => driver.handle_scale_factor_changed(app, ev),
                    ScriptStep::CloseRequested => {
                        if driver.handle_close_requested(app) {
                            break;
                        }
                    }
                    ScriptStep::Tick => {
                        if driver
                            .tick_frame(app, &mut *self.cursor_capture_handler)
                            .is_some()
                        {
                            break;
                        }
                    }
                }
            }

            driver
                .exit
                .or_else(|| app.exit_status())
                .unwrap_or(AppExit::Success)
        }
    }

    #[derive(Debug, Clone)]
    struct TickSnapshot {
        module_name: &'static str,
        frame: u64,
        elapsed: Duration,
        w_pressed: bool,
        w_just_pressed: bool,
        left_pressed: bool,
        cursor_pos: Option<(f64, f64)>,
        cursor_delta: (f64, f64),
        motion_delta: (f64, f64),
        scroll: ScrollDelta,
        key_events: Vec<KeyboardInput>,
        motion_events: Vec<MouseMotion>,
        resize_events: Vec<WindowResized>,
        focus_events: Vec<WindowFocused>,
        scale_events: Vec<WindowScaleFactorChanged>,
        readonly_enforced: bool,
    }

    struct InspectorModule {
        name: &'static str,
        log: Arc<Mutex<Vec<TickSnapshot>>>,
        key_tracker: EventTracker<KeyboardInput>,
        motion_tracker: EventTracker<MouseMotion>,
        resize_tracker: EventTracker<WindowResized>,
        focus_tracker: EventTracker<WindowFocused>,
        scale_tracker: EventTracker<WindowScaleFactorChanged>,
    }

    impl InspectorModule {
        fn new(name: &'static str, log: Arc<Mutex<Vec<TickSnapshot>>>) -> Self {
            Self {
                name,
                log,
                key_tracker: EventTracker::new(),
                motion_tracker: EventTracker::new(),
                resize_tracker: EventTracker::new(),
                focus_tracker: EventTracker::new(),
                scale_tracker: EventTracker::new(),
            }
        }
    }

    impl Module for InspectorModule {
        fn update(&mut self, ctx: &mut AppContext) {
            let readonly_enforced = matches!(
                ctx.resource_mut::<KeyboardState>(),
                Err(ResourceError::ReadOnly)
            );
            let keyboard = ctx.resource::<KeyboardState>().unwrap();
            let mouse = ctx.resource::<MouseState>().unwrap();

            let snap = TickSnapshot {
                module_name: self.name,
                frame: ctx.time().frame_count(),
                elapsed: ctx.time().elapsed(),
                w_pressed: keyboard.is_pressed(KeyCode::KeyW),
                w_just_pressed: keyboard.just_pressed(KeyCode::KeyW),
                left_pressed: mouse.is_pressed(MouseButton::Left),
                cursor_pos: mouse.position(),
                cursor_delta: mouse.cursor_delta(),
                motion_delta: mouse.motion_delta(),
                scroll: mouse.scroll(),
                key_events: ctx.collect_events(&mut self.key_tracker),
                motion_events: ctx.collect_events(&mut self.motion_tracker),
                resize_events: ctx.collect_events(&mut self.resize_tracker),
                focus_events: ctx.collect_events(&mut self.focus_tracker),
                scale_events: ctx.collect_events(&mut self.scale_tracker),
                readonly_enforced,
            };
            self.log.lock().unwrap().push(snap);
        }
    }

    #[test]
    fn multi_module_ticking_input_focus_gating_and_transition_clearing() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let steps = vec![
            // Before tick 1 (unfocused): raw MouseMotion must be dropped
            ScriptStep::MouseMotion(MouseMotion::new(10.0, -5.0)),
            ScriptStep::Key(KeyboardInput::new(
                KeyCode::KeyW,
                ButtonState::Pressed,
                false,
            )),
            ScriptStep::MouseButton(MouseButtonInput::new(
                MouseButton::Left,
                ButtonState::Pressed,
            )),
            ScriptStep::CursorMoved(CursorMoved::new(100.0, 200.0)),
            ScriptStep::CursorMoved(CursorMoved::new(115.0, 190.0)),
            ScriptStep::MouseWheel(MouseWheel::new(MouseScrollUnit::Line, 0.0, 2.0)),
            ScriptStep::Resized(WindowResized::new(800, 600)),
            ScriptStep::ScaleFactor(WindowScaleFactorChanged::new(1.5)),
            ScriptStep::Tick,
            // Before tick 2 (focused): raw MouseMotion forwarded; CursorLeft clears pos only
            ScriptStep::Focused(WindowFocused::new(true)),
            ScriptStep::MouseMotion(MouseMotion::new(4.0, -2.0)),
            ScriptStep::CursorLeft,
            ScriptStep::Tick,
            // Before tick 3 (still focused, no new events): clear_transitions verified cleanly
            ScriptStep::Tick,
            // Before tick 4: Focused(false) clears held keys and mouse buttons
            ScriptStep::Focused(WindowFocused::new(false)),
            ScriptStep::Tick,
        ];

        let mut app = App::init();
        app.with_clock(FrameClock::FixedStep(Duration::from_millis(16)))
            .with_runner(MockWindowRunner::new(true, steps))
            .add_module(InspectorModule::new("first", Arc::clone(&log)))
            .add_module(InspectorModule::new("second", Arc::clone(&log)));

        assert_eq!(app.run(), AppExit::Success);

        let snaps = log.lock().unwrap();
        assert_eq!(snaps.len(), 8);

        // Verify registration order across all 4 frames and exact FixedStep timing
        for frame_idx in 0..4u64 {
            let first = &snaps[(frame_idx * 2) as usize];
            let second = &snaps[(frame_idx * 2 + 1) as usize];
            assert_eq!(first.module_name, "first");
            assert_eq!(second.module_name, "second");
            assert_eq!(first.frame, frame_idx + 1);
            assert_eq!(second.frame, frame_idx + 1);
            assert_eq!(first.elapsed, Duration::from_millis(16 * (frame_idx + 1)));
            assert!(first.readonly_enforced);
            assert!(second.readonly_enforced);
        }

        // Tick 1: unfocused motion dropped (state and event), press + cursor + wheel + resize + scale delivered
        for snap in &snaps[0..2] {
            assert!(snap.w_pressed);
            assert!(snap.w_just_pressed);
            assert!(snap.left_pressed);
            assert_eq!(snap.cursor_pos, Some((115.0, 190.0)));
            assert_eq!(snap.cursor_delta, (15.0, -10.0));
            assert_eq!(snap.motion_delta, (0.0, 0.0));
            assert!(snap.motion_events.is_empty());
            assert_eq!(snap.scroll, ScrollDelta::new((0.0, 2.0), (0.0, 0.0)));
            assert_eq!(snap.key_events.len(), 1);
            assert_eq!(snap.resize_events, vec![WindowResized::new(800, 600)]);
            assert_eq!(snap.scale_events, vec![WindowScaleFactorChanged::new(1.5)]);
        }

        // Tick 2: focused motion delivered (state + event), CursorLeft clears position without releasing Left
        for snap in &snaps[2..4] {
            assert!(snap.w_pressed);
            assert!(!snap.w_just_pressed);
            assert!(snap.left_pressed);
            assert_eq!(snap.cursor_pos, None);
            assert_eq!(snap.motion_delta, (4.0, -2.0));
            assert_eq!(snap.motion_events, vec![MouseMotion::new(4.0, -2.0)]);
            assert!(snap.scroll.is_zero());
            assert_eq!(snap.focus_events, vec![WindowFocused::new(true)]);
            assert!(snap.key_events.is_empty());
        }

        // Tick 3 (still focused): clear_transitions wiped motion_delta while keeping held keys
        for snap in &snaps[4..6] {
            assert!(snap.w_pressed);
            assert!(!snap.w_just_pressed);
            assert!(snap.left_pressed);
            assert_eq!(snap.motion_delta, (0.0, 0.0));
            assert!(snap.focus_events.is_empty());
        }

        // Tick 4: Focused(false) delivered and held keys/buttons cleared
        for snap in &snaps[6..8] {
            assert!(!snap.w_pressed);
            assert!(!snap.left_pressed);
            assert_eq!(snap.focus_events, vec![WindowFocused::new(false)]);
        }
    }

    #[test]
    fn close_requested_respects_close_on_request_policy() {
        struct CloseTracker {
            ticks: Arc<Mutex<u32>>,
            shutdown_called: Arc<Mutex<bool>>,
            saw_close: Arc<Mutex<bool>>,
            exit_on_close: bool,
            tracker: EventTracker<WindowCloseRequested>,
        }

        impl Module for CloseTracker {
            fn update(&mut self, ctx: &mut AppContext) {
                *self.ticks.lock().unwrap() += 1;
                if !ctx.collect_events(&mut self.tracker).is_empty() {
                    *self.saw_close.lock().unwrap() = true;
                    if self.exit_on_close {
                        ctx.send_event(AppExit::Success);
                    }
                }
            }

            fn shutdown(&mut self, ctx: &mut AppContext) {
                if !ctx.collect_events(&mut self.tracker).is_empty() {
                    *self.saw_close.lock().unwrap() = true;
                }
                *self.shutdown_called.lock().unwrap() = true;
            }
        }

        // close_on_request == true: broadcasts WindowCloseRequested and stops before tick 1
        let ticks_a = Arc::new(Mutex::new(0));
        let shutdown_a = Arc::new(Mutex::new(false));
        let saw_close_a = Arc::new(Mutex::new(false));
        let mut app_a = App::init();
        app_a
            .with_runner(MockWindowRunner::new(
                true,
                vec![ScriptStep::CloseRequested, ScriptStep::Tick],
            ))
            .add_module(CloseTracker {
                ticks: Arc::clone(&ticks_a),
                shutdown_called: Arc::clone(&shutdown_a),
                saw_close: Arc::clone(&saw_close_a),
                exit_on_close: false,
                tracker: EventTracker::new(),
            });
        assert_eq!(app_a.run(), AppExit::Success);
        assert_eq!(*ticks_a.lock().unwrap(), 0);
        assert!(*saw_close_a.lock().unwrap());
        assert!(*shutdown_a.lock().unwrap());

        // close_on_request == false: broadcasts event; module exits cleanly when ready
        let ticks_b = Arc::new(Mutex::new(0));
        let shutdown_b = Arc::new(Mutex::new(false));
        let saw_close_b = Arc::new(Mutex::new(false));
        let mut app_b = App::init();
        app_b
            .with_runner(MockWindowRunner::new(
                false,
                vec![
                    ScriptStep::CloseRequested,
                    ScriptStep::Tick,
                    ScriptStep::Tick,
                ],
            ))
            .add_module(CloseTracker {
                ticks: Arc::clone(&ticks_b),
                shutdown_called: Arc::clone(&shutdown_b),
                saw_close: Arc::clone(&saw_close_b),
                exit_on_close: true,
                tracker: EventTracker::new(),
            });
        assert_eq!(app_b.run(), AppExit::Success);
        assert_eq!(*ticks_b.lock().unwrap(), 1);
        assert!(*saw_close_b.lock().unwrap());
        assert!(*shutdown_b.lock().unwrap());
    }

    #[test]
    fn cursor_capture_applies_latest_request_and_preserves_mode_on_os_error() {
        struct CaptureRequester {
            observed: Arc<Mutex<Vec<CursorCaptureState>>>,
        }

        impl Module for CaptureRequester {
            fn update(&mut self, ctx: &mut AppContext) {
                let state = *ctx.resource::<CursorCaptureState>().unwrap();
                self.observed.lock().unwrap().push(state);
                match ctx.time().frame_count() {
                    1 => {
                        // Two requests in one tick: only the latest must reach OS
                        ctx.send_event(CursorCaptureRequest::new(CursorGrabMode::Confined, true));
                        ctx.send_event(CursorCaptureRequest::new(CursorGrabMode::Locked, false));
                    }
                    2 => {
                        ctx.send_event(CursorCaptureRequest::new(CursorGrabMode::Confined, true));
                    }
                    _ => {}
                }
            }
        }

        let calls = Arc::new(Mutex::new(Vec::new()));
        let observed = Arc::new(Mutex::new(Vec::new()));
        let calls_ref = Arc::clone(&calls);

        let runner = MockWindowRunner::new(
            true,
            vec![ScriptStep::Tick, ScriptStep::Tick, ScriptStep::Tick],
        )
        .with_initial_focused(true)
        .with_cursor_capture_handler(move |mode, visible| {
            calls_ref.lock().unwrap().push((mode, visible));
            if mode == CursorGrabMode::Locked {
                Err("locked grab unsupported".to_owned())
            } else {
                Ok(())
            }
        });

        let mut app = App::init();
        app.with_runner(runner).add_module(CaptureRequester {
            observed: Arc::clone(&observed),
        });
        assert_eq!(app.run(), AppExit::Success);

        let calls = calls.lock().unwrap();
        assert_eq!(
            *calls,
            vec![
                (CursorGrabMode::Locked, false),
                (CursorGrabMode::Confined, true),
            ]
        );

        let observed = observed.lock().unwrap();
        assert_eq!(
            *observed,
            vec![
                CursorCaptureState::new(CursorGrabMode::None, true),
                // Tick 1 failed Locked grab -> mode stays None, visible becomes false
                CursorCaptureState::new(CursorGrabMode::None, false),
                // Tick 2 succeeded Confined grab -> mode becomes Confined, visible true
                CursorCaptureState::new(CursorGrabMode::Confined, true),
            ]
        );
    }

    #[test]
    fn early_init_exit_skips_ticking_and_preserves_error_code() {
        let ticks = Arc::new(Mutex::new(0u32));

        struct FailingInit {
            ticks: Arc<Mutex<u32>>,
        }

        impl Module for FailingInit {
            fn init(&mut self, ctx: &mut AppContext) {
                ctx.send_event(AppExit::Error(NonZeroU8::new(7).unwrap()));
            }

            fn update(&mut self, _ctx: &mut AppContext) {
                *self.ticks.lock().unwrap() += 1;
            }
        }

        let mut app = App::init();
        app.with_runner(MockWindowRunner::new(true, vec![ScriptStep::Tick]))
            .add_module(FailingInit {
                ticks: Arc::clone(&ticks),
            });

        assert_eq!(app.run(), AppExit::Error(NonZeroU8::new(7).unwrap()));
        assert_eq!(*ticks.lock().unwrap(), 0);
    }

    #[test]
    fn runner_resource_collision_returns_error_without_ticking() {
        let ticks = Arc::new(Mutex::new(0u32));

        struct CountingModule {
            ticks: Arc<Mutex<u32>>,
        }

        impl Module for CountingModule {
            fn update(&mut self, _ctx: &mut AppContext) {
                *self.ticks.lock().unwrap() += 1;
            }
        }

        let mut app = App::init();
        app.insert_resource(KeyboardState::new(), ResourcePermission::ReadOnly)
            .with_runner(MockWindowRunner::new(true, vec![ScriptStep::Tick]))
            .add_module(CountingModule {
                ticks: Arc::clone(&ticks),
            });

        assert_eq!(app.run(), AppExit::Error(ERROR_EXIT_CODE));
        assert_eq!(*ticks.lock().unwrap(), 0);
    }

    #[test]
    fn window_runner_with_zero_modules_exits_immediately() {
        let mut app = App::init();
        app.with_runner(WindowRunner::new(WindowConfig::default()));
        assert_eq!(app.run(), AppExit::Success);
    }

    #[test]
    fn window_config_defaults_and_builders_set_fields() {
        let default_cfg = WindowConfig::default();
        assert_eq!(default_cfg.title, "Equivarx");
        assert_eq!(default_cfg.width, 1280);
        assert_eq!(default_cfg.height, 720);
        assert!(default_cfg.resizable);
        assert!(default_cfg.close_on_request);

        let custom = WindowConfig::default()
            .with_title("Bench")
            .with_size(1920, 1080)
            .with_resizable(false)
            .with_close_on_request(false);
        assert_eq!(custom.title, "Bench");
        assert_eq!(custom.width, 1920);
        assert_eq!(custom.height, 1080);
        assert!(!custom.resizable);
        assert!(!custom.close_on_request);
    }

    #[test]
    fn window_display_under_headless_runner_errors_cleanly() {
        let mut app = App::init();
        app.add_module(WindowDisplay::default());
        assert_eq!(app.run(), AppExit::Error(ERROR_EXIT_CODE));
        assert_eq!(app.context().time().frame_count(), 0);
    }
}
