//! Writes the application icon's sizes as raw RGBA, drawn by the window's own `logo.rs`.
//! Built by `dmg.sh` with rustc; not part of the workspace.

#[allow(dead_code)]
#[path = "../../apps/optobench-ui/src/logo.rs"]
mod logo;

fn main() {
    let directory = std::env::args().nth(1).expect("a directory");
    for size in [16u32, 32, 64, 128, 256, 512, 1024] {
        std::fs::write(format!("{directory}/{size}.rgba"), logo::rgba(size)).expect("written");
    }
}
