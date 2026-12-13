pub use eqx_prelude::prelude::*;
pub use eqx_prelude::{core, prelude, window};

#[cfg(test)]
mod tests {
    use crate::core::resources::Error as ResourceError;
    use crate::core::runner::HeadlessRunner;
    use crate::core::runtime::{JoinError, TaskHandle};
    use crate::prelude::{
        App, AppContext, AppExit, Event, EventCursor, FrameClock, FrameTime, IoRuntime, Module,
        Resource, ResourcePermission, Runner, WindowDisplay,
    };
    use crate::window::prelude::WindowDisplay as QualifiedWindowDisplay;

    #[test]
    fn facade_exports_prelude_and_qualified_modules() {
        let _ = std::any::type_name::<(App, AppContext, FrameTime, IoRuntime)>();
        let _ = std::any::type_name::<(HeadlessRunner, WindowDisplay, QualifiedWindowDisplay)>();
        let _ = std::any::type_name::<(ResourceError, TaskHandle<()>, JoinError)>();

        fn assert_traits<M: Module, R: Resource, E: Event, N: Runner>(
            _perm: ResourcePermission,
            _clock: FrameClock,
            _cursor: EventCursor<E>,
        ) {
            let _ = std::any::type_name::<(M, R, N)>();
        }

        struct SmokeRes;
        impl Resource for SmokeRes {}

        assert_traits::<WindowDisplay, SmokeRes, AppExit, HeadlessRunner>(
            ResourcePermission::ReadOnly,
            FrameClock::WallClock,
            EventCursor::<AppExit>::new(),
        );

        let mut app = App::init();
        app.with_runner(HeadlessRunner);
        assert_eq!(app.run(), AppExit::Success);
    }
}
