//! Egret: shows what fills a Mac's disk, in plain words, and clears what can go.
#[cfg(target_os = "macos")]
mod app;
#[cfg(target_os = "macos")]
mod canvas;
#[cfg(target_os = "macos")]
mod hands;
#[cfg(target_os = "macos")]
mod kit;
#[cfg(target_os = "macos")]
mod look;
#[cfg(target_os = "macos")]
mod menus;
#[cfg(target_os = "macos")]
mod quick;
#[cfg(target_os = "macos")]
mod pack;
#[cfg(target_os = "macos")]
mod sys;
#[cfg(target_os = "macos")]
mod util;
#[cfg(target_os = "macos")]
mod window;

#[cfg(target_os = "macos")]
fn main() {
    util::catch_panics_to_log();
    let cloud = sys::never_download();
    if std::env::args().any(|a| a == "--look") {
        // For the command line: looks, prints what it found, and touches nothing.
        let pro = Default::default();
        match look::look(None, &pro, None) {
            Ok(f) => {
                let found = f.found(&look::mac(), sys::running().into_iter().map(|r| r.0).collect());
                println!("{}", egret_core::view::report(&found, &f.volume, f.scan.secs, f.scan.top.files));
            }
            Err(e) => eprintln!("{e}"),
        }
        return;
    }
    let v = sys::os_version();
    util::log(&format!("Egret {} starts on macOS {}.{}.{}, cloud files left alone: {cloud}", util::VERSION, v.0, v.1, v.2));
    app::run();
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Egret runs on macOS.");
}
