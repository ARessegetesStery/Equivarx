//! Core runtime substrate for Equivarx.
//!
//! Provides the `winit`-free, `wgpu`-free application host ([`prelude::App`]),
//! module lifecycle ([`prelude::Module`], [`prelude::ModuleId`]), encapsulated
//! execution context ([`prelude::AppContext`]), access-controlled typed
//! singleton resources ([`prelude::Resource`], [`prelude::ResourceAccess`]),
//! exact-once double-buffered broadcast events ([`prelude::Event`],
//! [`prelude::EventCursor`]), frame timing ([`prelude::FrameClock`],
//! [`prelude::FrameTime`]), uniform exit signaling ([`prelude::AppExit`]),
//! pluggable main-loop runners ([`prelude::Runner`], [`prelude::HeadlessRunner`]),
//! and the core async I/O runtime ([`prelude::IoRuntime`]).

mod app;
mod context;
mod events;
mod exit;
mod module;
mod resources;
mod runner;
mod runtime;
mod time;

/// Public types re-exported by `eqx_prelude` and `equivarx`.
pub mod prelude {
    pub use crate::app::App;
    pub use crate::context::AppContext;
    pub use crate::events::{Event, EventCursor};
    pub use crate::exit::AppExit;
    pub use crate::module::{Module, ModuleId};
    pub use crate::resources::{Resource, ResourceAccess, ResourceAccessError};
    pub use crate::runner::{HeadlessRunner, Runner};
    pub use crate::runtime::{IoRuntime, TaskHandle, TaskJoinError};
    pub use crate::time::{FrameClock, FrameTime};
}
