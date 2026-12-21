use eqx_core::prelude::{
    App, AppContext, AppExit, Event, EventTracker, FrameClock, Module, Resource,
    ResourcePermission, Runner,
};
use eqx_core::resources;
use eqx_core::runner::AppSession;
use std::num::NonZeroU8;
use std::panic::{self, AssertUnwindSafe};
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
        .insert_resource(Trace::default(), ResourcePermission::ReadWrite)
        .insert_resource(StartupConfig(42), ResourcePermission::ReadOnly)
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
        tracker: EventTracker<TickSignal>,
        idle_after_frame: u64,
    }

    impl Module for EarlyReader {
        fn update(&mut self, ctx: &mut AppContext) {
            let frame = ctx.time().frame_count();
            if frame <= self.idle_after_frame {
                for ev in ctx.collect_events(&mut self.tracker) {
                    ctx.resource_mut::<ReceivedValues>()
                        .unwrap()
                        .unwrap()
                        .0
                        .push((frame, ev.0));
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
    app.insert_resource(ReceivedValues::default(), ResourcePermission::ReadWrite)
        .add_module(EarlyReader {
            tracker: EventTracker::default(),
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

    let mut fresh_tracker = EventTracker::<TickSignal>::default();
    assert!(expiry_app
        .context()
        .collect_events(&mut fresh_tracker)
        .is_empty());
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
        fn run(self: Box<Self>, _app: AppSession<'_>) -> AppExit {
            panic!("runner should not launch when setup emitted AppExit");
        }
    }

    let mut app = App::init();
    app.insert_resource(Trace::default(), ResourcePermission::ReadWrite)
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
    assert!(panic::catch_unwind(AssertUnwindSafe(|| {
        let _ = app.context_mut();
    }))
    .is_err());

    // Pre-run AppExit emitted before App::run skips all setup hooks and the runner.
    let mut pre_exit_app = App::init();
    pre_exit_app
        .insert_resource(Trace::default(), ResourcePermission::ReadWrite)
        .with_runner(MustNotRunRunner)
        .add_module(SetupAbortModule {
            label: "First",
            abort_code: None,
        });
    pre_exit_app
        .context_mut()
        .send_event(AppExit::Error(NonZeroU8::new(5).unwrap()));
    assert_eq!(
        pre_exit_app.run(),
        AppExit::Error(NonZeroU8::new(5).unwrap())
    );
    assert!(pre_exit_app
        .context()
        .resource::<Trace>()
        .unwrap()
        .0
        .is_empty());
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
    app.insert_resource(Trace::default(), ResourcePermission::ReadWrite)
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
        tracker: EventTracker<HostInput>,
    }

    impl Module for InputConsumer {
        fn update(&mut self, ctx: &mut AppContext) {
            let frame = ctx.time().frame_count();
            for ev in ctx.collect_events(&mut self.tracker) {
                ctx.resource_mut::<ReceivedValues>()
                    .unwrap()
                    .unwrap()
                    .0
                    .push((frame, ev.0));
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
        fn run(self: Box<Self>, mut app: AppSession<'_>) -> AppExit {
            app.init_modules();
            // Inject before tick 1; should be seen on tick 1 and expired before tick 2.
            app.context_mut().send_event(HostInput(77));
            assert_eq!(app.tick(), None);
            assert_eq!(app.tick(), None);
            // Return without explicit teardown; dropping AppSession runs shutdown.
            AppExit::Success
        }
    }

    let mut app = App::init();
    app.insert_resource(Trace::default(), ResourcePermission::ReadWrite)
        .insert_resource(ReceivedValues::default(), ResourcePermission::ReadWrite)
        .add_module(InputConsumer {
            tracker: EventTracker::default(),
        })
        .with_runner(ScriptedRunner);

    assert_eq!(app.run(), AppExit::Success);
    assert_eq!(
        app.context().resource::<ReceivedValues>().unwrap().0,
        vec![(1, 77)]
    );
    let mut fresh_input_tracker = EventTracker::<HostInput>::default();
    assert!(app
        .context()
        .collect_events(&mut fresh_input_tracker)
        .is_empty());
    assert_eq!(
        app.context().resource::<Trace>().unwrap().0,
        vec!["shutdown"]
    );
}

#[test]
fn module_ownership_and_resource_permission_are_enforced_across_host_runner_and_modules() {
    #[derive(Debug, PartialEq, Eq)]
    struct RunnerState(u32);
    impl Resource for RunnerState {}

    #[derive(Debug, PartialEq, Eq)]
    struct OwnerReadOnly(u32);
    impl Resource for OwnerReadOnly {}

    #[derive(Debug, PartialEq, Eq)]
    struct OwnerReadWrite(u32);
    impl Resource for OwnerReadWrite {}

    struct OwnerModule;
    impl Module for OwnerModule {
        fn setup(&mut self, ctx: &mut AppContext) {
            ctx.insert_resource(OwnerReadOnly(10), ResourcePermission::ReadOnly)
                .unwrap();
            ctx.insert_resource(OwnerReadWrite(1), ResourcePermission::ReadWrite)
                .unwrap();
        }

        fn update(&mut self, ctx: &mut AppContext) {
            // Owner may mutate its own ReadOnly resource and remove its own ReadWrite resource.
            ctx.resource_mut::<OwnerReadOnly>().unwrap().unwrap().0 += 5;
            assert_eq!(
                ctx.remove_resource::<OwnerReadWrite>(),
                Ok(Some(OwnerReadWrite(2)))
            );
            // Module cannot mutate or remove Runner-owned ReadOnly resource.
            assert_eq!(
                ctx.resource_mut::<RunnerState>(),
                Err(resources::Error::ReadOnly)
            );
            assert_eq!(
                ctx.remove_resource::<RunnerState>(),
                Err(resources::Error::OwnerOnlyRemoval)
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
                Err(resources::Error::ReadOnly)
            );
            assert_eq!(
                ctx.remove_resource::<OwnerReadOnly>(),
                Err(resources::Error::OwnerOnlyRemoval)
            );
            assert_eq!(
                ctx.remove_resource::<OwnerReadWrite>(),
                Err(resources::Error::OwnerOnlyRemoval)
            );
            // Non-owner may mutate ReadWrite resource.
            ctx.resource_mut::<OwnerReadWrite>().unwrap().unwrap().0 += 1;
        }
    }

    struct OwnershipCheckingRunner;
    impl Runner for OwnershipCheckingRunner {
        fn run(self: Box<Self>, mut app: AppSession<'_>) -> AppExit {
            // Runner cannot mutate or remove Host-owned ReadOnly startup config.
            assert_eq!(
                app.context_mut().resource_mut::<StartupConfig>(),
                Err(resources::Error::ReadOnly)
            );
            assert_eq!(
                app.context_mut().remove_resource::<StartupConfig>(),
                Err(resources::Error::OwnerOnlyRemoval)
            );
            // Runner owns resources it inserts.
            app.context_mut()
                .insert_resource(RunnerState(100), ResourcePermission::ReadOnly)
                .unwrap();

            app.init_modules();
            let exit = app.tick().expect("OwnerModule emitted AppExit");

            // Active owner must restore to Runner after module hooks: Runner can mutate
            // its own ReadOnly resource, and cannot mutate/remove a module's ReadOnly resource.
            app.context_mut()
                .resource_mut::<RunnerState>()
                .unwrap()
                .unwrap()
                .0 += 1;
            assert_eq!(
                app.context_mut().resource_mut::<OwnerReadOnly>(),
                Err(resources::Error::ReadOnly)
            );
            assert_eq!(
                app.context_mut().remove_resource::<OwnerReadOnly>(),
                Err(resources::Error::OwnerOnlyRemoval)
            );
            exit
        }
    }

    let mut app = App::init();
    app.insert_resource(StartupConfig(42), ResourcePermission::ReadOnly)
        .add_module(OwnerModule)
        .add_module(OtherModule)
        .with_runner(OwnershipCheckingRunner);
    assert_eq!(app.run(), AppExit::Success);

    assert_eq!(
        app.context().resource::<OwnerReadOnly>(),
        Some(&OwnerReadOnly(15))
    );
    assert_eq!(
        app.context().resource::<RunnerState>(),
        Some(&RunnerState(101))
    );
}

#[test]
fn custom_runner_returning_before_init_skips_shutdown_and_finishes_app() {
    struct EarlyReturnRunner;
    impl Runner for EarlyReturnRunner {
        fn run(self: Box<Self>, _app: AppSession<'_>) -> AppExit {
            AppExit::Success
        }
    }

    let mut app = App::init();
    app.insert_resource(Trace::default(), ResourcePermission::ReadWrite)
        .add_module(LifecycleModule::new("A", None))
        .with_runner(EarlyReturnRunner);

    assert_eq!(app.run(), AppExit::Success);
    assert_eq!(
        app.context().resource::<Trace>().unwrap().0,
        vec!["A:setup:None"]
    );
    assert!(panic::catch_unwind(AssertUnwindSafe(|| {
        let _ = app.context_mut();
    }))
    .is_err());
}

#[test]
fn dropping_app_session_early_runs_reverse_shutdown_before_runner_returns() {
    use std::sync::{Arc, Mutex};

    struct DropOrderModule {
        label: &'static str,
        events: Arc<Mutex<Vec<String>>>,
    }

    impl Module for DropOrderModule {
        fn shutdown(&mut self, _ctx: &mut AppContext) {
            self.events
                .lock()
                .unwrap()
                .push(format!("{}:shutdown", self.label));
        }
    }

    struct EarlyDropRunner {
        events: Arc<Mutex<Vec<String>>>,
    }

    impl Runner for EarlyDropRunner {
        fn run(self: Box<Self>, mut app: AppSession<'_>) -> AppExit {
            app.init_modules();
            drop(app);
            self.events
                .lock()
                .unwrap()
                .push("runner:after-session-drop".to_string());
            AppExit::Success
        }
    }

    let events = Arc::new(Mutex::new(Vec::new()));
    let mut app = App::init();
    app.add_module(DropOrderModule {
        label: "A",
        events: Arc::clone(&events),
    })
    .add_module(DropOrderModule {
        label: "B",
        events: Arc::clone(&events),
    })
    .with_runner(EarlyDropRunner {
        events: Arc::clone(&events),
    });

    assert_eq!(app.run(), AppExit::Success);
    assert_eq!(
        *events.lock().unwrap(),
        vec!["B:shutdown", "A:shutdown", "runner:after-session-drop"]
    );
}

#[test]
fn repeated_init_modules_while_running_is_noop() {
    struct DoubleResumeRunner;
    impl Runner for DoubleResumeRunner {
        fn run(self: Box<Self>, mut app: AppSession<'_>) -> AppExit {
            app.init_modules();
            app.init_modules();
            AppExit::Success
        }
    }

    let mut app = App::init();
    app.insert_resource(Trace::default(), ResourcePermission::ReadWrite)
        .add_module(LifecycleModule::new("A", None))
        .with_runner(DoubleResumeRunner);

    assert_eq!(app.run(), AppExit::Success);
    assert_eq!(
        app.context().resource::<Trace>().unwrap().0,
        vec!["A:setup:None", "A:init", "A:shutdown"]
    );
}

#[test]
#[should_panic(expected = "App::context_mut called on a finished App")]
fn context_mut_on_finished_app_panics() {
    let mut app = App::init();
    assert_eq!(app.run(), AppExit::Success);
    let _ = app.context_mut();
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(msg) = payload.downcast_ref::<&str>() {
        (*msg).to_string()
    } else if let Some(msg) = payload.downcast_ref::<String>() {
        msg.clone()
    } else {
        String::new()
    }
}

#[test]
fn caught_panic_during_run_marks_app_finished() {
    struct PanickingOnceModule {
        panicked: bool,
    }
    impl Module for PanickingOnceModule {
        fn update(&mut self, _ctx: &mut AppContext) {
            if !self.panicked {
                self.panicked = true;
                panic!("simulated module failure");
            }
        }
    }

    let mut app = App::init();
    app.add_module(PanickingOnceModule { panicked: false });

    let run_err = panic::catch_unwind(AssertUnwindSafe(|| app.run())).unwrap_err();
    assert!(panic_message(run_err).contains("simulated module failure"));

    let ctx_mut_err = panic::catch_unwind(AssertUnwindSafe(|| {
        let _ = app.context_mut();
    }))
    .unwrap_err();
    assert!(panic_message(ctx_mut_err).contains("App::context_mut called on a finished App"));

    let rerun_err = panic::catch_unwind(AssertUnwindSafe(|| app.run())).unwrap_err();
    assert!(panic_message(rerun_err).contains("App::run called in invalid phase ShutDown"));

    // Post-run inspection remains usable.
    assert_eq!(app.module_count(), 1);
    assert_eq!(app.context().time().frame_count(), 1);
    assert_eq!(app.exit_status(), None);
    let _ = app.runtime();
}

#[test]
fn exit_reconciliation_merges_runner_and_shutdown_errors() {
    let err_2 = AppExit::Error(NonZeroU8::new(2).unwrap());
    let err_4 = AppExit::Error(NonZeroU8::new(4).unwrap());
    let err_5 = AppExit::Error(NonZeroU8::new(5).unwrap());
    let err_7 = AppExit::Error(NonZeroU8::new(7).unwrap());
    let err_9 = AppExit::Error(NonZeroU8::new(9).unwrap());

    struct UpdateErrorModule(AppExit);
    impl Module for UpdateErrorModule {
        fn update(&mut self, ctx: &mut AppContext) {
            ctx.send_event(self.0);
        }
    }

    struct ShutdownErrorModule(AppExit);
    impl Module for ShutdownErrorModule {
        fn shutdown(&mut self, ctx: &mut AppContext) {
            ctx.send_event(self.0);
        }
    }

    struct FixedReturnRunner {
        run_one_tick: bool,
        unpolled_bus_exit: Option<AppExit>,
        returned_exit: AppExit,
    }
    impl Runner for FixedReturnRunner {
        fn run(self: Box<Self>, mut app: AppSession<'_>) -> AppExit {
            app.init_modules();
            if self.run_one_tick {
                let _ = app.tick();
            }
            if let Some(ev) = self.unpolled_bus_exit {
                app.context_mut().send_event(ev);
            }
            self.returned_exit
        }
    }

    // Runner returning Success must not mask a module's AppExit::Error.
    let mut app_a = App::init();
    app_a
        .add_module(UpdateErrorModule(err_7))
        .with_runner(FixedReturnRunner {
            run_one_tick: true,
            unpolled_bus_exit: None,
            returned_exit: AppExit::Success,
        });
    assert_eq!(app_a.run(), err_7);

    // Error emitted during shutdown overrides Runner's Success.
    let mut app_b = App::init();
    app_b
        .add_module(ShutdownErrorModule(err_9))
        .with_runner(FixedReturnRunner {
            run_one_tick: false,
            unpolled_bus_exit: None,
            returned_exit: AppExit::Success,
        });
    assert_eq!(app_b.run(), err_9);

    // Runner's Error is preserved over a later shutdown Error (first error wins).
    let mut app_c = App::init();
    app_c
        .add_module(ShutdownErrorModule(err_9))
        .with_runner(FixedReturnRunner {
            run_one_tick: false,
            unpolled_bus_exit: None,
            returned_exit: err_4,
        });
    assert_eq!(app_c.run(), err_4);

    // Unpolled AppExit::Error sent on the bus before runner returns beats a later runner Error.
    let mut app_d = App::init();
    app_d.with_runner(FixedReturnRunner {
        run_one_tick: false,
        unpolled_bus_exit: Some(err_2),
        returned_exit: err_4,
    });
    assert_eq!(app_d.run(), err_2);

    // Runner's Error upgrades an earlier module AppExit::Success.
    let mut app_e = App::init();
    app_e
        .add_module(UpdateErrorModule(AppExit::Success))
        .with_runner(FixedReturnRunner {
            run_one_tick: true,
            unpolled_bus_exit: None,
            returned_exit: err_5,
        });
    assert_eq!(app_e.run(), err_5);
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
#[should_panic(expected = "AppSession::tick called in invalid phase")]
fn ticking_before_init_panics() {
    struct TickBeforeInitRunner;
    impl Runner for TickBeforeInitRunner {
        fn run(self: Box<Self>, mut app: AppSession<'_>) -> AppExit {
            let _ = app.tick();
            AppExit::Success
        }
    }

    let mut app = App::init();
    app.with_runner(TickBeforeInitRunner);
    let _ = app.run();
}

#[test]
#[should_panic(expected = "App::insert_resource failed")]
fn duplicate_builder_insert_resource_panics() {
    let mut app = App::init();
    app.insert_resource(StartupConfig(1), ResourcePermission::ReadOnly)
        .insert_resource(StartupConfig(2), ResourcePermission::ReadOnly);
}
