use crate::events::Event;
use std::num::NonZeroU8;
use std::process::{ExitCode, Termination};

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

impl AppExit {
    /// Combines two exit signals using the engine's precedence rule: any
    /// [`Self::Error`] overrides [`Self::Success`], and when both are errors,
    /// `self` (the earlier error code) is preserved.
    pub fn merge(self, incoming: Self) -> Self {
        match (self, incoming) {
            (Self::Error(code), _) => Self::Error(code),
            (Self::Success, other) => other,
        }
    }
}

impl Event for AppExit {}

impl Termination for AppExit {
    fn report(self) -> ExitCode {
        match self {
            Self::Success => ExitCode::SUCCESS,
            Self::Error(code) => ExitCode::from(code.get()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::AppExit;
    use std::num::NonZeroU8;
    use std::process::{ExitCode, Termination};

    #[test]
    fn merge_error_overrides_success_and_preserves_first_error() {
        let err_a = AppExit::Error(NonZeroU8::new(1).unwrap());
        let err_b = AppExit::Error(NonZeroU8::new(7).unwrap());

        assert_eq!(AppExit::Success.merge(AppExit::Success), AppExit::Success);
        assert_eq!(AppExit::Success.merge(err_a), err_a);
        assert_eq!(err_a.merge(AppExit::Success), err_a);
        assert_eq!(err_a.merge(err_b), err_a);
        assert_eq!(err_b.merge(err_a), err_b);
    }

    #[test]
    fn termination_maps_success_and_error_exit_codes() {
        assert_eq!(
            format!("{:?}", AppExit::Success.report()),
            format!("{:?}", ExitCode::SUCCESS)
        );
        let code = NonZeroU8::new(7).unwrap();
        assert_eq!(
            format!("{:?}", AppExit::Error(code).report()),
            format!("{:?}", ExitCode::from(7))
        );
    }
}
