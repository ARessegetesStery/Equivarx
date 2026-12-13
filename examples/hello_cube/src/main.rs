use equivarx::{App, WindowDisplay};

fn main() {
    println!("OUT_DIR = {}", std::env::var("OUT_DIR").unwrap());

    App::init().add_module(WindowDisplay::default()).run();
}
