//! Engine-native keyboard and mouse events and persistent input state.
//!
//! Transient per-frame events implement [`eqx_core::events::Event`] and are
//! broadcast through [`eqx_core::context::AppContext`]. Persistent input state
//! ([`KeyboardState`] and [`MouseState`]) implements
//! [`eqx_core::resources::Resource`] and separates raw event ingestion from
//! host-controlled transition and delta clearing.

use std::collections::HashSet;

use eqx_core::events::Event;
use eqx_core::resources::Resource;

/// Physical keyboard key position independent of OS keyboard layout.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyCode {
    KeyA,
    KeyB,
    KeyC,
    KeyD,
    KeyE,
    KeyF,
    KeyG,
    KeyH,
    KeyI,
    KeyJ,
    KeyK,
    KeyL,
    KeyM,
    KeyN,
    KeyO,
    KeyP,
    KeyQ,
    KeyR,
    KeyS,
    KeyT,
    KeyU,
    KeyV,
    KeyW,
    KeyX,
    KeyY,
    KeyZ,
    Digit0,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Space,
    Enter,
    Escape,
    Tab,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    ShiftLeft,
    ShiftRight,
    ControlLeft,
    ControlRight,
    AltLeft,
    AltRight,
    SuperLeft,
    SuperRight,
    Minus,
    Equal,
    BracketLeft,
    BracketRight,
    Backslash,
    Semicolon,
    Quote,
    Backquote,
    Comma,
    Period,
    Slash,
}

/// Binary physical press or release transition for a key or mouse button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ButtonState {
    Pressed,
    Released,
}

/// Transient keyboard key transition broadcast through `AppContext`.
///
/// Events cannot be inserted as resources:
///
/// ```compile_fail,E0277
/// use eqx_core::prelude::{App, ResourcePermission};
/// use eqx_utils::input::{ButtonState, KeyCode, KeyboardInput};
///
/// let mut app = App::init();
/// let _ = app.context_mut().insert_resource(
///     KeyboardInput::new(KeyCode::KeyW, ButtonState::Pressed, false),
///     ResourcePermission::ReadOnly,
/// );
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyboardInput {
    pub key: KeyCode,
    pub state: ButtonState,
    pub repeat: bool,
}

impl KeyboardInput {
    /// Creates a new keyboard input event.
    pub fn new(key: KeyCode, state: ButtonState, repeat: bool) -> Self {
        Self { key, state, repeat }
    }
}

impl Event for KeyboardInput {}

/// Mouse button identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
    Other(u16),
}

/// Transient mouse button press or release event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MouseButtonInput {
    pub button: MouseButton,
    pub state: ButtonState,
}

impl MouseButtonInput {
    /// Creates a new mouse button input event.
    pub fn new(button: MouseButton, state: ButtonState) -> Self {
        Self { button, state }
    }
}

impl Event for MouseButtonInput {}

/// Absolute pointer position inside the window client area in physical pixels
/// measured from the top-left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CursorMoved {
    pub x: f64,
    pub y: f64,
}

impl CursorMoved {
    /// Creates a new cursor-moved event.
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

impl Event for CursorMoved {}

/// Raw relative mouse sensor motion delta independent of window bounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MouseMotion {
    pub dx: f64,
    pub dy: f64,
}

impl MouseMotion {
    /// Creates a new raw mouse motion event.
    pub fn new(dx: f64, dy: f64) -> Self {
        Self { dx, dy }
    }
}

impl Event for MouseMotion {}

/// Unit reported by a [`MouseWheel`] scroll event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseScrollUnit {
    Line,
    Pixel,
}

/// Transient mouse wheel or touchpad scroll event.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MouseWheel {
    pub unit: MouseScrollUnit,
    pub x: f64,
    pub y: f64,
}

impl MouseWheel {
    /// Creates a new mouse wheel event.
    pub fn new(unit: MouseScrollUnit, x: f64, y: f64) -> Self {
        Self { unit, x, y }
    }
}

impl Event for MouseWheel {}

/// Accumulated scroll deltas since the last transition clear, preserving
/// discrete line deltas and smooth pixel deltas separately.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct ScrollDelta {
    pub lines: (f64, f64),
    pub pixels: (f64, f64),
}

impl ScrollDelta {
    /// Creates a new scroll delta pair.
    pub fn new(lines: (f64, f64), pixels: (f64, f64)) -> Self {
        Self { lines, pixels }
    }

