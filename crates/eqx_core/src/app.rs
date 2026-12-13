use crate::context::AppContext;
use crate::events::EventCursor;
use crate::exit::AppExit;
use crate::module::{Module, ModuleId};
use crate::resources::{Resource, ResourceOwner, ResourcePermission};
use crate::runner::{HeadlessRunner, Runner};
use crate::runtime::IoRuntime;
use crate::time::{ClockDriver, FrameClock};
use log::{info, warn};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LifecyclePhase {
    Unstarted,
    SetUp,
    Running,
    ShutDown,
}

struct RegisteredModule {
    id: ModuleId,
    module: Box<dyn Module>,
}

/// Top-level application builder and lifecycle orchestrator.
///
/// Owns registered [`Module`]s, [`AppContext`], the frame clock, and an
/// optional pluggable [`Runner`] (defaulting to [`HeadlessRunner`]).
pub struct App {
    modules: Vec<RegisteredModule>,
    next_module_id: u64,
    context: AppContext,
    clock: ClockDriver,
    runner: Option<Box<dyn Runner>>,
    exit_cursor: EventCursor<AppExit>,
    exit: Option<AppExit>,
    phase: LifecyclePhase,
}

impl App {
    /// Initializes logging from `RUST_LOG` (defaulting to `info`, and ignoring
    /// already-initialized errors in multi-test processes) and creates a new
    /// unstarted `App` with [`IoRuntime`], [`FrameClock::WallClock`], and
    /// [`HeadlessRunner`].
    pub fn init() -> Self {
        let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
            .try_init();
        let runtime = IoRuntime::init();
        info!("App initialized");
        Self {
            modules: Vec::new(),
            next_module_id: 0,
            context: AppContext::new(runtime),
            clock: ClockDriver::new(FrameClock::WallClock),
            runner: None,
            exit_cursor: EventCursor::new(),
            exit: None,
            phase: LifecyclePhase::Unstarted,
        }
    }

    /// Registers a single module in execution order.
    ///
    /// # Panics
    ///
    /// Panics if called after [`App::run`] has started.
    pub fn add_module(&mut self, module: impl Module + 'static) -> &mut Self {
        self.assert_unstarted("App::add_module");
        let id = ModuleId::new(self.next_module_id);
        self.next_module_id += 1;
        self.modules.push(RegisteredModule {
            id,
            module: Box::new(module),
        });
        self
    }

    /// Inserts a host-owned startup resource before [`App::run`].
    ///
    /// # Panics
    ///
    /// Panics if called after [`App::run`] has started or if a resource of
    /// type `R` has already been inserted.
    pub fn insert_resource<R: Resource>(
        &mut self,
        resource: R,
        permission: ResourcePermission,
    ) -> &mut Self {
        self.assert_unstarted("App::insert_resource");
        self.context
            .insert_resource(resource, permission)
            .unwrap_or_else(|err| {
                panic!(
                    "App::insert_resource failed for {}: {err}",
                    std::any::type_name::<R>()
                )
            });
        self
    }

    /// Configures the frame clock used by [`App::tick`].
    ///
    /// # Panics
    ///
    /// Panics if called after [`App::run`] has started.
    pub fn with_clock(&mut self, clock: FrameClock) -> &mut Self {
        self.assert_unstarted("App::with_clock");
        self.clock.set_clock(clock);
        self
    }

    /// Configures a custom [`Runner`] to host the main loop.
    ///
    /// # Panics
    ///
    /// Panics if called after [`App::run`] has started.
    pub fn with_runner(&mut self, runner: impl Runner + 'static) -> &mut Self {
        self.assert_unstarted("App::with_runner");
        self.runner = Some(Box::new(runner));
        self
    }

    /// Returns the core async I/O runtime. Valid in every lifecycle phase.
    pub fn runtime(&self) -> &IoRuntime {
        self.context.io()
    }

    /// Returns the number of registered modules.
    pub fn module_count(&self) -> usize {
        self.modules.len()
    }

    /// Returns an immutable reference to [`AppContext`].
    pub fn context(&self) -> &AppContext {
        &self.context
    }

    /// Returns a mutable reference to [`AppContext`] with the current active
    /// ownership (host before [`App::run`], or runner inside [`Runner::run`]).
    ///
    /// # Panics
    ///
    /// Panics if called after [`App::run`] has finished (including after a
    /// caught panic during [`App::run`]).
    pub fn context_mut(&mut self) -> &mut AppContext {
        assert_ne!(
            self.phase,
            LifecyclePhase::ShutDown,
            "App::context_mut called on a finished App"
        );
        &mut self.context
    }

    /// Runs [`Module::init`] on every registered module in registration order,
    /// anchors the frame clock, and polls [`AppExit`].
    ///
    /// Intended for [`Runner`] implementations once their host environment is
    /// ready. Calling on an already-initialized `App` logs a warning and
    /// no-ops (to tolerate repeated platform resume callbacks).
    ///
    /// # Panics
    ///
    /// Panics if called before [`App::run`] starts or after [`App::run`] has
    /// finished.
    pub fn init_modules(&mut self) {
        match self.phase {
            LifecyclePhase::SetUp => {
                for entry in &mut self.modules {
                    self.context
                        .with_owner(ResourceOwner::Module(entry.id), |ctx| {
                            entry.module.init(ctx);
                        });
                }
                self.clock.anchor();
                self.poll_exit();
                self.phase = LifecyclePhase::Running;
            }
            LifecyclePhase::Running => {
                warn!("App::init_modules called when modules are already initialized; ignoring");
            }
            LifecyclePhase::ShutDown | LifecyclePhase::Unstarted => {
                panic!("App::init_modules called in invalid phase {:?}", self.phase);
            }
        }
    }

