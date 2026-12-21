//! Equivarx game engine public facade.
//!
//! Re-exports the curated `wgpu`- and `winit`-free API from `eqx_prelude`.
//! Built-in runners and legacy workspace macros stay hidden from external callers:
//!
//! ```compile_fail,E0432
//! use equivarx::window::WindowRunner;
//! ```
//!
//! ```compile_fail,E0432
//! use equivarx::core::runner::HeadlessRunner;
//! ```
//!
//! ```compile_fail,E0432
//! use equivarx::utils::shader_src_from;
//! ```

pub use eqx_prelude::prelude::*;
pub use eqx_prelude::{core, prelude, utils, window};

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use crate::core::resources::Error as ResourceError;
    use crate::core::runner::AppSession;
    use crate::core::runtime::{JoinError, TaskHandle};
    use crate::prelude::{
        App, AppContext, AppExit, AppInitConfig, AppMode, ButtonState, Event, EventTracker,
        FrameClock, FrameTime, IoRuntime, KeyCode, KeyboardState, Module, MouseButton, MouseState,
        PrimaryWindow, Resource, ResourcePermission, Runner, ScrollDelta, WindowConfig,
        WindowDisplay,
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
    use crate::window::{
        PrimaryWindow as QualifiedPrimaryWindow, WindowConfig as QualifiedWindowConfig,
        WindowDisplay as QualifiedWindowDisplay,
    };

    #[test]
    fn facade_exports_prelude_and_curated_modules() {
        let _ = std::any::type_name::<(App, AppContext, FrameTime, IoRuntime)>();
        let _ = std::any::type_name::<(
            AppInitConfig,
            AppMode,
            PrimaryWindow,
            QualifiedPrimaryWindow,
            WindowConfig,
            QualifiedWindowConfig,
            WindowDisplay,
            QualifiedWindowDisplay,
        )>();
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
            _tracker: EventTracker<E>,
        ) {
            let _ = std::any::type_name::<(M, R, N)>();
        }

        fn assert_event<E: Event>(_: E) {}
        fn assert_resource<R: Resource>(_: R) {}

        struct SmokeRes;
        impl Resource for SmokeRes {}

        struct CustomRunner;
        impl Runner for CustomRunner {
            fn run(self: Box<Self>, _app: AppSession<'_>) -> AppExit {
                AppExit::Success
            }
        }

        assert_traits::<WindowDisplay, SmokeRes, AppExit, CustomRunner>(
            ResourcePermission::ReadOnly,
            FrameClock::WallClock,
            EventTracker::<AppExit>::new(),
        );
        assert_resource(KeyboardState::new());
        assert_resource(MouseState::new());
        assert_resource(CursorCaptureState::new(CursorGrabMode::None, true));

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
    }

    #[test]
    fn app_init_config_drives_headless_fixed_step_and_windowed_zero_module_exit() {
        struct TwoTickModule {
            observed: Arc<Mutex<Vec<(u64, Duration)>>>,
        }

        impl Module for TwoTickModule {
            fn update(&mut self, ctx: &mut AppContext) {
                let time = ctx.time();
                self.observed
                    .lock()
                    .unwrap()
                    .push((time.frame_count(), time.elapsed()));
                if time.frame_count() >= 2 {
                    ctx.send_event(AppExit::Success);
                }
            }
        }

        let observed = Arc::new(Mutex::new(Vec::new()));
        let mut headless_app = AppInitConfig::headless()
            .with_clock(FrameClock::FixedStep(Duration::from_millis(16)))
            .build();
        headless_app.add_module(TwoTickModule {
            observed: Arc::clone(&observed),
        });
        assert_eq!(headless_app.run(), AppExit::Success);
        assert_eq!(
            *observed.lock().unwrap(),
            vec![
                (1, Duration::from_millis(16)),
                (2, Duration::from_millis(32)),
            ]
        );

        let config = WindowConfig {
            title: "Smoke".to_owned(),
            ..WindowConfig::default()
        };
        let mut windowed_app = AppInitConfig::windowed(config).build();
        assert_eq!(windowed_app.run(), AppExit::Success);
    }
}