    /// Returns `true` when both line and pixel deltas are `(0.0, 0.0)`.
    pub fn is_zero(&self) -> bool {
        self.lines == (0.0, 0.0) && self.pixels == (0.0, 0.0)
    }
}

/// Persistent keyboard state resource tracking currently held keys and
/// per-tick press/release edge transitions.
///
/// Resources cannot be broadcast as events:
///
/// ```compile_fail,E0277
/// use eqx_core::prelude::App;
/// use eqx_utils::prelude::KeyboardState;
///
/// let mut app = App::init();
/// app.context_mut().send_event(KeyboardState::new());
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct KeyboardState {
    pressed: HashSet<KeyCode>,
    just_pressed: HashSet<KeyCode>,
    just_released: HashSet<KeyCode>,
}

impl KeyboardState {
    /// Creates an empty keyboard state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns `true` while `key` is currently held down.
    pub fn is_pressed(&self, key: KeyCode) -> bool {
        self.pressed.contains(&key)
    }

    /// Returns `true` if `key` transitioned from up to down since the last
    /// [`Self::clear_transitions`].
    pub fn just_pressed(&self, key: KeyCode) -> bool {
        self.just_pressed.contains(&key)
    }

    /// Returns `true` if `key` transitioned from down to up since the last
    /// [`Self::clear_transitions`].
    pub fn just_released(&self, key: KeyCode) -> bool {
        self.just_released.contains(&key)
    }

    /// Applies one native [`KeyboardInput`] event to persistent key state.
    pub fn handle_event(&mut self, event: KeyboardInput) {
        match event.state {
            ButtonState::Pressed => {
                if event.repeat {
                    self.pressed.insert(event.key);
                    return;
                }
                if self.pressed.insert(event.key) {
                    self.just_pressed.insert(event.key);
                }
            }
            ButtonState::Released => {
                if self.pressed.remove(&event.key) {
                    self.just_released.insert(event.key);
                }
            }
        }
    }

    /// Clears per-tick press and release edge transitions while keeping held
    /// keys intact.
    pub fn clear_transitions(&mut self) {
        self.just_pressed.clear();
        self.just_released.clear();
    }

    /// Clears all held keys and edge transitions (for example on focus loss).
    pub fn clear(&mut self) {
        self.pressed.clear();
        self.just_pressed.clear();
        self.just_released.clear();
    }
}

impl Resource for KeyboardState {}

/// Persistent mouse state resource tracking held buttons, per-tick button
/// transitions, absolute window cursor position, window-space cursor delta,
/// raw sensor motion delta, and unit-separated scroll deltas.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct MouseState {
    pressed: HashSet<MouseButton>,
    just_pressed: HashSet<MouseButton>,
    just_released: HashSet<MouseButton>,
    position: Option<(f64, f64)>,
    cursor_delta: (f64, f64),
    motion_delta: (f64, f64),
    scroll: ScrollDelta,
}

impl MouseState {
    /// Creates an empty mouse state with unknown cursor position.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns `true` while `button` is currently held down.
    pub fn is_pressed(&self, button: MouseButton) -> bool {
        self.pressed.contains(&button)
    }

    /// Returns `true` if `button` transitioned from up to down since the last
    /// [`Self::clear_transitions`].
    pub fn just_pressed(&self, button: MouseButton) -> bool {
        self.just_pressed.contains(&button)
    }

    /// Returns `true` if `button` transitioned from down to up since the last
    /// [`Self::clear_transitions`].
    pub fn just_released(&self, button: MouseButton) -> bool {
        self.just_released.contains(&button)
    }

    /// Returns the latest absolute window-space cursor position in physical
    /// pixels, or `None` before the first move or after cursor exit/focus loss.
    pub fn position(&self) -> Option<(f64, f64)> {
        self.position
    }

    /// Returns window-space cursor displacement accumulated from
    /// [`CursorMoved`] events since the last [`Self::clear_transitions`].
    pub fn cursor_delta(&self) -> (f64, f64) {
        self.cursor_delta
    }

    /// Returns raw sensor displacement accumulated from [`MouseMotion`] events
    /// since the last [`Self::clear_transitions`].
    pub fn motion_delta(&self) -> (f64, f64) {
        self.motion_delta
    }

