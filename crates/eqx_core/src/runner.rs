use crate::app::App;
use crate::context::AppContext;
use crate::exit::AppExit;

/// Scoped RAII handle passed to [`Runner::run`] for driving [`App`] between
/// setup and shutdown.
///
/// Dropping `AppSession` automatically polls any pre-shutdown [`AppExit`]
/// events and runs reverse-order
/// [`Module::shutdown`](crate::module::Module::shutdown) (unless the current
/// thread is already unwinding from a panic). Runners whose platform event loop
/// needs modules to release handles while the loop is still active can drop
/// `AppSession` early; runners that simply return from [`Runner::run`] get
/// automatic shutdown when `AppSession` goes out of scope.
pub struct AppSession<'a> {
    app: &'a mut App,
}

impl<'a> AppSession<'a> {
    pub(crate) fn new(app: &'a mut App) -> Self {
        Self { app }
    }

    /// Returns the number of registered modules.
    pub fn module_count(&self) -> usize {
        self.app.module_count()
    }

    /// Returns an immutable reference to [`AppContext`].
    pub fn context(&self) -> &AppContext {
        self.app.context()
    }

    /// Returns a mutable reference to [`AppContext`] with runner ownership.
    pub fn context_mut(&mut self) -> &mut AppContext {
        self.app.context_mut()
    }

    /// Runs [`Module::init`](crate::module::Module::init) on every registered
    /// module in registration order, anchors the frame clock, and polls
    /// [`AppExit`].
    ///
    /// Calling on an already-initialized session logs a warning and no-ops (to
    /// tolerate repeated platform resume callbacks).
    pub fn init_modules(&mut self) {
        self.app.init_modules();
    }

    /// Executes one frame tick: polls pending exit, rotates event buffers,
    /// advances the frame clock, runs
    /// [`Module::update`](crate::module::Module::update) in registration order,
    /// and returns any observed [`AppExit`].
    ///
    /// # Panics
    ///
    /// Panics if called before [`AppSession::init_modules`].
    pub fn tick(&mut self) -> Option<AppExit> {
        self.app.tick()
    }

    /// Polls the event bus for [`AppExit`] and returns the current exit status,
    /// if any.
    pub fn exit_status(&mut self) -> Option<AppExit> {
        self.app.exit_status()
    }
}

impl Drop for AppSession<'_> {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.app.poll_exit();
            self.app.shutdown_modules();
        }
    }
}

/// Pluggable main-loop host that drives [`App`] between setup and shutdown.
///
/// [`App::run`] runs module setup before invoking [`Runner::run`] with a scoped
/// [`AppSession`]. A runner is responsible for calling
/// [`AppSession::init_modules`] once its host environment is ready and then
/// driving [`AppSession::tick`] until an [`AppExit`] is observed. Dropping the
/// [`AppSession`] automatically runs reverse-order module shutdown.
pub trait Runner {
    /// Drives the application loop and returns the final [`AppExit`] status.
    fn run(self: Box<Self>, app: AppSession<'_>) -> AppExit;
}

/// Default headless main-loop runner.
///
/// Exits immediately with [`AppExit::Success`] when no modules are registered;
/// otherwise initializes modules and ticks until an [`AppExit`] event is
/// raised.
#[derive(Debug, Default)]
pub struct HeadlessRunner;

impl Runner for HeadlessRunner {
    fn run(self: Box<Self>, mut app: AppSession<'_>) -> AppExit {
        if app.module_count() == 0 {
            return AppExit::Success;
        }
        app.init_modules();
        loop {
            if let Some(exit) = app.exit_status() {
                return exit;
            }
            if let Some(exit) = app.tick() {
                return exit;
            }
        }
    }
}
