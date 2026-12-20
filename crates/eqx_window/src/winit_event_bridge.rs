//! Private translation layer between `winit` 0.30 types and Equivarx-native
//! input and window events.

use eqx_utils::input::{
    ButtonState, CursorMoved, KeyCode, KeyboardInput, MouseButton, MouseMotion, MouseScrollUnit,
    MouseWheel,
};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, KeyEvent, MouseButton as WinitMouseButton, MouseScrollDelta};
use winit::keyboard::{KeyCode as WinitKeyCode, PhysicalKey};
use winit::window::CursorGrabMode as WinitCursorGrabMode;

use crate::events::{CursorGrabMode, WindowFocused, WindowResized, WindowScaleFactorChanged};

pub(crate) fn translate_key_code(code: WinitKeyCode) -> Option<KeyCode> {
    match code {
        WinitKeyCode::KeyA => Some(KeyCode::KeyA),
        WinitKeyCode::KeyB => Some(KeyCode::KeyB),
        WinitKeyCode::KeyC => Some(KeyCode::KeyC),
        WinitKeyCode::KeyD => Some(KeyCode::KeyD),
        WinitKeyCode::KeyE => Some(KeyCode::KeyE),
        WinitKeyCode::KeyF => Some(KeyCode::KeyF),
        WinitKeyCode::KeyG => Some(KeyCode::KeyG),
        WinitKeyCode::KeyH => Some(KeyCode::KeyH),
        WinitKeyCode::KeyI => Some(KeyCode::KeyI),
        WinitKeyCode::KeyJ => Some(KeyCode::KeyJ),
        WinitKeyCode::KeyK => Some(KeyCode::KeyK),
        WinitKeyCode::KeyL => Some(KeyCode::KeyL),
        WinitKeyCode::KeyM => Some(KeyCode::KeyM),
        WinitKeyCode::KeyN => Some(KeyCode::KeyN),
        WinitKeyCode::KeyO => Some(KeyCode::KeyO),
        WinitKeyCode::KeyP => Some(KeyCode::KeyP),
        WinitKeyCode::KeyQ => Some(KeyCode::KeyQ),
        WinitKeyCode::KeyR => Some(KeyCode::KeyR),
        WinitKeyCode::KeyS => Some(KeyCode::KeyS),
        WinitKeyCode::KeyT => Some(KeyCode::KeyT),
        WinitKeyCode::KeyU => Some(KeyCode::KeyU),
        WinitKeyCode::KeyV => Some(KeyCode::KeyV),
        WinitKeyCode::KeyW => Some(KeyCode::KeyW),
        WinitKeyCode::KeyX => Some(KeyCode::KeyX),
        WinitKeyCode::KeyY => Some(KeyCode::KeyY),
        WinitKeyCode::KeyZ => Some(KeyCode::KeyZ),
        WinitKeyCode::Digit0 => Some(KeyCode::Digit0),
        WinitKeyCode::Digit1 => Some(KeyCode::Digit1),
        WinitKeyCode::Digit2 => Some(KeyCode::Digit2),
        WinitKeyCode::Digit3 => Some(KeyCode::Digit3),
        WinitKeyCode::Digit4 => Some(KeyCode::Digit4),
        WinitKeyCode::Digit5 => Some(KeyCode::Digit5),
        WinitKeyCode::Digit6 => Some(KeyCode::Digit6),
        WinitKeyCode::Digit7 => Some(KeyCode::Digit7),
        WinitKeyCode::Digit8 => Some(KeyCode::Digit8),
        WinitKeyCode::Digit9 => Some(KeyCode::Digit9),
        WinitKeyCode::F1 => Some(KeyCode::F1),
        WinitKeyCode::F2 => Some(KeyCode::F2),
        WinitKeyCode::F3 => Some(KeyCode::F3),
        WinitKeyCode::F4 => Some(KeyCode::F4),
        WinitKeyCode::F5 => Some(KeyCode::F5),
        WinitKeyCode::F6 => Some(KeyCode::F6),
        WinitKeyCode::F7 => Some(KeyCode::F7),
        WinitKeyCode::F8 => Some(KeyCode::F8),
        WinitKeyCode::F9 => Some(KeyCode::F9),
        WinitKeyCode::F10 => Some(KeyCode::F10),
        WinitKeyCode::F11 => Some(KeyCode::F11),
        WinitKeyCode::F12 => Some(KeyCode::F12),
        WinitKeyCode::ArrowUp => Some(KeyCode::ArrowUp),
        WinitKeyCode::ArrowDown => Some(KeyCode::ArrowDown),
        WinitKeyCode::ArrowLeft => Some(KeyCode::ArrowLeft),
        WinitKeyCode::ArrowRight => Some(KeyCode::ArrowRight),
        WinitKeyCode::Space => Some(KeyCode::Space),
        WinitKeyCode::Enter => Some(KeyCode::Enter),
        WinitKeyCode::Escape => Some(KeyCode::Escape),
        WinitKeyCode::Tab => Some(KeyCode::Tab),
        WinitKeyCode::Backspace => Some(KeyCode::Backspace),
        WinitKeyCode::Delete => Some(KeyCode::Delete),
        WinitKeyCode::Insert => Some(KeyCode::Insert),
        WinitKeyCode::Home => Some(KeyCode::Home),
        WinitKeyCode::End => Some(KeyCode::End),
        WinitKeyCode::PageUp => Some(KeyCode::PageUp),
        WinitKeyCode::PageDown => Some(KeyCode::PageDown),
        WinitKeyCode::ShiftLeft => Some(KeyCode::ShiftLeft),
        WinitKeyCode::ShiftRight => Some(KeyCode::ShiftRight),
        WinitKeyCode::ControlLeft => Some(KeyCode::ControlLeft),
        WinitKeyCode::ControlRight => Some(KeyCode::ControlRight),
        WinitKeyCode::AltLeft => Some(KeyCode::AltLeft),
        WinitKeyCode::AltRight => Some(KeyCode::AltRight),
        WinitKeyCode::SuperLeft => Some(KeyCode::SuperLeft),
        WinitKeyCode::SuperRight => Some(KeyCode::SuperRight),
        WinitKeyCode::Minus => Some(KeyCode::Minus),
        WinitKeyCode::Equal => Some(KeyCode::Equal),
        WinitKeyCode::BracketLeft => Some(KeyCode::BracketLeft),
        WinitKeyCode::BracketRight => Some(KeyCode::BracketRight),
        WinitKeyCode::Backslash => Some(KeyCode::Backslash),
        WinitKeyCode::Semicolon => Some(KeyCode::Semicolon),
        WinitKeyCode::Quote => Some(KeyCode::Quote),
        WinitKeyCode::Backquote => Some(KeyCode::Backquote),
        WinitKeyCode::Comma => Some(KeyCode::Comma),
        WinitKeyCode::Period => Some(KeyCode::Period),
        WinitKeyCode::Slash => Some(KeyCode::Slash),
        _ => None,
    }
}

