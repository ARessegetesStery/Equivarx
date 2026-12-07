use eqx_core::prelude::{
    App, AppContext, AppExit, Event, EventCursor, FrameClock, Module, Resource, ResourceAccess,
    ResourceAccessError, Runner,
};
use std::num::NonZeroU8;
use std::time::{Duration, Instant};

#[derive(Debug, Default)]
struct Trace(Vec<String>);
impl Resource for Trace {}

#[derive(Debug, PartialEq, Eq)]
struct StartupConfig(u32);
impl Resource for StartupConfig {}

#[derive(Debug, Default)]
struct ReceivedValues(Vec<(u64, u32)>);
impl Resource for ReceivedValues {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TickSignal(u32);
impl Event for TickSignal {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct HostInput(u32);
impl Event for HostInput {}

struct LifecycleModule {
    label: &'static str,
    exit_on_frame: Option<u64>,
    saw_startup_cfg: Option<u32>,
}

impl LifecycleModule {
    fn new(label: &'static str, exit_on_frame: Option<u64>) -> Self {
        Self {
            label,
            exit_on_frame,
            saw_startup_cfg: None,
        }
    }
}

impl Module for LifecycleModule {
    fn setup(&mut self, ctx: &mut AppContext) {
        self.saw_startup_cfg = ctx.resource::<StartupConfig>().map(|cfg| cfg.0);
        ctx.resource_mut::<Trace>()
            .unwrap()
            .unwrap()
            .0
            .push(format!("{}:setup:{:?}", self.label, self.saw_startup_cfg));
    }

    fn init(&mut self, ctx: &mut AppContext) {
        assert_eq!(ctx.time().frame_count(), 0);
        ctx.resource_mut::<Trace>()
            .unwrap()
            .unwrap()
            .0
            .push(format!("{}:init", self.label));
    }

    fn update(&mut self, ctx: &mut AppContext) {
        let frame = ctx.time().frame_count();
        ctx.resource_mut::<Trace>()
            .unwrap()
            .unwrap()
            .0
            .push(format!("{}:update:{frame}", self.label));
        if self.exit_on_frame == Some(frame) {
            ctx.send_event(AppExit::Success);
        }
    }

