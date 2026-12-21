//! Core runtime substrate for Equivarx.
//!
//! Provides the `winit`-free, `wgpu`-free application host ([`app::App`]),
//! module lifecycle ([`module::Module`]), encapsulated execution context
//! ([`context::AppContext`]), access-controlled typed singleton resources
//! ([`resources::Resource`], [`resources::ResourcePermission`],
//! [`resources::Error`]), exact-once double-buffered broadcast events
//! ([`events::Event`], [`events::EventTracker`]), frame timing
//! ([`time::FrameClock`], [`time::FrameTime`]), uniform exit signaling
//! ([`exit::AppExit`]), pluggable main-loop runners ([`runner::Runner`],
//! [`runner::AppSession`], [`runner::HeadlessRunner`]), and the core async I/O runtime
//! ([`runtime::IoRuntime`], [`runtime::TaskHandle`], [`runtime::JoinError`]).

pub mod app;
pub mod context;
pub mod events;
pub mod exit;
pub mod module;
pub mod resources;
pub mod runner;
pub mod runtime;
pub mod time;

/// Everyday public types re-exported by `eqx_prelude` and `equivarx`.
pub mod prelude {
    pub use crate::app::App;
    pub use crate::context::AppContext;
    pub use crate::events::{Event, EventTracker};
    pub use crate::exit::AppExit;
    pub use crate::module::Module;
    pub use crate::resources::{Resource, ResourcePermission};
    pub use crate::runner::Runner;
    pub use crate::runtime::IoRuntime;
    pub use crate::time::{FrameClock, FrameTime};
}
