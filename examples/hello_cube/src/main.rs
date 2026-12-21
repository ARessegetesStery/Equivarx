use equivarx::{
    AppContext, AppExit, AppInitConfig, KeyCode, KeyboardState, Module, WindowConfig, WindowDisplay,
};

struct EscapeExit;

impl Module for EscapeExit {
    fn update(&mut self, ctx: &mut AppContext) {
        if let Some(keyboard) = ctx.resource::<KeyboardState>() {
            if keyboard.just_pressed(KeyCode::Escape) {
                ctx.send_event(AppExit::Success);
            }
        }
    }
}

fn main() -> AppExit {
    println!("OUT_DIR = {}", std::env::var("OUT_DIR").unwrap());

    AppInitConfig::windowed(WindowConfig::default().with_title("Hello Cube"))
        .build()
        .add_module(EscapeExit)
        .add_module(WindowDisplay::default())
        .run()
}
