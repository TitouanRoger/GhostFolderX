#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod assets;
mod cleaner;
mod cli;
mod state;
mod games;
mod history;
mod i18n;
mod ignore;
mod models;
mod platform;
mod reg;
mod registry;
mod scanner;
mod settings;
mod system_scan;
mod theme;
mod tray;
mod treemap;
mod update;
mod util;
mod whitelist;

fn main() {
    update::cleanup_old();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);

    if has("--scan") || has("--clean") || has("-h") || has("--help") {
        std::process::exit(cli::main(&args));
    }
    if has("--install") || has("--uninstall") {
        platform::attach_console();
        let res = if has("--install") {
            update::install().map(|p| i18n::trf("upd.installed", &[&p.display().to_string()]))
        } else {
            update::uninstall().map(|_| i18n::tr("upd.uninstalled"))
        };
        match res {
            Ok(m) => println!("{m}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if !has("--elevated") && !has("--no-elevate") && !platform::is_admin() && platform::relaunch_as_admin() {
        return;
    }

    let is_admin = platform::is_admin();
    let start_hidden = has("--tray") && settings::get().tray && cfg!(windows);
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title("GhostFolderX")
        .with_inner_size([1320.0, 820.0])
        .with_min_inner_size([900.0, 560.0])
        .with_visible(!start_hidden);
    if let Some((rgba, width, height)) = assets::logo_rgba(64) {
        viewport = viewport.with_icon(eframe::egui::IconData { rgba, width, height });
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    if let Err(e) = eframe::run_native(
        "GhostFolderX",
        options,
        Box::new(move |cc| Ok(Box::new(app::GhostApp::new(cc, is_admin)))),
    ) {
        eprintln!("GhostFolderX : {e}");
    }
}
