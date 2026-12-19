//! Shared `winit`-free utilities for Equivarx crates.
//!
//! Provides engine-native keyboard and mouse input events and persistent input
//! state resources ([`input`]), alongside legacy shader and asset path lookup
//! macros until Stage 0 C3 replaces them.

pub mod input;
mod util_macros;

/// Everyday input polling types re-exported by `eqx_prelude` and `equivarx`.
///
/// Transient input event structs remain module-qualified under [`input`].
pub mod prelude {
    pub use crate::input::{
        ButtonState, KeyCode, KeyboardState, MouseButton, MouseState, ScrollDelta,
    };
}