    /// Executes one frame tick: polls pending exit, rotates event buffers,
    /// advances the frame clock, runs [`Module::update`] in registration
    /// order, and returns any observed [`AppExit`].
    ///
    /// Rotating event buffers at the start of `tick` gives events emitted
    /// between ticks (by a [`Runner`], or during `setup`/`init`) a one-tick
    /// lifetime, while events emitted during [`Module::update`] remain
    /// readable for the rest of the current tick and all of the next tick.
    ///
    /// # Panics
    ///
    /// Panics if called outside the running phase (before [`App::init_modules`]
    /// or after [`App::run`] finishes).
    pub fn tick(&mut self) -> Option<AppExit> {
        assert_eq!(
            self.phase,
            LifecyclePhase::Running,
            "App::tick called in invalid phase {:?}",
            self.phase
        );
        self.poll_exit();
        if let Some(exit) = self.exit {
            return Some(exit);
        }

        self.context.advance_events();
        self.clock.advance(self.context.time_mut());

        for entry in &mut self.modules {
            self.context
                .with_owner(ResourceOwner::Module(entry.id), |ctx| {
                    entry.module.update(ctx);
                });
        }

        self.poll_exit();
        self.exit
    }

    /// Polls the event bus for [`AppExit`] and returns the current exit status,
    /// if any.
    pub fn exit_status(&mut self) -> Option<AppExit> {
        self.poll_exit();
        self.exit
    }

    /// Runs module setup, hands control to the configured [`Runner`] (default
    /// [`HeadlessRunner`]), runs reverse-order module shutdown, and returns
    /// the reconciled [`AppExit`].
    ///
    /// If any module emits [`AppExit`] during [`Module::setup`], remaining
    /// setup hooks, the runner, [`Module::init`], and [`Module::shutdown`] are
    /// skipped and that exit status is returned immediately. Otherwise, the
    /// runner's return value is reconciled with any [`AppExit`] emitted before
    /// or during shutdown (`AppExit::Error` overrides `AppExit::Success`,
    /// preserving the first error code). Once `run` returns (or unwinds from a
    /// panic), the `App` transitions permanently to the finished phase so
    /// further lifecycle or mutating calls panic.
    ///
    /// # Panics
    ///
    /// Panics if called more than once on the same `App`.
    pub fn run(&mut self) -> AppExit {
        self.assert_unstarted("App::run");
        let run_guard = RunPhaseGuard { app: self };
        let app = &mut *run_guard.app;

        app.poll_exit();
        if let Some(exit) = app.exit {
            return exit;
        }

        app.setup_modules();
        if let Some(exit) = app.exit {
            return exit;
        }

        let runner = app
            .runner
            .take()
            .unwrap_or_else(|| Box::new(HeadlessRunner));

        app.context.set_owner(ResourceOwner::Runner);
        let runner_exit = runner.run(app);
        app.context.set_owner(ResourceOwner::Host);

        app.poll_exit();
        merge_exit(&mut app.exit, runner_exit);
        app.shutdown_modules();
        app.poll_exit();
        app.exit.unwrap_or(runner_exit)
    }

    fn assert_unstarted(&self, caller: &str) {
        assert_eq!(
            self.phase,
            LifecyclePhase::Unstarted,
            "{caller} called in invalid phase {:?}",
            self.phase
        );
    }

    fn setup_modules(&mut self) {
        self.phase = LifecyclePhase::SetUp;
        for entry in &mut self.modules {
            self.context
                .with_owner(ResourceOwner::Module(entry.id), |ctx| {
                    entry.module.setup(ctx);
                });
            poll_exit_into(&self.context, &mut self.exit_cursor, &mut self.exit);
            if self.exit.is_some() {
                break;
            }
        }
    }

    fn shutdown_modules(&mut self) {
        if self.phase == LifecyclePhase::Running {
            for entry in self.modules.iter_mut().rev() {
                self.context
                    .with_owner(ResourceOwner::Module(entry.id), |ctx| {
                        entry.module.shutdown(ctx);
                    });
            }
        }
        self.phase = LifecyclePhase::ShutDown;
    }

    fn poll_exit(&mut self) {
        poll_exit_into(&self.context, &mut self.exit_cursor, &mut self.exit);
    }
}

fn merge_exit(slot: &mut Option<AppExit>, incoming: AppExit) {
    match (*slot, incoming) {
        (None, ev) => *slot = Some(ev),
        (Some(AppExit::Success), ev @ AppExit::Error(_)) => *slot = Some(ev),
        (Some(AppExit::Success), AppExit::Success) | (Some(AppExit::Error(_)), _) => {}
    }
}

fn poll_exit_into(
    context: &AppContext,
    exit_cursor: &mut EventCursor<AppExit>,
    exit: &mut Option<AppExit>,
) {
    for &event in context.read_events(exit_cursor) {
        merge_exit(exit, event);
    }
}

struct RunPhaseGuard<'a> {
    app: &'a mut App,
}

impl Drop for RunPhaseGuard<'_> {
    fn drop(&mut self) {
        self.app.phase = LifecyclePhase::ShutDown;
        self.app.context.set_owner(ResourceOwner::Host);
    }
}
