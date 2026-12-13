use crate::events::Event;
use std::num::NonZeroU8;

/// Uniform exit signal emitted on the event bus to terminate the active
/// [`crate::runner::Runner`] loop.
///
/// Intentionally kept as a pure exit-status code (mirroring process exit
/// codes) rather than carrying or centralizing error text in `eqx_core`:
/// failing callers should log human-readable diagnostics locally via
/// `log::error!` using their own domain errors and emit `AppExit::Error`
/// strictly to stop the loop and report a non-zero exit status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppExit {
    /// Normal termination.
    Success,
    /// Abnormal termination carrying a non-zero exit status code.
    Error(NonZeroU8),
}

impl Event for AppExit {}
