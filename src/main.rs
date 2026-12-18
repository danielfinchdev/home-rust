#![windows_subsystem = "windows"]

#[cfg(not(windows))]
compile_error!("home-rust only runs on Windows");

mod app;
mod bridge;
mod i18n;
mod settings;
mod tray;
mod win;

fn main() {
    let dirs = settings::Dirs::resolve();
    let Some(instance) = win::Instance::acquire(&dirs.instance_key()) else {
        return;
    };
    let hidden = std::env::args().any(|arg| arg == "--hidden");
    app::run(dirs, instance, hidden);
}