    /// Returns unit-separated scroll deltas accumulated from [`MouseWheel`]
    /// events since the last [`Self::clear_transitions`].
    pub fn scroll(&self) -> ScrollDelta {
        self.scroll
    }

    /// Applies one native [`MouseButtonInput`] event to button state.
    pub fn handle_button_event(&mut self, event: MouseButtonInput) {
        match event.state {
            ButtonState::Pressed => {
                if self.pressed.insert(event.button) {
                    self.just_pressed.insert(event.button);
                }
            }
            ButtonState::Released => {
                if self.pressed.remove(&event.button) {
                    self.just_released.insert(event.button);
                }
            }
        }
    }

    /// Updates absolute window cursor position and accumulates window-space
    /// [`Self::cursor_delta`] when a previous position was known.
    pub fn handle_cursor_moved(&mut self, event: CursorMoved) {
        if let Some((prev_x, prev_y)) = self.position {
            self.cursor_delta.0 += event.x - prev_x;
            self.cursor_delta.1 += event.y - prev_y;
        }
        self.position = Some((event.x, event.y));
    }

    /// Accumulates raw sensor displacement from [`MouseMotion`].
    pub fn handle_motion(&mut self, event: MouseMotion) {
        self.motion_delta.0 += event.dx;
        self.motion_delta.1 += event.dy;
    }

    /// Accumulates scroll displacement from [`MouseWheel`] into its matching
    /// unit field on [`ScrollDelta`].
    pub fn handle_wheel(&mut self, event: MouseWheel) {
        match event.unit {
            MouseScrollUnit::Line => {
                self.scroll.lines.0 += event.x;
                self.scroll.lines.1 += event.y;
            }
            MouseScrollUnit::Pixel => {
                self.scroll.pixels.0 += event.x;
                self.scroll.pixels.1 += event.y;
            }
        }
    }

    /// Clears the known cursor position (for example on `CursorLeft`) without
    /// releasing held buttons.
    pub fn clear_position(&mut self) {
        self.position = None;
    }

    /// Clears per-tick button transitions and zeroes cursor, motion, and
    /// scroll deltas while preserving held buttons and cursor position.
    pub fn clear_transitions(&mut self) {
        self.just_pressed.clear();
        self.just_released.clear();
        self.cursor_delta = (0.0, 0.0);
        self.motion_delta = (0.0, 0.0);
        self.scroll = ScrollDelta::default();
    }

    /// Resets all mouse state, including held buttons, transitions, cursor
    /// position, deltas, and scroll (for example on focus loss).
    pub fn clear(&mut self) {
        self.pressed.clear();
        self.just_pressed.clear();
        self.just_released.clear();
        self.position = None;
        self.cursor_delta = (0.0, 0.0);
        self.motion_delta = (0.0, 0.0);
        self.scroll = ScrollDelta::default();
    }
}

impl Resource for MouseState {}

#[cfg(test)]
mod tests {
    use eqx_core::prelude::{App, EventTracker, ResourcePermission};

    use super::*;

    #[test]
    fn keyboard_four_frame_press_hold_release_lifecycle() {
        let mut kb = KeyboardState::new();
        assert!(!kb.is_pressed(KeyCode::KeyW));
        assert!(!kb.just_pressed(KeyCode::KeyW));
        assert!(!kb.just_released(KeyCode::KeyW));

        // Frame 1: initial press.
        kb.handle_event(KeyboardInput::new(
            KeyCode::KeyW,
            ButtonState::Pressed,
            false,
        ));
        assert!(kb.is_pressed(KeyCode::KeyW));
        assert!(kb.just_pressed(KeyCode::KeyW));
        assert!(!kb.just_released(KeyCode::KeyW));

        // Frame 2: held after clear_transitions().
        kb.clear_transitions();
        assert!(kb.is_pressed(KeyCode::KeyW));
        assert!(!kb.just_pressed(KeyCode::KeyW));
        assert!(!kb.just_released(KeyCode::KeyW));

        // Frame 3: release.
        kb.handle_event(KeyboardInput::new(
            KeyCode::KeyW,
            ButtonState::Released,
            false,
        ));
        assert!(!kb.is_pressed(KeyCode::KeyW));
        assert!(!kb.just_pressed(KeyCode::KeyW));
        assert!(kb.just_released(KeyCode::KeyW));

        // Frame 4: idle after clear_transitions().
        kb.clear_transitions();
        assert!(!kb.is_pressed(KeyCode::KeyW));
        assert!(!kb.just_pressed(KeyCode::KeyW));
        assert!(!kb.just_released(KeyCode::KeyW));
    }

