//! Dedicated `winit`-backed [`Runner`] implementation and primary window state.

use std::num::NonZeroU8;
use std::sync::Arc;

use eqx_core::events::EventTracker;
use eqx_core::exit::AppExit;
use eqx_core::resources::{Resource, ResourcePermission};
use eqx_core::runner::{AppSession, Runner};
use eqx_utils::input::{
    CursorMoved, KeyboardInput, KeyboardState, MouseButtonInput, MouseMotion, MouseState,
    MouseWheel,
};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{DeviceEvent, DeviceId, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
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
/// loop; removed alongside module shutdown while the event loop is still
/// dispatching so the OS window is destroyed before
/// [`eqx_core::app::App::run`] finishes.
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
/// persistent input resources, drives [`AppSession::tick`] on each redraw, and
/// drains [`CursorCaptureRequest`] events after each tick.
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
    fn run(self: Box<Self>, app: AppSession<'_>) -> AppExit {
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
            app: Some(app),
            config: self.config,
            driver: RunnerDriver::new(close_on_request),
            window: None,
            window_id: None,
            tearing_down: false,
            teardown_wait_passes: 0,
        };

        let loop_result = event_loop.run_app(&mut handler);
        let mut exit = handler.driver.exit;
        if let Some(mut app) = handler.app.take() {
            let _ = app.context_mut().remove_resource::<PrimaryWindow>();
        }
        drop(handler);

        if let Err(err) = loop_result {
            log::error!("winit event loop failed: {err}");
            merge_exit(&mut exit, AppExit::Error(ERROR_EXIT_CODE));
        }

        exit.unwrap_or(AppExit::Success)
    }
}

/// Pure crate-internal state machine driving input/window events, ticks, and
/// cursor capture against [`AppSession`], kept separate from [`EventLoop`] so
/// headless tests can verify runner behavior deterministically.
struct RunnerDriver {
    is_focused: bool,
    is_minimized: bool,
    pending_paused_tick: bool,
    close_on_request: bool,
    cursor_capture_tracker: EventTracker<CursorCaptureRequest>,
    exit: Option<AppExit>,
}

impl RunnerDriver {
    fn new(close_on_request: bool) -> Self {
        Self {
            is_focused: false,
            is_minimized: false,
            pending_paused_tick: false,
            close_on_request,
            cursor_capture_tracker: EventTracker::new(),
            exit: None,
        }
    }

    fn set_surface_size(&mut self, width: u32, height: u32) {
        self.is_minimized = width == 0 || height == 0;
    }

    fn should_request_redraw(&self) -> bool {
        self.exit.is_none() && !self.is_minimized
    }

    fn record_exit(&mut self, incoming: AppExit) {
        merge_exit(&mut self.exit, incoming);
    }

