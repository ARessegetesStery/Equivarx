/*!
`eqx_window` provides window creation, [`WindowRunner`], engine-native window
events, and basic rendering utilities (camera, texture, mesh, display).
There is a separate crate `eqx_render` for deeper rendering algorithms.
*/

mod camera;
pub mod events;
mod primitives;
mod resource;
mod texture;
mod window_display;
mod window_runner;
mod winit_event_bridge;

pub use window_display::WindowDisplay;
pub use window_runner::{PrimaryWindow, WindowConfig, WindowRunner};

pub mod prelude {
    pub use crate::window_display::WindowDisplay;
    pub use crate::window_runner::{PrimaryWindow, WindowConfig};
}
