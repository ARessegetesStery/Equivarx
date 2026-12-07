use crate::events::Event;
use std::num::NonZeroU8;

/// Uniform exit signal emitted on the event bus to terminate the active
/// [`crate::runner::Runner`] loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppExit {
    /// Normal termination.
    Success,
    /// Abnormal termination carrying a non-zero exit status code.
    Error(NonZeroU8),
}

impl Event for AppExit {}
