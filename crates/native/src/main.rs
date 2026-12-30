#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() -> anyhow::Result<()> {
    if std::env::args().any(|arg| arg == "--verify-engine") {
        let lib = ym_player::mpv::load_library(None)?;
        println!("{}", lib.path.display());
        let _mpv = ym_player::mpv::Mpv::new(lib, Some("null"))?;
        return Ok(());
    }
    lunavo::run()
}