    fn insert_input_and_capture_resources(
        &mut self,
        app: &mut AppSession<'_>,
    ) -> Result<(), AppExit> {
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

    fn init_modules(&mut self, app: &mut AppSession<'_>) -> Option<AppExit> {
        app.init_modules();
        if let Some(exit) = app.exit_status() {
            self.record_exit(exit);
        }
        self.exit
    }

    fn handle_keyboard_input(&mut self, app: &mut AppSession<'_>, event: KeyboardInput) {
        let ctx = app.context_mut();
        ctx.send_event(event);
        if let Ok(Some(keyboard)) = ctx.resource_mut::<KeyboardState>() {
            keyboard.handle_event(event);
        }
    }

    fn handle_mouse_button(&mut self, app: &mut AppSession<'_>, event: MouseButtonInput) {
        let ctx = app.context_mut();
        ctx.send_event(event);
        if let Ok(Some(mouse)) = ctx.resource_mut::<MouseState>() {
            mouse.handle_button_event(event);
        }
    }

    fn handle_cursor_moved(&mut self, app: &mut AppSession<'_>, event: CursorMoved) {
        let ctx = app.context_mut();
        ctx.send_event(event);
        if let Ok(Some(mouse)) = ctx.resource_mut::<MouseState>() {
            mouse.handle_cursor_moved(event);
        }
    }

    fn handle_cursor_left(&mut self, app: &mut AppSession<'_>) {
        if let Ok(Some(mouse)) = app.context_mut().resource_mut::<MouseState>() {
            mouse.clear_position();
        }
    }

    fn handle_mouse_motion(&mut self, app: &mut AppSession<'_>, event: MouseMotion) {
        if !self.is_focused {
            return;
        }
        let ctx = app.context_mut();
        ctx.send_event(event);
        if let Ok(Some(mouse)) = ctx.resource_mut::<MouseState>() {
            mouse.handle_motion(event);
        }
    }

    fn handle_mouse_wheel(&mut self, app: &mut AppSession<'_>, event: MouseWheel) {
        let ctx = app.context_mut();
        ctx.send_event(event);
        if let Ok(Some(mouse)) = ctx.resource_mut::<MouseState>() {
            mouse.handle_wheel(event);
        }
    }

    fn handle_window_resized(&mut self, app: &mut AppSession<'_>, event: WindowResized) -> bool {
        app.context_mut().send_event(event);
        let minimized = event.width == 0 || event.height == 0;
        self.is_minimized = minimized;
        if minimized {
            self.pending_paused_tick = true;
            false
        } else {
            self.pending_paused_tick = false;
            self.exit.is_none()
        }
    }

    fn handle_window_focused(&mut self, app: &mut AppSession<'_>, event: WindowFocused) {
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
        if self.is_minimized {
            self.pending_paused_tick = true;
        }
    }

    fn handle_scale_factor_changed(
        &mut self,
        app: &mut AppSession<'_>,
        event: WindowScaleFactorChanged,
    ) {
        app.context_mut().send_event(event);
        if self.is_minimized {
            self.pending_paused_tick = true;
        }
    }

    fn handle_close_requested(&mut self, app: &mut AppSession<'_>) -> bool {
        let ctx = app.context_mut();
        ctx.send_event(WindowCloseRequested::new());
        if self.close_on_request {
            ctx.send_event(AppExit::Success);
            self.record_exit(AppExit::Success);
            true
        } else {
            if self.is_minimized {
                self.pending_paused_tick = true;
            }
            false
        }
    }

    fn tick_frame<F>(
        &mut self,
        app: &mut AppSession<'_>,
        mut apply_cursor_capture: F,
    ) -> Option<AppExit>
    where
        F: FnMut(CursorGrabMode, bool) -> Result<(), String>,
    {
        self.pending_paused_tick = false;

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

    fn on_about_to_wait<F>(
        &mut self,
        app: &mut AppSession<'_>,
        apply_cursor_capture: F,
    ) -> Option<AppExit>
    where
        F: FnMut(CursorGrabMode, bool) -> Result<(), String>,
    {
        if self.exit.is_some() || !self.pending_paused_tick {
            return self.exit;
        }
        self.tick_frame(app, apply_cursor_capture)
    }
}

struct WinitAppHandler<'a> {
    app: Option<AppSession<'a>>,
    config: WindowConfig,
    driver: RunnerDriver,
    window: Option<Arc<WinitWindow>>,
    window_id: Option<WindowId>,
    tearing_down: bool,
    teardown_wait_passes: u8,
}

impl WinitAppHandler<'_> {
    /// Drops `PrimaryWindow`, drops `AppSession` (running reverse-order module
    /// shutdown so `WindowDisplay` releases its `wgpu::Surface<'static>`), and
    /// drops the final `Arc<WinitWindow>` while the event loop is still
    /// actively dispatching so Win32 processes the queued destroy message
    /// before `run_app` returns.
    fn begin_exit(&mut self, event_loop: &ActiveEventLoop) {
        if self.tearing_down {
            return;
        }
        self.tearing_down = true;

        if let Some(mut app) = self.app.take() {
            let _ = app.context_mut().remove_resource::<PrimaryWindow>();
        }

        let had_window = self.window.take().is_some();
        if had_window {
            self.teardown_wait_passes = 0;
            event_loop.set_control_flow(ControlFlow::Poll);
        } else {
            self.window_id = None;
            event_loop.exit();
        }
    }
}