    #[test]
    fn keyboard_auto_repeat_never_triggers_just_pressed() {
        let mut kb = KeyboardState::new();

        // Repeat while already held.
        kb.handle_event(KeyboardInput::new(
            KeyCode::KeyA,
            ButtonState::Pressed,
            false,
        ));
        kb.clear_transitions();
        kb.handle_event(KeyboardInput::new(
            KeyCode::KeyA,
            ButtonState::Pressed,
            true,
        ));
        assert!(kb.is_pressed(KeyCode::KeyA));
        assert!(!kb.just_pressed(KeyCode::KeyA));

        // Repeat arriving for a key not yet marked pressed (e.g., focus returned mid-hold).
        kb.handle_event(KeyboardInput::new(
            KeyCode::KeyD,
            ButtonState::Pressed,
            true,
        ));
        assert!(kb.is_pressed(KeyCode::KeyD));
        assert!(!kb.just_pressed(KeyCode::KeyD));
    }

    #[test]
    fn keyboard_duplicate_press_and_stray_release_are_suppressed() {
        let mut kb = KeyboardState::new();

        kb.handle_event(KeyboardInput::new(
            KeyCode::Space,
            ButtonState::Pressed,
            false,
        ));
        kb.clear_transitions();
        kb.handle_event(KeyboardInput::new(
            KeyCode::Space,
            ButtonState::Pressed,
            false,
        ));
        assert!(kb.is_pressed(KeyCode::Space));
        assert!(!kb.just_pressed(KeyCode::Space));

        kb.handle_event(KeyboardInput::new(
            KeyCode::Escape,
            ButtonState::Released,
            false,
        ));
        assert!(!kb.is_pressed(KeyCode::Escape));
        assert!(!kb.just_released(KeyCode::Escape));
    }

    #[test]
    fn keyboard_same_frame_tap_preserves_both_transitions() {
        let mut kb = KeyboardState::new();
        kb.handle_event(KeyboardInput::new(
            KeyCode::Space,
            ButtonState::Pressed,
            false,
        ));
        kb.handle_event(KeyboardInput::new(
            KeyCode::Space,
            ButtonState::Released,
            false,
        ));

        assert!(!kb.is_pressed(KeyCode::Space));
        assert!(kb.just_pressed(KeyCode::Space));
        assert!(kb.just_released(KeyCode::Space));
    }

    #[test]
    fn keyboard_clear_wipes_held_keys_and_transitions() {
        let mut kb = KeyboardState::new();
        kb.handle_event(KeyboardInput::new(
            KeyCode::KeyW,
            ButtonState::Pressed,
            false,
        ));
        kb.handle_event(KeyboardInput::new(
            KeyCode::KeyS,
            ButtonState::Pressed,
            false,
        ));
        kb.handle_event(KeyboardInput::new(
            KeyCode::KeyS,
            ButtonState::Released,
            false,
        ));
        assert!(kb.is_pressed(KeyCode::KeyW));
        assert!(kb.just_pressed(KeyCode::KeyW));
        assert!(kb.just_released(KeyCode::KeyS));

        kb.clear();
        assert!(!kb.is_pressed(KeyCode::KeyW));
        assert!(!kb.just_pressed(KeyCode::KeyW));
        assert!(!kb.just_released(KeyCode::KeyW));
        assert!(!kb.just_pressed(KeyCode::KeyS));
        assert!(!kb.just_released(KeyCode::KeyS));
    }

