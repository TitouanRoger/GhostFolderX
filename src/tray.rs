use crate::state::Core;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

#[allow(dead_code)]
pub fn show_window(ctx: &eframe::egui::Context) {
    use eframe::egui::ViewportCommand as V;
    ctx.send_viewport_cmd(V::Visible(true));
    ctx.send_viewport_cmd(V::Minimized(false));
    ctx.send_viewport_cmd(V::Focus);
    ctx.request_repaint();
}

#[cfg(windows)]
pub struct Tray {
    icon: tray_icon::TrayIcon,
}

#[cfg(windows)]
impl Tray {
    pub fn set_visible(&self, v: bool) {
        let _ = self.icon.set_visible(v);
    }
}

#[cfg(windows)]
pub fn create(core: Arc<Core>, ctx: eframe::egui::Context, quit: Arc<AtomicBool>) -> Option<Tray> {
    use crate::i18n::tr;
    use std::sync::atomic::Ordering::SeqCst;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let (rgba, w, h) = crate::assets::logo_rgba(32)?;
    let icon = Icon::from_rgba(rgba, w, h).ok()?;
    let menu = Menu::new();
    let open = MenuItem::new(tr("tray.open"), true, None);
    let scan = MenuItem::new(tr("tray.scan_now"), true, None);
    let quit_item = MenuItem::new(tr("tray.quit"), true, None);
    menu.append_items(&[&open, &scan, &quit_item]).ok()?;
    let tray = TrayIconBuilder::new()
        .with_icon(icon)
        .with_tooltip("GhostFolderX")
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()
        .ok()?;
    tray.set_visible(crate::settings::get().tray).ok();

    let (open_id, scan_id, quit_id) = (open.id().clone(), scan.id().clone(), quit_item.id().clone());
    std::thread::spawn(move || loop {
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == open_id {
                show_window(&ctx);
            } else if ev.id == scan_id {
                core.start_scan(true);
            } else if ev.id == quit_id {
                quit.store(true, SeqCst);
                core.stop_scan();
                ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
                ctx.request_repaint();
                std::thread::spawn(|| {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    std::process::exit(0);
                });
            }
        }
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                show_window(&ctx);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    });
    Some(Tray { icon: tray })
}

#[cfg(not(windows))]
pub struct Tray;

#[cfg(not(windows))]
impl Tray {
    pub fn set_visible(&self, _v: bool) {}
}

#[cfg(not(windows))]
pub fn create(_core: Arc<Core>, _ctx: eframe::egui::Context, _quit: Arc<AtomicBool>) -> Option<Tray> {
    None
}
