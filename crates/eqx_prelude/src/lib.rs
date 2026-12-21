//! Curated, `wgpu`- and `winit`-free public facade assembled for the root
//! `equivarx` crate.

mod init_config;

pub use crate::init_config::{AppInitConfig, AppMode};

/// Curated core runtime APIs from `eqx_core`.
pub mod core {
    /// Top-level application builder and lifecycle orchestrator.
    pub mod app {
        pub use eqx_core::app::App;
    }

    /// Encapsulated execution context passed into module hooks.
    pub mod context {
        pub use eqx_core::context::AppContext;
    }

    /// Typed broadcast event marker and per-consumer read tracker.
    pub mod events {
        pub use eqx_core::events::{Event, EventTracker};
    }

    /// Uniform loop termination status.
    pub mod exit {
        pub use eqx_core::exit::AppExit;
    }

    /// Stateful engine/application module lifecycle trait.
    pub mod module {
        pub use eqx_core::module::Module;
    }

    /// Access-controlled singleton resource traits and errors.
    pub mod resources {
        pub use eqx_core::resources::{Error, Resource, ResourcePermission};
    }

    /// Pluggable main-loop runner trait and scoped run session handle
    /// (built-in runners are selected via [`crate::AppInitConfig`]).
    pub mod runner {
        pub use eqx_core::runner::{AppSession, Runner};
    }

    /// Core async I/O runtime and task handle types.
    pub mod runtime {
        pub use eqx_core::runtime::{IoRuntime, JoinError, TaskHandle};
    }

    /// Frame timing configuration and read-only frame time snapshot.
    pub mod time {
        pub use eqx_core::time::{FrameClock, FrameTime};
    }
}

/// Curated `winit`-free utility APIs from `eqx_utils`.
pub mod utils {
    /// Engine-native keyboard/mouse events and persistent input state resources.
    pub mod input {
        pub use eqx_utils::input::{
            ButtonState, CursorMoved, KeyCode, KeyboardInput, KeyboardState, MouseButton,
            MouseButtonInput, MouseMotion, MouseScrollUnit, MouseState, MouseWheel, ScrollDelta,
        };
    }
}

/// Curated `wgpu`- and `winit`-free windowing and display APIs from `eqx_window`.
pub mod window {
    /// Engine-native window lifecycle and cursor-capture events and state.
    pub mod events {
        pub use eqx_window::events::{
            CursorCaptureRequest, CursorCaptureState, CursorGrabMode, WindowCloseRequested,
            WindowFocused, WindowResized, WindowScaleFactorChanged,
        };
    }

    pub use eqx_window::{PrimaryWindow, WindowConfig, WindowDisplay};
}

/// Curated everyday types re-exported at the root of `equivarx`.
pub mod prelude {
    pub use crate::init_config::{AppInitConfig, AppMode};
    pub use eqx_core::prelude::*;
    pub use eqx_utils::prelude::*;
    pub use eqx_window::prelude::*;
}