    #[test]
    fn mouse_buttons_cursor_motion_scroll_and_clear_semantics() {
        let mut mouse = MouseState::new();
        assert_eq!(mouse.position(), None);
        assert_eq!(mouse.cursor_delta(), (0.0, 0.0));
        assert_eq!(mouse.motion_delta(), (0.0, 0.0));
        assert!(mouse.scroll().is_zero());

        // Button hold, duplicate press suppression, stray release suppression, same-frame click.
        mouse.handle_button_event(MouseButtonInput::new(
            MouseButton::Left,
            ButtonState::Pressed,
        ));
        assert!(mouse.is_pressed(MouseButton::Left));
        assert!(mouse.just_pressed(MouseButton::Left));
        mouse.clear_transitions();
        mouse.handle_button_event(MouseButtonInput::new(
            MouseButton::Left,
            ButtonState::Pressed,
        ));
        assert!(mouse.is_pressed(MouseButton::Left));
        assert!(!mouse.just_pressed(MouseButton::Left));

        mouse.handle_button_event(MouseButtonInput::new(
            MouseButton::Right,
            ButtonState::Released,
        ));
        assert!(!mouse.just_released(MouseButton::Right));

        mouse.handle_button_event(MouseButtonInput::new(
            MouseButton::Middle,
            ButtonState::Pressed,
        ));
        mouse.handle_button_event(MouseButtonInput::new(
            MouseButton::Middle,
            ButtonState::Released,
        ));
        assert!(!mouse.is_pressed(MouseButton::Middle));
        assert!(mouse.just_pressed(MouseButton::Middle));
        assert!(mouse.just_released(MouseButton::Middle));

        // CursorMoved telescoping delta (zero on first move) + independent MouseMotion.
        mouse.handle_cursor_moved(CursorMoved::new(120.0, 80.0));
        assert_eq!(mouse.position(), Some((120.0, 80.0)));
        assert_eq!(mouse.cursor_delta(), (0.0, 0.0));

        mouse.handle_cursor_moved(CursorMoved::new(135.0, 70.0));
        mouse.handle_cursor_moved(CursorMoved::new(130.0, 75.0));
        mouse.handle_motion(MouseMotion::new(4.5, -2.0));
        mouse.handle_motion(MouseMotion::new(-1.5, 3.0));
        assert_eq!(mouse.position(), Some((130.0, 75.0)));
        assert_eq!(mouse.cursor_delta(), (10.0, -5.0));
        assert_eq!(mouse.motion_delta(), (3.0, 1.0));

        // Unit-separated scroll accumulation across multiple events per unit,
        // verifying is_zero() detects lines-only and pixels-only deltas independently.
        mouse.handle_wheel(MouseWheel::new(MouseScrollUnit::Line, 0.5, 1.0));
        assert!(!mouse.scroll().is_zero());
        mouse.handle_wheel(MouseWheel::new(MouseScrollUnit::Line, -0.25, 0.5));
        assert_eq!(mouse.scroll().lines, (0.25, 1.5));
        assert_eq!(mouse.scroll().pixels, (0.0, 0.0));

        mouse.handle_wheel(MouseWheel::new(MouseScrollUnit::Pixel, 2.5, -12.0));
        mouse.handle_wheel(MouseWheel::new(MouseScrollUnit::Pixel, -0.5, 4.0));
        assert_eq!(mouse.scroll().lines, (0.25, 1.5));
        assert_eq!(mouse.scroll().pixels, (2.0, -8.0));
        assert!(!mouse.scroll().is_zero());

        // clear_transitions zeroes deltas, scroll, and edge flags while keeping pressed & position.
        mouse.clear_transitions();
        assert!(mouse.is_pressed(MouseButton::Left));
        assert!(!mouse.just_pressed(MouseButton::Middle));
        assert!(!mouse.just_released(MouseButton::Middle));
        assert_eq!(mouse.position(), Some((130.0, 75.0)));
        assert_eq!(mouse.cursor_delta(), (0.0, 0.0));
        assert_eq!(mouse.motion_delta(), (0.0, 0.0));
        assert!(mouse.scroll().is_zero());

        // Verify pixels-only scroll flips is_zero() independently of lines.
        mouse.handle_wheel(MouseWheel::new(MouseScrollUnit::Pixel, 1.0, 0.0));
        assert_eq!(mouse.scroll().lines, (0.0, 0.0));
        assert!(!mouse.scroll().is_zero());
        mouse.clear_transitions();
        assert!(mouse.scroll().is_zero());

        // clear_position preserves held buttons and avoids a jump delta on re-entry.
        mouse.clear_position();
        assert_eq!(mouse.position(), None);
        assert!(mouse.is_pressed(MouseButton::Left));
        mouse.handle_cursor_moved(CursorMoved::new(300.0, 400.0));
        assert_eq!(mouse.position(), Some((300.0, 400.0)));
        assert_eq!(mouse.cursor_delta(), (0.0, 0.0));

        // Populate every tracked field (held button, just_pressed, just_released,
        // non-zero cursor_delta, motion_delta, and scroll) before full clear().
        mouse.handle_button_event(MouseButtonInput::new(
            MouseButton::Right,
            ButtonState::Pressed,
        ));
        mouse.handle_button_event(MouseButtonInput::new(
            MouseButton::Right,
            ButtonState::Released,
        ));
        mouse.handle_cursor_moved(CursorMoved::new(315.0, 390.0));
        mouse.handle_motion(MouseMotion::new(1.0, 2.0));
        mouse.handle_wheel(MouseWheel::new(MouseScrollUnit::Line, 1.0, 0.0));
        assert!(mouse.is_pressed(MouseButton::Left));
        assert!(mouse.just_pressed(MouseButton::Right));
        assert!(mouse.just_released(MouseButton::Right));
        assert_eq!(mouse.cursor_delta(), (15.0, -10.0));
        assert_eq!(mouse.motion_delta(), (1.0, 2.0));
        assert!(!mouse.scroll().is_zero());

        mouse.clear();
        assert!(!mouse.is_pressed(MouseButton::Left));
        assert!(!mouse.just_pressed(MouseButton::Right));
        assert!(!mouse.just_released(MouseButton::Right));
        assert_eq!(mouse.position(), None);
        assert_eq!(mouse.cursor_delta(), (0.0, 0.0));
        assert_eq!(mouse.motion_delta(), (0.0, 0.0));
        assert!(mouse.scroll().is_zero());
    }

