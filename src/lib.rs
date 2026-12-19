pub use eqx_prelude::prelude::*;
pub use eqx_prelude::{core, prelude, utils, window};

#[cfg(test)]
mod tests {
    use crate::core::resources::Error as ResourceError;
    use crate::core::runner::HeadlessRunner;
    use crate::core::runtime::{JoinError, TaskHandle};
    use crate::prelude::{
        App, AppContext, AppExit, ButtonState, Event, EventCursor, FrameClock, FrameTime,
        IoRuntime, KeyCode, KeyboardState, Module, MouseButton, MouseState, Resource,
        ResourcePermission, Runner, ScrollDelta, WindowDisplay,
    };
    use crate::utils::input::{
        ButtonState as QualifiedButtonState, CursorMoved, KeyCode as QualifiedKeyCode,
        KeyboardInput, KeyboardState as QualifiedKeyboardState,
        MouseButton as QualifiedMouseButton, MouseButtonInput, MouseMotion, MouseScrollUnit,
        MouseState as QualifiedMouseState, MouseWheel, ScrollDelta as QualifiedScrollDelta,
    };
    use crate::window::events::{
        CursorCaptureRequest, CursorCaptureState, CursorGrabMode, WindowCloseRequested,
        WindowFocused, WindowResized, WindowScaleFactorChanged,
    };
    use crate::window::prelude::WindowDisplay as QualifiedWindowDisplay;

    #[test]
    fn facade_exports_prelude_and_qualified_modules() {
        let _ = std::any::type_name::<(App, AppContext, FrameTime, IoRuntime)>();
        let _ = std::any::type_name::<(HeadlessRunner, WindowDisplay, QualifiedWindowDisplay)>();
        let _ = std::any::type_name::<(ResourceError, TaskHandle<()>, JoinError)>();
        let _ = std::any::type_name::<(
            QualifiedButtonState,
            QualifiedKeyCode,
            QualifiedKeyboardState,
            QualifiedMouseButton,
            QualifiedMouseState,
            QualifiedScrollDelta,
        )>();

        fn assert_traits<M: Module, R: Resource, E: Event, N: Runner>(
            _perm: ResourcePermission,
            _clock: FrameClock,
            _cursor: EventCursor<E>,
        ) {
            let _ = std::any::type_name::<(M, R, N)>();
        }

        fn assert_event<E: Event>(_: E) {}
        fn assert_resource<R: Resource>(_: R) {}

        struct SmokeRes;
        impl Resource for SmokeRes {}

        assert_traits::<WindowDisplay, SmokeRes, AppExit, HeadlessRunner>(
            ResourcePermission::ReadOnly,
            FrameClock::WallClock,
            EventCursor::<AppExit>::new(),
        );

        // Verify external-crate construction via ::new() and struct literals.
        assert_event(KeyboardInput::new(
            KeyCode::KeyW,
            ButtonState::Pressed,
            false,
        ));
        assert_event(MouseButtonInput::new(
            MouseButton::Left,
            ButtonState::Pressed,
        ));
        assert_event(CursorMoved { x: 10.0, y: 20.0 });
        assert_event(MouseMotion::new(1.0, -1.0));
        assert_event(MouseWheel::new(MouseScrollUnit::Line, 0.0, 1.0));
        assert_event(WindowResized {
            width: 800,
            height: 600,
        });
        assert_event(WindowCloseRequested);
        assert_event(WindowFocused::new(true));
        assert_event(WindowScaleFactorChanged::new(1.0));
        assert_event(CursorCaptureRequest::new(CursorGrabMode::Locked, false));

        let scroll = ScrollDelta::new((0.0, 0.0), (0.0, 0.0));
        assert!(scroll.is_zero());

        assert_resource(KeyboardState::new());
        assert_resource(MouseState::new());
        assert_resource(CursorCaptureState::new(CursorGrabMode::None, true));

        let mut app = App::init();
        app.with_runner(HeadlessRunner);
        assert_eq!(app.run(), AppExit::Success);
    }
}
