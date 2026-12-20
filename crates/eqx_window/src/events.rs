//! Engine-native window lifecycle and cursor-capture events and state.
//!
//! All types in this module are `winit`-free so callers and tests can inspect
//! or emit window events and cursor-capture requests without depending on OS
//! windowing types.

use eqx_core::events::Event;
use eqx_core::resources::Resource;

/// Window inner client-area resize event in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowResized {
    pub width: u32,
    pub height: u32,
}

impl WindowResized {
    /// Creates a new window-resized event.
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }
}

impl Event for WindowResized {}

/// Request from the OS or user to close the primary window.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowCloseRequested;

impl WindowCloseRequested {
    /// Creates a new window-close-requested event.
    pub fn new() -> Self {
        Self
    }
}

impl Event for WindowCloseRequested {}

/// Window focus change event (`true` when focused, `false` when unfocused).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowFocused {
    pub focused: bool,
}

impl WindowFocused {
    /// Creates a new window-focused event.
    pub fn new(focused: bool) -> Self {
        Self { focused }
    }
}

impl Event for WindowFocused {}

/// Window DPI scale-factor change event (physical pixels per logical point).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowScaleFactorChanged {
    pub scale_factor: f64,
}

impl WindowScaleFactorChanged {
    /// Creates a new scale-factor-changed event.
    pub fn new(scale_factor: f64) -> Self {
        Self { scale_factor }
    }
}

impl Event for WindowScaleFactorChanged {}

/// OS cursor grab policy for the primary window.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CursorGrabMode {
    #[default]
    None,
    Confined,
    Locked,
}

/// Command event emitted by modules to update the primary window's OS cursor
/// grab mode and visibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CursorCaptureRequest {
    pub mode: CursorGrabMode,
    pub visible: bool,
}

impl CursorCaptureRequest {
    /// Creates a new cursor-capture request event.
    pub fn new(mode: CursorGrabMode, visible: bool) -> Self {
        Self { mode, visible }
    }
}

impl Event for CursorCaptureRequest {}

/// Persistent resource reporting the primary window's current OS cursor grab
/// mode and visibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CursorCaptureState {
    pub mode: CursorGrabMode,
    pub visible: bool,
}

impl CursorCaptureState {
    /// Creates a new cursor-capture state snapshot.
    pub fn new(mode: CursorGrabMode, visible: bool) -> Self {
        Self { mode, visible }
    }
}

impl Default for CursorCaptureState {
    fn default() -> Self {
        Self {
            mode: CursorGrabMode::None,
            visible: true,
        }
    }
}

impl Resource for CursorCaptureState {}

#[cfg(test)]
mod tests {
    use eqx_core::prelude::{App, EventTracker, ResourcePermission};

    use super::*;

    #[test]
    fn window_events_and_cursor_capture_state_integrate_with_app_context() {
        let mut app = App::init();
        let ctx = app.context_mut();

        ctx.insert_resource(CursorCaptureState::default(), ResourcePermission::ReadOnly)
            .unwrap();
        let state = ctx.resource::<CursorCaptureState>().unwrap();
        assert_eq!(state.mode, CursorGrabMode::None);
        assert!(state.visible);

        let resized_zero = WindowResized::new(0, 0);
        let resized = WindowResized::new(1920, 1080);
        let close = WindowCloseRequested::new();
        let focused = WindowFocused::new(false);
        let scale = WindowScaleFactorChanged::new(1.5);
        let capture = CursorCaptureRequest::new(CursorGrabMode::Locked, false);

        ctx.send_event(resized_zero);
        ctx.send_event(resized);
        ctx.send_event(close);
        ctx.send_event(focused);
        ctx.send_event(scale);
        ctx.send_event(capture);

        let mut resize_tracker = EventTracker::<WindowResized>::new();
        let mut close_tracker = EventTracker::<WindowCloseRequested>::new();
        let mut focus_tracker = EventTracker::<WindowFocused>::new();
        let mut scale_tracker = EventTracker::<WindowScaleFactorChanged>::new();
        let mut capture_tracker = EventTracker::<CursorCaptureRequest>::new();

        assert_eq!(
            ctx.collect_events(&mut resize_tracker),
            vec![resized_zero, resized]
        );
        assert_eq!(ctx.collect_events(&mut close_tracker), vec![close]);
        assert_eq!(ctx.collect_events(&mut focus_tracker), vec![focused]);
        assert_eq!(ctx.collect_events(&mut scale_tracker), vec![scale]);
        assert_eq!(ctx.collect_events(&mut capture_tracker), vec![capture]);
    }
}