    #[test]
    fn input_types_integrate_with_app_context_resources_and_events() {
        let mut app = App::init();
        let ctx = app.context_mut();

        ctx.insert_resource(KeyboardState::new(), ResourcePermission::ReadOnly)
            .unwrap();
        ctx.insert_resource(MouseState::new(), ResourcePermission::ReadOnly)
            .unwrap();
        assert!(ctx.resource::<KeyboardState>().is_some());
        assert!(ctx.resource::<MouseState>().is_some());

        let key_ev = KeyboardInput::new(KeyCode::KeyW, ButtonState::Pressed, false);
        let btn_ev = MouseButtonInput::new(MouseButton::Other(7), ButtonState::Pressed);
        let cur_ev = CursorMoved::new(10.0, 20.0);
        let mot_ev = MouseMotion::new(1.5, -2.5);
        let whl_ev = MouseWheel::new(MouseScrollUnit::Pixel, 0.0, 12.0);

        ctx.send_event(key_ev);
        ctx.send_event(btn_ev);
        ctx.send_event(cur_ev);
        ctx.send_event(mot_ev);
        ctx.send_event(whl_ev);

        let mut key_tracker = EventTracker::<KeyboardInput>::new();
        let mut btn_tracker = EventTracker::<MouseButtonInput>::new();
        let mut cursor_tracker = EventTracker::<CursorMoved>::new();
        let mut motion_tracker = EventTracker::<MouseMotion>::new();
        let mut wheel_tracker = EventTracker::<MouseWheel>::new();

        assert_eq!(ctx.collect_events(&mut key_tracker), vec![key_ev]);
        assert_eq!(ctx.collect_events(&mut btn_tracker), vec![btn_ev]);
        assert_eq!(ctx.collect_events(&mut cursor_tracker), vec![cur_ev]);
        assert_eq!(ctx.collect_events(&mut motion_tracker), vec![mot_ev]);
        assert_eq!(ctx.collect_events(&mut wheel_tracker), vec![whl_ev]);
    }

