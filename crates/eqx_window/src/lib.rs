/*!
`eqx_window` provides window creation, engine-native window events, and basic rendering utilities (camera, texture, light, etc.)
There is a separate crate `eqx_render` for deeper rendering algorithms
*/

mod camera;
pub mod events;
mod primitives;
mod resource;
mod texture;
mod window_display;
mod winit_event_bridge;

pub mod prelude {
    pub use crate::window_display::WindowDisplay;
}