impl ApplicationHandler for WinitAppHandler<'_> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.tearing_down || self.window.is_some() || self.driver.exit.is_some() {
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
                self.begin_exit(event_loop);
                return;
            }
        };

        let initial_focused = window.has_focus();
        self.window_id = Some(window.id());
        self.window = Some(window);

        let primary_window = {
            let Some(window) = self.window.as_ref() else {
                self.begin_exit(event_loop);
                return;
            };
            PrimaryWindow::new(Arc::clone(window), initial_focused)
        };

        let Some(app) = self.app.as_mut() else {
            self.begin_exit(event_loop);
            return;
        };

        if let Err(err) = app
            .context_mut()
            .insert_resource(primary_window, ResourcePermission::ReadOnly)
        {
            log::error!("WindowRunner failed to insert PrimaryWindow resource: {err}");
            self.driver.record_exit(AppExit::Error(ERROR_EXIT_CODE));
            self.begin_exit(event_loop);
            return;
        }

        if self.driver.insert_input_and_capture_resources(app).is_err() {
            self.begin_exit(event_loop);
            return;
        }

        self.driver.is_focused = initial_focused;

        if self.driver.init_modules(app).is_some() {
            self.begin_exit(event_loop);
            return;
        }

        if let Some(window) = self.window.as_ref() {
            let size = window.inner_size();
            self.driver.set_surface_size(size.width, size.height);
            if self.driver.should_request_redraw() {
                window.request_redraw();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        if self.tearing_down {
            if matches!(event, WindowEvent::Destroyed) && Some(window_id) == self.window_id {
                self.window_id = None;
                event_loop.exit();
            }
            return;
        }
        if self.driver.exit.is_some() {
            return;
        }
        let Some(window) = self.window.as_ref() else {
            return;
        };
        if window_id != window.id() {
            return;
        }
        let Some(app) = self.app.as_mut() else {
            return;
        };

        match event {
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                if let Some(native) = winit_event_bridge::translate_key_event(&event, is_synthetic)
                {
                    self.driver.handle_keyboard_input(app, native);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let native = MouseButtonInput::new(
                    winit_event_bridge::translate_mouse_button(button),
                    winit_event_bridge::translate_button_state(state),
                );
                self.driver.handle_mouse_button(app, native);
            }
            WindowEvent::CursorMoved { position, .. } => {
                let native = winit_event_bridge::translate_cursor_moved(position);
                self.driver.handle_cursor_moved(app, native);
            }
            WindowEvent::CursorLeft { .. } => {
                self.driver.handle_cursor_left(app);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let native = winit_event_bridge::translate_scroll_delta(delta);
                self.driver.handle_mouse_wheel(app, native);
            }
            WindowEvent::Resized(size) => {
                let native = winit_event_bridge::translate_window_resized(size);
                if self.driver.handle_window_resized(app, native) {
                    window.request_redraw();
                }
            }
            WindowEvent::Focused(focused) => {
                let native = winit_event_bridge::translate_window_focused(focused);
                self.driver.handle_window_focused(app, native);
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                let native = winit_event_bridge::translate_window_scale_factor(scale_factor);
                self.driver.handle_scale_factor_changed(app, native);
            }
            WindowEvent::CloseRequested => {
                if self.driver.handle_close_requested(app) {
                    self.begin_exit(event_loop);
                }
            }
            WindowEvent::RedrawRequested => {
                let exit = self.driver.tick_frame(app, |mode, visible| {
                    apply_cursor_capture(window, mode, visible)
                });

                if exit.is_some() {
                    self.begin_exit(event_loop);
                } else {
                    // Pause continuous redraws while minimized (0 x 0) so the CPU
                    // does not spin unthrottled when surface presentation is skipped;
                    // discrete lifecycle events while paused trigger a single catch-up
                    // tick via about_to_wait, and non-zero Resized resumes redraws.
                    let size = window.inner_size();
                    self.driver.set_surface_size(size.width, size.height);
                    if self.driver.should_request_redraw() {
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
        if self.tearing_down || self.window.is_none() || self.driver.exit.is_some() {
            return;
        }
        let Some(app) = self.app.as_mut() else {
            return;
        };
        if let DeviceEvent::MouseMotion { delta } = event {
            let native = winit_event_bridge::translate_mouse_motion(delta);
            self.driver.handle_mouse_motion(app, native);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.tearing_down {
            // Pump at least one full OS iteration so asynchronous window destroy
            // messages (such as Win32 DESTROY_MSG_ID) execute before stopping the
            // loop, while guaranteeing exit on platforms that destroy synchronously
            // without emitting WindowEvent::Destroyed.
            if self.teardown_wait_passes >= 1 {
                self.window_id = None;
                event_loop.exit();
            } else {
                self.teardown_wait_passes += 1;
            }
            return;
        }

        let (Some(app), Some(window)) = (self.app.as_mut(), self.window.as_ref()) else {
            return;
        };
        let exit = self.driver.on_about_to_wait(app, |mode, visible| {
            apply_cursor_capture(window, mode, visible)
        });
        if exit.is_some() {
            self.begin_exit(event_loop);
        }
    }

    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        self.begin_exit(event_loop);
    }
}

fn apply_cursor_capture(
    window: &WinitWindow,
    mode: CursorGrabMode,
    visible: bool,
) -> Result<(), String> {
    let grab_res = window
        .set_cursor_grab(winit_event_bridge::translate_cursor_grab_mode(mode))
        .map_err(|err| err.to_string());
    window.set_cursor_visible(visible);
    grab_res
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
        fn run(mut self: Box<Self>, mut app: AppSession<'_>) -> AppExit {
            let mut driver = RunnerDriver::new(self.close_on_request);
            driver.is_focused = self.initial_focused;

            if let Err(exit) = driver.insert_input_and_capture_resources(&mut app) {
                return exit;
            }
            if let Some(exit) = driver.init_modules(&mut app) {
                return exit;
            }

            for step in self.steps {
                if driver.exit.is_some() {
                    break;
                }
                match step {
                    ScriptStep::Key(ev) => driver.handle_keyboard_input(&mut app, ev),
                    ScriptStep::MouseButton(ev) => driver.handle_mouse_button(&mut app, ev),
                    ScriptStep::CursorMoved(ev) => driver.handle_cursor_moved(&mut app, ev),
                    ScriptStep::CursorLeft => driver.handle_cursor_left(&mut app),
                    ScriptStep::MouseMotion(ev) => driver.handle_mouse_motion(&mut app, ev),
                    ScriptStep::MouseWheel(ev) => driver.handle_mouse_wheel(&mut app, ev),
                    ScriptStep::Resized(ev) => {
                        let _ = driver.handle_window_resized(&mut app, ev);
                    }
                    ScriptStep::Focused(ev) => driver.handle_window_focused(&mut app, ev),
                    ScriptStep::ScaleFactor(ev) => driver.handle_scale_factor_changed(&mut app, ev),
                    ScriptStep::CloseRequested => {
                        if driver.handle_close_requested(&mut app) {
                            break;
                        }
                    }
                    ScriptStep::Tick => {
                        if driver
                            .tick_frame(&mut app, &mut *self.cursor_capture_handler)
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
    fn minimized_window_pauses_redraws_and_runs_single_catchup_tick_for_lifecycle_events() {
        #[derive(Debug, Clone, Copy)]
        enum OsEvent {
            Resized(u32, u32),
            Focused(bool),
            ScaleFactor(f64),
            CloseRequested,
        }

        #[derive(Debug, Clone, PartialEq)]
        struct LifecycleObservation {
            frame: u64,
            resizes: Vec<WindowResized>,
            focuses: Vec<WindowFocused>,
            scales: Vec<WindowScaleFactorChanged>,
            closes: usize,
        }

        struct ScheduledMockRunner {
            close_on_request: bool,
            initial_size: (u32, u32),
            turns: Vec<Vec<OsEvent>>,
            turns_executed: Arc<Mutex<usize>>,
        }

        impl Runner for ScheduledMockRunner {
            fn run(self: Box<Self>, mut app: AppSession<'_>) -> AppExit {
                let mut driver = RunnerDriver::new(self.close_on_request);
                if let Err(exit) = driver.insert_input_and_capture_resources(&mut app) {
                    return exit;
                }
                if let Some(exit) = driver.init_modules(&mut app) {
                    return exit;
                }

                let mut surface_size = self.initial_size;
                driver.set_surface_size(surface_size.0, surface_size.1);
                let mut redraw_requested = driver.should_request_redraw();

                for burst in self.turns {
                    if driver.exit.is_some() {
                        break;
                    }
                    *self.turns_executed.lock().unwrap() += 1;

                    for ev in burst {
                        match ev {
                            OsEvent::Resized(w, h) => {
                                surface_size = (w, h);
                                if driver.handle_window_resized(&mut app, WindowResized::new(w, h))
                                {
                                    redraw_requested = true;
                                } else if w == 0 || h == 0 {
                                    // Model strict compositors that do not deliver RedrawRequested
                                    // while minimized.
                                    redraw_requested = false;
                                }
                            }
                            OsEvent::Focused(focused) => {
                                driver.handle_window_focused(&mut app, WindowFocused::new(focused));
                            }
                            OsEvent::ScaleFactor(scale) => {
                                driver.handle_scale_factor_changed(
                                    &mut app,
                                    WindowScaleFactorChanged::new(scale),
                                );
                            }
                            OsEvent::CloseRequested => {
                                if driver.handle_close_requested(&mut app) {
                                    break;
                                }
                            }
                        }
                    }

                    if driver.exit.is_some() {
                        break;
                    }

                    if redraw_requested {
                        redraw_requested = false;
                        if driver.tick_frame(&mut app, |_, _| Ok(())).is_some() {
                            break;
                        }
                        driver.set_surface_size(surface_size.0, surface_size.1);
                        if driver.should_request_redraw() {
                            redraw_requested = true;
                        }
                    }

                    if driver.on_about_to_wait(&mut app, |_, _| Ok(())).is_some() {
                        break;
                    }
                }

                driver
                    .exit
                    .or_else(|| app.exit_status())
                    .unwrap_or(AppExit::Success)
            }
        }

        struct LifecycleObserver {
            exit_on_close: bool,
            log: Arc<Mutex<Vec<LifecycleObservation>>>,
            resize_tracker: EventTracker<WindowResized>,
            focus_tracker: EventTracker<WindowFocused>,
            scale_tracker: EventTracker<WindowScaleFactorChanged>,
            close_tracker: EventTracker<WindowCloseRequested>,
        }

        impl LifecycleObserver {
            fn new(exit_on_close: bool, log: Arc<Mutex<Vec<LifecycleObservation>>>) -> Self {
                Self {
                    exit_on_close,
                    log,
                    resize_tracker: EventTracker::new(),
                    focus_tracker: EventTracker::new(),
                    scale_tracker: EventTracker::new(),
                    close_tracker: EventTracker::new(),
                }
            }
        }

        impl Module for LifecycleObserver {
            fn update(&mut self, ctx: &mut AppContext) {
                let resizes = ctx.collect_events(&mut self.resize_tracker);
                let focuses = ctx.collect_events(&mut self.focus_tracker);
                let scales = ctx.collect_events(&mut self.scale_tracker);
                let closes = ctx.collect_events(&mut self.close_tracker).len();
                self.log.lock().unwrap().push(LifecycleObservation {
                    frame: ctx.time().frame_count(),
                    resizes,
                    focuses,
                    scales,
                    closes,
                });
                if self.exit_on_close && closes > 0 {
                    ctx.send_event(AppExit::Success);
                }
            }
        }

        // Case 1: close_on_request == false while minimized triggers one automatic
        // catch-up tick (no manual tick injected) so the module receives
        // WindowCloseRequested and exits cleanly before later turns run.
        let log_exit = Arc::new(Mutex::new(Vec::new()));
        let turns_exit = Arc::new(Mutex::new(0));
        let mut app_exit = App::init();
        app_exit
            .with_runner(ScheduledMockRunner {
                close_on_request: false,
                initial_size: (1280, 720),
                turns: vec![
                    vec![],                                                // tick 1 (normal)
                    vec![OsEvent::Resized(0, 0), OsEvent::Focused(false)], // tick 2 (coalesced)
                    vec![],                                                // idle while minimized
                    vec![OsEvent::CloseRequested],                         // tick 3 -> exits
                    vec![],                                                // must not run
                ],
                turns_executed: Arc::clone(&turns_exit),
            })
            .add_module(LifecycleObserver::new(true, Arc::clone(&log_exit)));

        assert_eq!(app_exit.run(), AppExit::Success);
        assert_eq!(*turns_exit.lock().unwrap(), 4);
        let obs_exit = log_exit.lock().unwrap();
        assert_eq!(obs_exit.len(), 3);
        assert_eq!(obs_exit[0].frame, 1);
        assert_eq!(obs_exit[1].frame, 2);
        assert_eq!(obs_exit[1].resizes, vec![WindowResized::new(0, 0)]);
        assert_eq!(obs_exit[1].focuses, vec![WindowFocused::new(false)]);
        assert_eq!(obs_exit[2].frame, 3);
        assert_eq!(obs_exit[2].closes, 1);

        // Case 2: ignored close and scale-factor change while minimized each run
        // one catch-up tick then return to 0-tick idle until restore resumes redraws.
        let log_stay = Arc::new(Mutex::new(Vec::new()));
        let turns_stay = Arc::new(Mutex::new(0));
        let mut app_stay = App::init();
        app_stay
            .with_runner(ScheduledMockRunner {
                close_on_request: false,
                initial_size: (1280, 720),
                turns: vec![
                    vec![],                            // tick 1 (normal)
                    vec![OsEvent::Resized(0, 0)],      // tick 2 (minimized catch-up)
                    vec![OsEvent::Focused(false)],     // tick 3 (standalone focus catch-up)
                    vec![OsEvent::ScaleFactor(2.0)],   // tick 4 (scale catch-up)
                    vec![OsEvent::CloseRequested],     // tick 5 (close catch-up, ignored)
                    vec![],                            // 0 ticks (back to idle)
                    vec![OsEvent::Resized(1280, 720)], // tick 6 (restore resumes redraws)
                    vec![],                            // tick 7 (continuous redraws active)
                ],
                turns_executed: Arc::clone(&turns_stay),
            })
            .add_module(LifecycleObserver::new(false, Arc::clone(&log_stay)));

        assert_eq!(app_stay.run(), AppExit::Success);
        assert_eq!(*turns_stay.lock().unwrap(), 8);
        let obs_stay = log_stay.lock().unwrap();
        assert_eq!(obs_stay.len(), 7);
        assert_eq!(obs_stay[2].focuses, vec![WindowFocused::new(false)]);
        assert_eq!(obs_stay[3].scales, vec![WindowScaleFactorChanged::new(2.0)]);
        assert_eq!(obs_stay[4].closes, 1);
        assert_eq!(obs_stay[5].resizes, vec![WindowResized::new(1280, 720)]);
        assert_eq!(obs_stay[6].frame, 7);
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
