use crate::app::App;
use crate::exit::AppExit;

/// Pluggable main-loop host that drives [`App`] between setup and shutdown.
///
/// [`App::run`] runs module setup before invoking [`Runner::run`] and runs
/// module shutdown after [`Runner::run`] returns. A runner is responsible for
/// calling [`App::init_modules`] once its host environment is ready and then
/// driving [`App::tick`] until an [`AppExit`] is observed.
pub trait Runner {
    /// Drives the application loop and returns the final [`AppExit`] status.
    fn run(self: Box<Self>, app: &mut App) -> AppExit;
}

/// Default headless main-loop runner.
///
/// Exits immediately with [`AppExit::Success`] when no modules are registered;
/// otherwise initializes modules and ticks until an [`AppExit`] event is
/// raised.
#[derive(Debug, Default)]
pub struct HeadlessRunner;

impl Runner for HeadlessRunner {
    fn run(self: Box<Self>, app: &mut App) -> AppExit {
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