    #[test]
    fn input_state_equality_compares_full_snapshot_state() {
        let mut kb_a = KeyboardState::new();
        let mut kb_b = KeyboardState::new();
        assert_eq!(kb_a, kb_b);

        kb_a.handle_event(KeyboardInput::new(
            KeyCode::KeyW,
            ButtonState::Pressed,
            false,
        ));
        assert_ne!(kb_a, kb_b);

        kb_b.handle_event(KeyboardInput::new(
            KeyCode::KeyW,
            ButtonState::Pressed,
            false,
        ));
        assert_eq!(kb_a, kb_b);

        // Transition state participates in snapshot equality.
        kb_b.clear_transitions();
        assert_ne!(kb_a, kb_b);
        kb_a.clear_transitions();
        assert_eq!(kb_a, kb_b);

        let mut mouse_a = MouseState::new();
        let mut mouse_b = MouseState::new();
        assert_eq!(mouse_a, mouse_b);

        mouse_a.handle_cursor_moved(CursorMoved::new(10.0, 20.0));
        mouse_a.handle_motion(MouseMotion::new(1.5, -2.5));
        mouse_a.handle_wheel(MouseWheel::new(MouseScrollUnit::Line, 0.0, 1.0));
        assert_ne!(mouse_a, mouse_b);

        mouse_b.handle_cursor_moved(CursorMoved::new(10.0, 20.0));
        mouse_b.handle_motion(MouseMotion::new(1.5, -2.5));
        mouse_b.handle_wheel(MouseWheel::new(MouseScrollUnit::Line, 0.0, 1.0));
        assert_eq!(mouse_a, mouse_b);

        mouse_b.clear_transitions();
        assert_ne!(mouse_a, mouse_b);
    }

    #[test]
    fn runner_owned_read_only_input_resources_block_module_mutation() {
        use eqx_core::prelude::{AppContext, AppExit, Module, Runner};
        use eqx_core::resources::Error as ResourceError;
        use eqx_core::runner::AppSession;

        struct DrivingRunner;
        impl Runner for DrivingRunner {
            fn run(self: Box<Self>, mut app: AppSession<'_>) -> AppExit {
                app.context_mut()
                    .insert_resource(KeyboardState::new(), ResourcePermission::ReadOnly)
                    .unwrap();
                app.context_mut()
                    .insert_resource(MouseState::new(), ResourcePermission::ReadOnly)
                    .unwrap();
                app.init_modules();

                app.context_mut()
                    .resource_mut::<KeyboardState>()
                    .unwrap()
                    .unwrap()
                    .handle_event(KeyboardInput::new(
                        KeyCode::KeyW,
                        ButtonState::Pressed,
                        false,
                    ));
                app.context_mut()
                    .resource_mut::<MouseState>()
                    .unwrap()
                    .unwrap()
                    .handle_motion(MouseMotion::new(3.0, -1.0));

                app.tick();

                app.context_mut()
                    .resource_mut::<KeyboardState>()
                    .unwrap()
                    .unwrap()
                    .clear_transitions();
                app.context_mut()
                    .resource_mut::<MouseState>()
                    .unwrap()
                    .unwrap()
                    .clear_transitions();

                app.exit_status().unwrap_or(AppExit::Success)
            }
        }

        struct ModuleRan;
        impl Resource for ModuleRan {}

        struct ReaderModule;
        impl Module for ReaderModule {
            fn update(&mut self, ctx: &mut AppContext) {
                let kb = ctx.resource::<KeyboardState>().unwrap();
                assert!(kb.is_pressed(KeyCode::KeyW));
                assert!(kb.just_pressed(KeyCode::KeyW));

                let mouse = ctx.resource::<MouseState>().unwrap();
                assert_eq!(mouse.motion_delta(), (3.0, -1.0));

                assert_eq!(
                    ctx.resource_mut::<KeyboardState>(),
                    Err(ResourceError::ReadOnly)
                );
                assert_eq!(
                    ctx.resource_mut::<MouseState>(),
                    Err(ResourceError::ReadOnly)
                );
                assert_eq!(
                    ctx.remove_resource::<KeyboardState>(),
                    Err(ResourceError::OwnerOnlyRemoval)
                );
                assert_eq!(
                    ctx.remove_resource::<MouseState>(),
                    Err(ResourceError::OwnerOnlyRemoval)
                );

                ctx.insert_resource(ModuleRan, ResourcePermission::ReadOnly)
                    .unwrap();
                ctx.send_event(AppExit::Success);
            }
        }

        let mut app = App::init();
        app.with_runner(DrivingRunner).add_module(ReaderModule);
        assert_eq!(app.run(), AppExit::Success);
        assert!(app.context().resource::<ModuleRan>().is_some());

        let kb = app.context().resource::<KeyboardState>().unwrap();
        assert!(kb.is_pressed(KeyCode::KeyW));
        assert!(!kb.just_pressed(KeyCode::KeyW));
        let mouse = app.context().resource::<MouseState>().unwrap();
        assert_eq!(mouse.motion_delta(), (0.0, 0.0));
    }
}