pub(crate) fn translate_button_state(state: ElementState) -> ButtonState {
    match state {
        ElementState::Pressed => ButtonState::Pressed,
        ElementState::Released => ButtonState::Released,
    }
}

fn translate_key_fields(
    physical_key: PhysicalKey,
    state: ElementState,
    repeat: bool,
    is_synthetic: bool,
) -> Option<KeyboardInput> {
    let PhysicalKey::Code(code) = physical_key else {
        return None;
    };
    let key = translate_key_code(code)?;
    // Treat synthetic focus-gain presses like repeats so already-held keys
    // populate KeyboardState::is_pressed without firing spurious just_pressed
    // edge triggers; synthetic releases remain non-repeat releases.
    let effective_repeat = repeat || (is_synthetic && state == ElementState::Pressed);
    Some(KeyboardInput::new(
        key,
        translate_button_state(state),
        effective_repeat,
    ))
}

pub(crate) fn translate_key_event(event: &KeyEvent, is_synthetic: bool) -> Option<KeyboardInput> {
    translate_key_fields(event.physical_key, event.state, event.repeat, is_synthetic)
}

pub(crate) fn translate_mouse_button(button: WinitMouseButton) -> MouseButton {
    match button {
        WinitMouseButton::Left => MouseButton::Left,
        WinitMouseButton::Right => MouseButton::Right,
        WinitMouseButton::Middle => MouseButton::Middle,
        WinitMouseButton::Back => MouseButton::Back,
        WinitMouseButton::Forward => MouseButton::Forward,
        WinitMouseButton::Other(id) => MouseButton::Other(id),
    }
}

