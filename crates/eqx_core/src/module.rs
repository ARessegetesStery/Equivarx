use crate::context::AppContext;
use std::fmt;

/// Unique monotonic identifier assigned by [`crate::app::App`] to each
/// registered [`Module`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModuleId(u64);

impl ModuleId {
    /// Creates a new identifier from a raw monotonic counter value.
    pub(crate) fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Returns the raw numeric value of this module identifier.
    pub fn as_u64(self) -> u64 {
        self.0
    }
}

impl fmt::Display for ModuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ModuleId({})", self.0)
    }
}

/// Stateful engine subsystem driven by [`crate::app::App`].
///
/// Modules communicate exclusively through resources and events on
/// [`AppContext`]; direct module-to-module references are intentionally not
/// supported.
pub trait Module {
    /// Human-readable module name used for logging and diagnostics.
    ///
    /// Defaults to [`std::any::type_name::<Self>()`], which resolves to the
    /// concrete module type name even when invoked through `&dyn Module`.
    fn name(&self) -> &'static str {
        std::any::type_name::<Self>()
    }

    /// Self-setup executed in registration order at the start of `App::run`,
    /// before any module's [`Module::init`] runs. Sees startup resources
    /// inserted on [`crate::app::App`] prior to `run`.
    fn setup(&mut self, _ctx: &mut AppContext) {}

    /// Cross-module initialization executed in registration order once the
    /// active [`crate::runner::Runner`] is ready (for example, after a
    /// windowed runner creates its OS window).
    fn init(&mut self, _ctx: &mut AppContext) {}

    /// Per-frame update executed in registration order on each tick.
    fn update(&mut self, _ctx: &mut AppContext) {}

    /// Teardown executed in reverse registration order when the app exits,
    /// while [`AppContext`] is still alive.
    fn shutdown(&mut self, _ctx: &mut AppContext) {}
}