    fn shutdown(&mut self, ctx: &mut AppContext) {
        ctx.resource_mut::<Trace>()
            .unwrap()
            .unwrap()
            .0
            .push(format!("{}:shutdown", self.label));
    }
}

#[test]
fn lifecycle_order_startup_resource_visibility_and_fixed_clock() {
    let step = Duration::from_millis(16);
    let mut app = App::init();
    // Register modules BEFORE inserting StartupConfig to verify deferred setup sees it.
    app.add_module(LifecycleModule::new("A", None))
        .add_module(LifecycleModule::new("B", Some(5)))
        .insert_resource(Trace::default(), ResourceAccess::ReadWrite)
        .insert_resource(StartupConfig(42), ResourceAccess::ReadOnly)
        .with_clock(FrameClock::FixedStep(step));

    let exit = app.run();
    assert_eq!(exit, AppExit::Success);

    let time = app.context().time();
    assert_eq!(time.frame_count(), 5);
    assert_eq!(time.delta(), step);
    assert_eq!(time.elapsed(), Duration::from_millis(80));

    let trace = &app.context().resource::<Trace>().unwrap().0;
    assert_eq!(
        trace,
        &vec![
            "A:setup:Some(42)",
            "B:setup:Some(42)",
            "A:init",
            "B:init",
            "A:update:1",
            "B:update:1",
            "A:update:2",
            "B:update:2",
            "A:update:3",
            "B:update:3",
            "A:update:4",
            "B:update:4",
            "A:update:5",
            "B:update:5",
            "B:shutdown",
            "A:shutdown",
        ]
    );
}

#[test]
fn default_module_name_returns_concrete_type_through_dyn_module() {
    struct CustomNamedModule;
    impl Module for CustomNamedModule {}

    let boxed: Box<dyn Module> = Box::new(CustomNamedModule);
    assert!(boxed.name().ends_with("CustomNamedModule"));
}

#[test]
fn cross_module_exact_once_delivery_and_two_frame_expiry() {
    struct EarlyReader {
        cursor: EventCursor<TickSignal>,
        idle_after_frame: u64,
    }

    impl Module for EarlyReader {
        fn update(&mut self, ctx: &mut AppContext) {
            let frame = ctx.time().frame_count();
            if frame <= self.idle_after_frame {
                let vals: Vec<u32> = ctx.read_events(&mut self.cursor).map(|e| e.0).collect();
                let out = ctx.resource_mut::<ReceivedValues>().unwrap().unwrap();
                for v in vals {
                    out.0.push((frame, v));
                }
            }
        }
    }

    struct LateSender {
        emit_until_frame: u64,
        exit_on_frame: u64,
    }

    impl Module for LateSender {
        fn update(&mut self, ctx: &mut AppContext) {
            let frame = ctx.time().frame_count();
            if frame <= self.emit_until_frame {
                ctx.send_event(TickSignal(u32::try_from(frame).unwrap()));
            }
            if frame == self.exit_on_frame {
                ctx.send_event(AppExit::Success);
            }
        }
    }

    // Part 1: B emits on frames 1..=3; A (registered earlier) receives 2 events across frames 1..=3.
    let mut app = App::init();
    app.insert_resource(ReceivedValues::default(), ResourceAccess::ReadWrite)
        .add_module(EarlyReader {
            cursor: EventCursor::default(),
            idle_after_frame: 3,
        })
        .add_module(LateSender {
            emit_until_frame: 3,
            exit_on_frame: 3,
        });

    assert_eq!(app.run(), AppExit::Success);
    assert_eq!(
        app.context().resource::<ReceivedValues>().unwrap().0,
        vec![(2, 1), (3, 2)]
    );

    // Part 2: Event sent on frame 1 expires by frame 3 if unread.
    let mut expiry_app = App::init();
    expiry_app.add_module(LateSender {
        emit_until_frame: 1,
        exit_on_frame: 3,
    });
    assert_eq!(expiry_app.run(), AppExit::Success);

    let mut fresh_cursor = EventCursor::<TickSignal>::default();
    assert_eq!(
        expiry_app.context().read_events(&mut fresh_cursor).count(),
        0
    );
}

#[test]
fn exit_precedence_error_beats_success_and_preserves_first_error() {
    struct Emitter {
        exit: AppExit,
    }

    impl Module for Emitter {
        fn update(&mut self, ctx: &mut AppContext) {
            ctx.send_event(self.exit);
        }
    }

    let err_1 = AppExit::Error(NonZeroU8::new(1).unwrap());
    let err_7 = AppExit::Error(NonZeroU8::new(7).unwrap());

    // Success then Error -> Error wins
    let mut app_a = App::init();
    app_a
        .add_module(Emitter {
            exit: AppExit::Success,
        })
        .add_module(Emitter { exit: err_7 });
    assert_eq!(app_a.run(), err_7);

    // Error then Success -> Error wins
    let mut app_b = App::init();
    app_b
        .add_module(Emitter { exit: err_7 })
        .add_module(Emitter {
            exit: AppExit::Success,
        });
    assert_eq!(app_b.run(), err_7);

    // Error(1) then Error(7) -> first Error preserved
    let mut app_c = App::init();
    app_c
        .add_module(Emitter { exit: err_1 })
        .add_module(Emitter { exit: err_7 });
    assert_eq!(app_c.run(), err_1);
}

#[test]
fn exit_in_setup_aborts_immediately_before_remaining_setup_runner_init_and_shutdown() {
    struct SetupAbortModule {
        label: &'static str,
        abort_code: Option<u8>,
    }

    impl Module for SetupAbortModule {
        fn setup(&mut self, ctx: &mut AppContext) {
            ctx.resource_mut::<Trace>()
                .unwrap()
                .unwrap()
                .0
                .push(format!("{}:setup", self.label));
            if let Some(code) = self.abort_code {
                ctx.send_event(AppExit::Error(NonZeroU8::new(code).unwrap()));
            }
        }

        fn init(&mut self, ctx: &mut AppContext) {
            ctx.resource_mut::<Trace>()
                .unwrap()
                .unwrap()
                .0
                .push(format!("{}:init", self.label));
        }

        fn shutdown(&mut self, ctx: &mut AppContext) {
            ctx.resource_mut::<Trace>()
                .unwrap()
                .unwrap()
                .0
                .push(format!("{}:shutdown", self.label));
        }
    }

    struct MustNotRunRunner;
    impl Runner for MustNotRunRunner {
        fn run(self: Box<Self>, _app: &mut App) -> AppExit {
            panic!("runner should not launch when setup emitted AppExit");
        }
    }

    let mut app = App::init();
    app.insert_resource(Trace::default(), ResourceAccess::ReadWrite)
        .with_runner(MustNotRunRunner)
        .add_module(SetupAbortModule {
            label: "First",
            abort_code: Some(3),
        })
        .add_module(SetupAbortModule {
            label: "Second",
            abort_code: None,
        });

    assert_eq!(app.run(), AppExit::Error(NonZeroU8::new(3).unwrap()));
    assert_eq!(
        app.context().resource::<Trace>().unwrap().0,
        vec!["First:setup"]
    );
}

#[test]
fn exit_in_init_skips_updates_and_runs_reverse_shutdown() {
    struct InitExitModule {
        label: &'static str,
        emit_exit: bool,
    }

    impl Module for InitExitModule {
        fn init(&mut self, ctx: &mut AppContext) {
            ctx.resource_mut::<Trace>()
                .unwrap()
                .unwrap()
                .0
                .push(format!("{}:init", self.label));
            if self.emit_exit {
                ctx.send_event(AppExit::Success);
            }
        }

        fn update(&mut self, ctx: &mut AppContext) {
            ctx.resource_mut::<Trace>()
                .unwrap()
                .unwrap()
                .0
                .push(format!("{}:update", self.label));
        }

        fn shutdown(&mut self, ctx: &mut AppContext) {
            ctx.resource_mut::<Trace>()
                .unwrap()
                .unwrap()
                .0
                .push(format!("{}:shutdown", self.label));
        }
    }

    let mut app = App::init();
    app.insert_resource(Trace::default(), ResourceAccess::ReadWrite)
        .add_module(InitExitModule {
            label: "A",
            emit_exit: true,
        })
        .add_module(InitExitModule {
            label: "B",
            emit_exit: false,
        });

    assert_eq!(app.run(), AppExit::Success);
    assert_eq!(app.context().time().frame_count(), 0);
    assert_eq!(
        app.context().resource::<Trace>().unwrap().0,
        vec!["A:init", "B:init", "B:shutdown", "A:shutdown"]
    );
}

#[test]
fn empty_headless_app_exits_immediately_with_zero_ticks() {
    let mut app = App::init();
    let started = Instant::now();
    let exit = app.run();
    let elapsed = started.elapsed();

    assert_eq!(exit, AppExit::Success);
    assert_eq!(app.context().time().frame_count(), 0);
    assert!(
        elapsed < Duration::from_millis(10),
        "empty app.run() took {elapsed:?}, expected < 10 ms"
    );
}

#[test]
fn custom_runner_injects_pre_tick_events_and_gets_automatic_shutdown() {
    struct InputConsumer {
        cursor: EventCursor<HostInput>,
    }

    impl Module for InputConsumer {
        fn update(&mut self, ctx: &mut AppContext) {
            let frame = ctx.time().frame_count();
            let inputs: Vec<u32> = ctx.read_events(&mut self.cursor).map(|e| e.0).collect();
            let out = ctx.resource_mut::<ReceivedValues>().unwrap().unwrap();
            for val in inputs {
                out.0.push((frame, val));
            }
        }

        fn shutdown(&mut self, ctx: &mut AppContext) {
            ctx.resource_mut::<Trace>()
                .unwrap()
                .unwrap()
                .0
                .push("shutdown".to_string());
        }
    }

    struct ScriptedRunner;
    impl Runner for ScriptedRunner {
        fn run(self: Box<Self>, app: &mut App) -> AppExit {
            app.init_modules();
            // Inject before tick 1; should be seen on tick 1 and expired before tick 2.
            app.context_mut().send_event(HostInput(77));
            assert_eq!(app.tick(), None);
            assert_eq!(app.tick(), None);
            // Return without calling any shutdown method; App::run must run shutdown.
            AppExit::Success
        }
    }

    let mut app = App::init();
    app.insert_resource(Trace::default(), ResourceAccess::ReadWrite)
        .insert_resource(ReceivedValues::default(), ResourceAccess::ReadWrite)
        .add_module(InputConsumer {
            cursor: EventCursor::default(),
        })
        .with_runner(ScriptedRunner);

    assert_eq!(app.run(), AppExit::Success);
    assert_eq!(
        app.context().resource::<ReceivedValues>().unwrap().0,
        vec![(1, 77)]
    );
    let mut fresh_input_cursor = EventCursor::<HostInput>::default();
    assert_eq!(
        app.context().read_events(&mut fresh_input_cursor).count(),
        0
    );
    assert_eq!(
        app.context().resource::<Trace>().unwrap().0,
        vec!["shutdown"]
    );
}

#[test]
fn module_ownership_and_resource_access_are_enforced_across_modules_and_host() {
    #[derive(Debug, PartialEq, Eq)]
    struct OwnerReadOnly(u32);
    impl Resource for OwnerReadOnly {}

    #[derive(Debug, PartialEq, Eq)]
    struct OwnerReadWrite(u32);
    impl Resource for OwnerReadWrite {}

    struct OwnerModule;
    impl Module for OwnerModule {
        fn setup(&mut self, ctx: &mut AppContext) {
            ctx.insert_resource(OwnerReadOnly(10), ResourceAccess::ReadOnly)
                .unwrap();
            ctx.insert_resource(OwnerReadWrite(1), ResourceAccess::ReadWrite)
                .unwrap();
        }

        fn update(&mut self, ctx: &mut AppContext) {
            // Owner may mutate its own ReadOnly resource and remove its own ReadWrite resource.
            ctx.resource_mut::<OwnerReadOnly>().unwrap().unwrap().0 += 5;
            assert_eq!(
                ctx.remove_resource::<OwnerReadWrite>(),
                Ok(Some(OwnerReadWrite(2)))
            );
            ctx.send_event(AppExit::Success);
        }
    }

    struct OtherModule;
    impl Module for OtherModule {
        fn init(&mut self, ctx: &mut AppContext) {
            assert_eq!(ctx.resource::<OwnerReadOnly>(), Some(&OwnerReadOnly(10)));
            assert_eq!(
                ctx.resource_mut::<OwnerReadOnly>(),
                Err(ResourceAccessError::ReadOnly)
            );
            assert_eq!(
                ctx.remove_resource::<OwnerReadOnly>(),
                Err(ResourceAccessError::NotPublic)
            );
            assert_eq!(
                ctx.remove_resource::<OwnerReadWrite>(),
                Err(ResourceAccessError::NotPublic)
            );
            // Non-owner may mutate ReadWrite resource.
            ctx.resource_mut::<OwnerReadWrite>().unwrap().unwrap().0 += 1;
        }
    }

    let mut app = App::init();
    app.add_module(OwnerModule).add_module(OtherModule);
    assert_eq!(app.run(), AppExit::Success);

    // Outside module hooks, active_owner must be restored to Host (cannot mutate module's ReadOnly).
    assert_eq!(
        app.context().resource::<OwnerReadOnly>(),
        Some(&OwnerReadOnly(15))
    );
    assert_eq!(
        app.context_mut().resource_mut::<OwnerReadOnly>(),
        Err(ResourceAccessError::ReadOnly)
    );
    assert_eq!(
        app.context_mut().remove_resource::<OwnerReadOnly>(),
        Err(ResourceAccessError::NotPublic)
    );
}

#[test]
fn custom_runner_returning_before_init_skips_shutdown_and_finishes_app() {
    struct EarlyReturnRunner;
    impl Runner for EarlyReturnRunner {
        fn run(self: Box<Self>, _app: &mut App) -> AppExit {
            AppExit::Success
        }
    }

    let mut app = App::init();
    app.insert_resource(Trace::default(), ResourceAccess::ReadWrite)
        .add_module(LifecycleModule::new("A", None))
        .with_runner(EarlyReturnRunner);

    assert_eq!(app.run(), AppExit::Success);
    assert_eq!(
        app.context().resource::<Trace>().unwrap().0,
        vec!["A:setup:None"]
    );

    // App must be in ShutDown phase, so init_modules() is a no-op.
    app.init_modules();
    assert_eq!(
        app.context().resource::<Trace>().unwrap().0,
        vec!["A:setup:None"]
    );
}

#[test]
fn init_modules_on_finished_app_is_noop_and_does_not_rerun_init() {
    let mut app = App::init();
    app.insert_resource(Trace::default(), ResourceAccess::ReadWrite)
        .add_module(LifecycleModule::new("A", Some(1)));

    assert_eq!(app.run(), AppExit::Success);
    let before = app.context().resource::<Trace>().unwrap().0.clone();

    app.init_modules();
    assert_eq!(app.context().resource::<Trace>().unwrap().0, before);
}

#[test]
fn multiple_app_inits_in_one_process_do_not_panic() {
    let mut first = App::init();
    let mut second = App::init();
    assert_eq!(first.run(), AppExit::Success);
    assert_eq!(second.run(), AppExit::Success);
}

#[test]
#[should_panic(expected = "App::run called in invalid phase")]
fn running_app_twice_panics() {
    let mut app = App::init();
    assert_eq!(app.run(), AppExit::Success);
    let _ = app.run();
}

#[test]
#[should_panic(expected = "App::tick called in invalid phase")]
fn ticking_before_init_panics() {
    let mut app = App::init();
    let _ = app.tick();
}

#[test]
#[should_panic(expected = "App::insert_resource failed")]
fn duplicate_builder_insert_resource_panics() {
    let mut app = App::init();
    app.insert_resource(StartupConfig(1), ResourceAccess::ReadOnly)
        .insert_resource(StartupConfig(2), ResourceAccess::ReadOnly);
}