pub(crate) fn translate_cursor_moved(position: PhysicalPosition<f64>) -> CursorMoved {
    CursorMoved::new(position.x, position.y)
}

pub(crate) fn translate_mouse_motion(delta: (f64, f64)) -> MouseMotion {
    MouseMotion::new(delta.0, delta.1)
}

pub(crate) fn translate_scroll_delta(delta: MouseScrollDelta) -> MouseWheel {
    match delta {
        MouseScrollDelta::LineDelta(x, y) => {
            MouseWheel::new(MouseScrollUnit::Line, f64::from(x), f64::from(y))
        }
        MouseScrollDelta::PixelDelta(pos) => MouseWheel::new(MouseScrollUnit::Pixel, pos.x, pos.y),
    }
}

pub(crate) fn translate_window_resized(size: PhysicalSize<u32>) -> WindowResized {
    WindowResized::new(size.width, size.height)
}

pub(crate) fn translate_window_focused(focused: bool) -> WindowFocused {
    WindowFocused::new(focused)
}

pub(crate) fn translate_window_scale_factor(scale_factor: f64) -> WindowScaleFactorChanged {
    WindowScaleFactorChanged::new(scale_factor)
}

pub(crate) fn translate_cursor_grab_mode(mode: CursorGrabMode) -> WinitCursorGrabMode {
    match mode {
        CursorGrabMode::None => WinitCursorGrabMode::None,
        CursorGrabMode::Confined => WinitCursorGrabMode::Confined,
        CursorGrabMode::Locked => WinitCursorGrabMode::Locked,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_all_82_key_codes_and_ignores_unmapped_keys() {
        let mappings: [(WinitKeyCode, KeyCode); 82] = [
            (WinitKeyCode::KeyA, KeyCode::KeyA),
            (WinitKeyCode::KeyB, KeyCode::KeyB),
            (WinitKeyCode::KeyC, KeyCode::KeyC),
            (WinitKeyCode::KeyD, KeyCode::KeyD),
            (WinitKeyCode::KeyE, KeyCode::KeyE),
            (WinitKeyCode::KeyF, KeyCode::KeyF),
            (WinitKeyCode::KeyG, KeyCode::KeyG),
            (WinitKeyCode::KeyH, KeyCode::KeyH),
            (WinitKeyCode::KeyI, KeyCode::KeyI),
            (WinitKeyCode::KeyJ, KeyCode::KeyJ),
            (WinitKeyCode::KeyK, KeyCode::KeyK),
            (WinitKeyCode::KeyL, KeyCode::KeyL),
            (WinitKeyCode::KeyM, KeyCode::KeyM),
            (WinitKeyCode::KeyN, KeyCode::KeyN),
            (WinitKeyCode::KeyO, KeyCode::KeyO),
            (WinitKeyCode::KeyP, KeyCode::KeyP),
            (WinitKeyCode::KeyQ, KeyCode::KeyQ),
            (WinitKeyCode::KeyR, KeyCode::KeyR),
            (WinitKeyCode::KeyS, KeyCode::KeyS),
            (WinitKeyCode::KeyT, KeyCode::KeyT),
            (WinitKeyCode::KeyU, KeyCode::KeyU),
            (WinitKeyCode::KeyV, KeyCode::KeyV),
            (WinitKeyCode::KeyW, KeyCode::KeyW),
            (WinitKeyCode::KeyX, KeyCode::KeyX),
            (WinitKeyCode::KeyY, KeyCode::KeyY),
            (WinitKeyCode::KeyZ, KeyCode::KeyZ),
            (WinitKeyCode::Digit0, KeyCode::Digit0),
            (WinitKeyCode::Digit1, KeyCode::Digit1),
            (WinitKeyCode::Digit2, KeyCode::Digit2),
            (WinitKeyCode::Digit3, KeyCode::Digit3),
            (WinitKeyCode::Digit4, KeyCode::Digit4),
            (WinitKeyCode::Digit5, KeyCode::Digit5),
            (WinitKeyCode::Digit6, KeyCode::Digit6),
            (WinitKeyCode::Digit7, KeyCode::Digit7),
            (WinitKeyCode::Digit8, KeyCode::Digit8),
            (WinitKeyCode::Digit9, KeyCode::Digit9),
            (WinitKeyCode::F1, KeyCode::F1),
            (WinitKeyCode::F2, KeyCode::F2),
            (WinitKeyCode::F3, KeyCode::F3),
            (WinitKeyCode::F4, KeyCode::F4),
            (WinitKeyCode::F5, KeyCode::F5),
            (WinitKeyCode::F6, KeyCode::F6),
            (WinitKeyCode::F7, KeyCode::F7),
            (WinitKeyCode::F8, KeyCode::F8),
            (WinitKeyCode::F9, KeyCode::F9),
            (WinitKeyCode::F10, KeyCode::F10),
            (WinitKeyCode::F11, KeyCode::F11),
            (WinitKeyCode::F12, KeyCode::F12),
            (WinitKeyCode::ArrowUp, KeyCode::ArrowUp),
            (WinitKeyCode::ArrowDown, KeyCode::ArrowDown),
            (WinitKeyCode::ArrowLeft, KeyCode::ArrowLeft),
            (WinitKeyCode::ArrowRight, KeyCode::ArrowRight),
            (WinitKeyCode::Space, KeyCode::Space),
            (WinitKeyCode::Enter, KeyCode::Enter),
            (WinitKeyCode::Escape, KeyCode::Escape),
            (WinitKeyCode::Tab, KeyCode::Tab),
            (WinitKeyCode::Backspace, KeyCode::Backspace),
            (WinitKeyCode::Delete, KeyCode::Delete),
            (WinitKeyCode::Insert, KeyCode::Insert),
            (WinitKeyCode::Home, KeyCode::Home),
            (WinitKeyCode::End, KeyCode::End),
            (WinitKeyCode::PageUp, KeyCode::PageUp),
            (WinitKeyCode::PageDown, KeyCode::PageDown),
            (WinitKeyCode::ShiftLeft, KeyCode::ShiftLeft),
            (WinitKeyCode::ShiftRight, KeyCode::ShiftRight),
            (WinitKeyCode::ControlLeft, KeyCode::ControlLeft),
            (WinitKeyCode::ControlRight, KeyCode::ControlRight),
            (WinitKeyCode::AltLeft, KeyCode::AltLeft),
            (WinitKeyCode::AltRight, KeyCode::AltRight),
            (WinitKeyCode::SuperLeft, KeyCode::SuperLeft),
            (WinitKeyCode::SuperRight, KeyCode::SuperRight),
            (WinitKeyCode::Minus, KeyCode::Minus),
            (WinitKeyCode::Equal, KeyCode::Equal),
            (WinitKeyCode::BracketLeft, KeyCode::BracketLeft),
            (WinitKeyCode::BracketRight, KeyCode::BracketRight),
            (WinitKeyCode::Backslash, KeyCode::Backslash),
            (WinitKeyCode::Semicolon, KeyCode::Semicolon),
            (WinitKeyCode::Quote, KeyCode::Quote),
            (WinitKeyCode::Backquote, KeyCode::Backquote),
            (WinitKeyCode::Comma, KeyCode::Comma),
            (WinitKeyCode::Period, KeyCode::Period),
            (WinitKeyCode::Slash, KeyCode::Slash),
        ];

        for (winit_key, expected) in mappings {
            assert_eq!(translate_key_code(winit_key), Some(expected));
        }

        assert_eq!(translate_key_code(WinitKeyCode::F35), None);
        assert_eq!(translate_key_code(WinitKeyCode::MediaPlayPause), None);
    }

    #[test]
    fn translates_button_mouse_scroll_window_and_cursor_grab_values() {
        assert_eq!(
            translate_button_state(ElementState::Pressed),
            ButtonState::Pressed
        );
        assert_eq!(
            translate_button_state(ElementState::Released),
            ButtonState::Released
        );

        assert_eq!(
            translate_mouse_button(WinitMouseButton::Left),
            MouseButton::Left
        );
        assert_eq!(
            translate_mouse_button(WinitMouseButton::Right),
            MouseButton::Right
        );
        assert_eq!(
            translate_mouse_button(WinitMouseButton::Middle),
            MouseButton::Middle
        );
        assert_eq!(
            translate_mouse_button(WinitMouseButton::Back),
            MouseButton::Back
        );
        assert_eq!(
            translate_mouse_button(WinitMouseButton::Forward),
            MouseButton::Forward
        );
        assert_eq!(
            translate_mouse_button(WinitMouseButton::Other(7)),
            MouseButton::Other(7)
        );

        assert_eq!(
            translate_cursor_moved(PhysicalPosition::new(64.5, 128.25)),
            CursorMoved::new(64.5, 128.25)
        );
        assert_eq!(
            translate_mouse_motion((-3.5, 8.25)),
            MouseMotion::new(-3.5, 8.25)
        );
        assert_eq!(
            translate_scroll_delta(MouseScrollDelta::LineDelta(1.5, -2.0)),
            MouseWheel::new(MouseScrollUnit::Line, 1.5, -2.0)
        );
        assert_eq!(
            translate_scroll_delta(MouseScrollDelta::PixelDelta(PhysicalPosition::new(
                4.25, -16.5
            ))),
            MouseWheel::new(MouseScrollUnit::Pixel, 4.25, -16.5)
        );

        assert_eq!(
            translate_window_resized(PhysicalSize::new(0, 0)),
            WindowResized::new(0, 0)
        );
        assert_eq!(
            translate_window_resized(PhysicalSize::new(1280, 720)),
            WindowResized::new(1280, 720)
        );
        assert_eq!(translate_window_focused(true), WindowFocused::new(true));
        assert_eq!(translate_window_focused(false), WindowFocused::new(false));
        assert_eq!(
            translate_window_scale_factor(2.0),
            WindowScaleFactorChanged::new(2.0)
        );

        assert_eq!(
            translate_cursor_grab_mode(CursorGrabMode::None),
            WinitCursorGrabMode::None
        );
        assert_eq!(
            translate_cursor_grab_mode(CursorGrabMode::Confined),
            WinitCursorGrabMode::Confined
        );
        assert_eq!(
            translate_cursor_grab_mode(CursorGrabMode::Locked),
            WinitCursorGrabMode::Locked
        );
    }

    #[test]
    fn synthetic_press_maps_to_repeat_while_synthetic_release_stays_non_repeat() {
        assert_eq!(
            translate_key_fields(
                PhysicalKey::Code(WinitKeyCode::KeyW),
                ElementState::Pressed,
                false,
                false,
            ),
            Some(KeyboardInput::new(
                KeyCode::KeyW,
                ButtonState::Pressed,
                false
            ))
        );
        assert_eq!(
            translate_key_fields(
                PhysicalKey::Code(WinitKeyCode::KeyW),
                ElementState::Pressed,
                false,
                true,
            ),
            Some(KeyboardInput::new(
                KeyCode::KeyW,
                ButtonState::Pressed,
                true
            ))
        );
        assert_eq!(
            translate_key_fields(
                PhysicalKey::Code(WinitKeyCode::KeyW),
                ElementState::Released,
                false,
                true,
            ),
            Some(KeyboardInput::new(
                KeyCode::KeyW,
                ButtonState::Released,
                false,
            ))
        );
    }
}
