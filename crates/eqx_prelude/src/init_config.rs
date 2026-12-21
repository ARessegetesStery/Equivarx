//! Top-level startup configuration wiring [`App`] with either headless or
//! windowed execution.

use eqx_core::app::App;
use eqx_core::time::FrameClock;
use eqx_window::{WindowConfig, WindowRunner};

/// Execution mode selected by [`AppInitConfig`].
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub enum AppMode {
    /// Headless main loop (no OS window or event loop).
    #[default]
    Headless,
    /// Windowed main loop hosted by `winit` with the given window settings.
    Windowed(WindowConfig),
}

/// Top-level startup configuration that constructs a pre-wired [`App`].
///
/// Defaults to [`AppMode::Headless`] and [`FrameClock::WallClock`]. After
/// [`Self::build`] returns [`App`], standard [`App`] methods (`add_module`,
/// `insert_resource`, `run`) take over.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct AppInitConfig {
    /// Execution mode (headless or windowed).
    pub mode: AppMode,
    /// Frame clock used on each frame tick during [`App::run`].
    pub clock: FrameClock,
}

impl AppInitConfig {
    /// Creates a headless startup configuration using [`FrameClock::WallClock`].
    pub fn headless() -> Self {
        Self::default()
    }

    /// Creates a windowed startup configuration using `window` and
    /// [`FrameClock::WallClock`].
    pub fn windowed(window: WindowConfig) -> Self {
        Self {
            mode: AppMode::Windowed(window),
            clock: FrameClock::WallClock,
        }
    }

    /// Configures the [`FrameClock`] installed on the built [`App`].
    pub fn with_clock(mut self, clock: FrameClock) -> Self {
        self.clock = clock;
        self
    }

    /// Constructs and configures an [`App`] according to this configuration.
    pub fn build(self) -> App {
        let mut app = App::init();
        app.with_clock(self.clock);
        match self.mode {
            AppMode::Headless => {}
            AppMode::Windowed(window_config) => {
                app.with_runner(WindowRunner::new(window_config));
            }
        }
        app
    }
}
