use crate::cleaner::{self, BatchInfo};
use crate::state::{CleanOptions, Core};
use crate::i18n::{self, text, tr, trf};
use crate::models::*;
use crate::scanner::Scope;
use crate::update;
use crate::util::{fmt_date, fmt_size};
use crate::{history, ignore, platform, settings, theme, tray, treemap, util};
use eframe::egui::{self, Align, Layout, Margin, RichText, Sense};
use egui_extras::{Column, TableBuilder};
use std::cmp::Ordering;
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Arc;

const COL_KEYS: [&str; 7] = [
    "col.item",
    "col.reasons",
    "col.publisher",
    "col.size",
    "col.modified",
    "col.accessed",
    "col.confidence",
];
const SCHEDULE_HOURS: [u32; 4] = [0, 6, 24, 168];

enum ViewRow {
    Group { root: String, children: Vec<usize>, size: u64 },
    Item(usize),
}

enum Action {
    Sort(usize),
    SetGroup(Vec<usize>, bool),
    ToggleCollapse(String),
    Preview(u64),
    OpenLocation(u64),
    Ignore(u64),
    IgnoreProgram(u64),
    Locks(u64),
}

struct UninstallState {
    list: Vec<crate::registry::Program>,
    filter: String,
    sel: Option<usize>,
    armed: bool,
}

struct PreviewState {
    path: String,
    rows: Vec<(u64, String)>,
    count: usize,
    total: u64,
}

struct ConfirmState {
    text: String,
    items: Vec<GhostItem>,
    opts: CleanOptions,
    summary: Vec<(String, usize, u64)>,
    low_space: bool,
}

struct IgnoreState {
    list: Vec<String>,
    sel: Option<usize>,
}

struct QuarantineState {
    batches: Vec<BatchInfo>,
    sel: Option<usize>,
    note: String,
    details: Vec<(String, String)>,
}

struct SettingsState {
    lang: String,
    sched: usize,
    purge: u32,
    temp: u32,
    auto: bool,
    tray: bool,
    roots: Vec<String>,
    sel_root: Option<usize>,
    auto_update: bool,
    advanced: bool,
    theme: String,
    uninstall_armed: bool,
}

pub struct GhostApp {
    core: Arc<Core>,
    is_admin: bool,
    quit: Arc<AtomicBool>,
    tray: Option<tray::Tray>,
    logo: Option<egui::TextureHandle>,
    search: String,
    cat: String,
    age: u32,
    min_size: u32,
    min_conf: u32,
    sort_col: usize,
    sort_desc: bool,
    collapsed: HashSet<String>,
    view: Vec<ViewRow>,
    view_dirty: bool,
    seen_version: u64,
    chk_all: bool,
    opt_quar: bool,
    opt_rp: bool,
    opt_kill: bool,
    preview: Option<PreviewState>,
    treemap_open: bool,
    quarantine: Option<QuarantineState>,
    settings_dlg: Option<SettingsState>,
    confirm: Option<ConfirmState>,
    message: Option<(String, String)>,
    ignore_dlg: Option<IgnoreState>,
    history_dlg: Option<Vec<history::Entry>>,
    uninstall_dlg: Option<UninstallState>,
    advanced: bool,
    update_dlg: Option<update::Release>,
    undo_batch: Option<String>,
    group_prog: bool,
    focus_search: bool,
}

impl GhostApp {
    pub fn new(cc: &eframe::CreationContext<'_>, is_admin: bool) -> Self {
        theme::set_light(theme::resolve(&settings::get().theme, &cc.egui_ctx));
        theme::apply(&cc.egui_ctx);
        let core = Core::new(cc.egui_ctx.clone());
        core.spawn_background_jobs();
        let quit = Arc::new(AtomicBool::new(false));
        let tray = tray::create(core.clone(), cc.egui_ctx.clone(), quit.clone());
        let logo = crate::assets::logo_rgba(128).map(|(rgba, w, h)| {
            cc.egui_ctx.load_texture(
                "logo",
                egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba),
                egui::TextureOptions::LINEAR,
            )
        });
        #[cfg(debug_assertions)]
        if std::env::var_os("GFX_AUTOSCAN").is_some() {
            core.start_scan(false);
        }
        #[cfg(debug_assertions)]
        let debug_open = std::env::var("GFX_OPEN").unwrap_or_default();
        #[allow(unused_mut)]
        let mut app = GhostApp {
            core,
            is_admin,
            quit,
            tray,
            logo,
            search: String::new(),
            cat: String::new(),
            age: 30,
            min_size: 0,
            min_conf: 0,
            sort_col: 3,
            sort_desc: true,
            collapsed: HashSet::new(),
            view: Vec::new(),
            view_dirty: true,
            seen_version: u64::MAX,
            chk_all: false,
            opt_quar: true,
            opt_rp: false,
            opt_kill: false,
            preview: None,
            treemap_open: false,
            quarantine: None,
            settings_dlg: None,
            confirm: None,
            message: None,
            ignore_dlg: None,
            history_dlg: None,
            uninstall_dlg: None,
            advanced: settings::get().advanced,
            update_dlg: None,
            undo_batch: None,
            group_prog: false,
            focus_search: false,
        };
        #[cfg(debug_assertions)]
        match debug_open.as_str() {
            "treemap" => app.treemap_open = true,
            "group" => app.group_prog = true,
            "update" => app.update_dlg = Some(update::Release { tag: "v1.0.1".into(), url: "x".into(), sha_url: String::new(), page: String::new() }),
            "history" => app.history_dlg = Some(vec![history::Entry { time: "2026-12-16 10:00".into(), count: 12, size: 734_003_200, quarantined: true }, history::Entry { time: "2026-12-10 18:30".into(), count: 4, size: 52_428_800, quarantined: false }]),
            "ignore" => app.ignore_dlg = Some(IgnoreState { list: vec!["c:\\program files\\sometool".into(), "hklm\\software\\x".into()], sel: None }),
            "settings" => app.settings_dlg = Some(SettingsState::load()),
            "quarantine" => app.quarantine = Some(QuarantineState { batches: load_batches(), sel: Some(0), note: String::new(), details: cleaner::batch_entries(&cleaner::list_batches().first().cloned().unwrap_or_default()) }),
            "message" => app.message = Some(("Nettoyage terminé".into(), "3 — 1.2 Go\n\nJournal : C:\\ProgramData\\GhostFolderX\\Logs\\x.json".into())),
            _ => {}
        }
        app
    }

    fn passes(&self, it: &GhostItem, now: f64, txt: &str) -> bool {
        if !txt.is_empty() && !it.path.to_lowercase().contains(txt) {
            return false;
        }
        if !self.cat.is_empty() && !it.reasons.contains(&self.cat) {
            return false;
        }
        if it.kind.is_sized() && it.size < self.min_size as u64 * 1024 * 1024 {
            return false;
        }
        if it.kind == Kind::Folder && (now - it.last_modified.max(0.0)) / 86400.0 < self.age as f64 {
            return false;
        }
        if !self.advanced && (it.confidence < 60 || matches!(it.kind, Kind::Driver | Kind::Device)) {
            return false;
        }
        it.confidence >= self.min_conf as i32
    }

    fn cmp_items(&self, a: &GhostItem, b: &GhostItem) -> Ordering {
        let o = match self.sort_col {
            0 => a.path.to_lowercase().cmp(&b.path.to_lowercase()),
            1 => a.reasons.join(" ").cmp(&b.reasons.join(" ")),
            2 => a.publisher.to_lowercase().cmp(&b.publisher.to_lowercase()),
            3 => a.size.cmp(&b.size),
            4 => a.last_modified.partial_cmp(&b.last_modified).unwrap_or(Ordering::Equal),
            5 => a.last_access.partial_cmp(&b.last_access).unwrap_or(Ordering::Equal),
            _ => a.confidence.cmp(&b.confidence),
        };
        if self.sort_desc { o.reverse() } else { o }
    }

    fn rebuild_view(&mut self) {
        let core = self.core.clone();
        let items = core.items.lock().unwrap();
        let (now, txt) = (util::now_secs(), self.search.to_lowercase());
        let mut groups: Vec<(String, String, bool, Vec<usize>)> = Vec::new();
        for (i, it) in items.iter().enumerate() {
            if !self.passes(it, now, &txt) {
                continue;
            }
            let by_prog = self.group_prog
                && matches!(it.kind, Kind::Folder | Kind::Registry | Kind::Startup | Kind::Task | Kind::Shortcut);
            let (gk, label) = if by_prog {
                let p = it.program();
                let n = util::norm(&p);
                (if n.is_empty() { p.to_lowercase() } else { n }, p)
            } else {
                (it.root.clone(), it.root.clone())
            };
            match groups.iter_mut().find(|g| g.0 == gk && g.2 == by_prog) {
                Some(g) => g.3.push(i),
                None => groups.push((gk, label, by_prog, vec![i])),
            }
        }
        let mut merged: Vec<(String, Vec<usize>)> = Vec::new();
        let mut others: Vec<usize> = Vec::new();
        for (_, label, by_prog, v) in groups {
            if by_prog && v.len() < 2 {
                others.extend(v);
            } else {
                merged.push((label, v));
            }
        }
        if !others.is_empty() {
            merged.push(("root.other".to_string(), others));
        }
        let mut groups: Vec<(String, Vec<usize>, u64)> = merged
            .into_iter()
            .map(|(r, mut v)| {
                v.sort_by(|&a, &b| self.cmp_items(&items[a], &items[b]));
                let size = v.iter().map(|&i| items[i].size).sum();
                (r, v, size)
            })
            .collect();
        groups.sort_by(|a, b| b.2.cmp(&a.2));
        self.view.clear();
        for (root, children, size) in groups {
            let open = !self.collapsed.contains(&root);
            let kids = children.clone();
            self.view.push(ViewRow::Group { root, children, size });
            if open {
                self.view.extend(kids.into_iter().map(ViewRow::Item));
            }
        }
        self.view_dirty = false;
    }

    fn visible_indices(&self) -> Vec<usize> {
        self.view
            .iter()
            .flat_map(|r| match r {
                ViewRow::Group { children, .. } => children.clone(),
                ViewRow::Item(_) => Vec::new(),
            })
            .collect()
    }

    fn visible_items(&self) -> Vec<GhostItem> {
        let items = self.core.items.lock().unwrap();
        self.visible_indices().into_iter().filter_map(|i| items.get(i).cloned()).collect()
    }

    fn sync(&mut self) {
        let v = self.core.version.load(SeqCst);
        if v != self.seen_version {
            self.seen_version = v;
            self.view_dirty = true;
        }
        if self.view_dirty {
            self.rebuild_view();
        }
        let res = self.core.clean_result.lock().ok().and_then(|mut r| r.take());
        if let Some(r) = res {
            let title = tr("dlg.clean_done");
            self.message =
                Some((title, trf("dlg.result", &[&r.count.to_string(), &fmt_size(r.size), &r.logfile])));
            self.undo_batch = r.batch;
        }
        if self.update_dlg.is_none() {
            self.update_dlg = self.core.update.lock().ok().and_then(|mut u| u.take());
        }
        let notice = self.core.notice.lock().ok().and_then(|mut n| n.take());
        if let Some(n) = notice {
            self.message = Some(n);
            self.undo_batch = None;
        }
    }

    fn handle_close(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        let tray_on = self.tray.is_some() && settings::get().tray;
        if !self.quit.load(SeqCst) && tray_on {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            platform::notify("GhostFolderX", &tr("tray.still_running"));
        } else {
            self.core.stop_scan();
        }
    }

    fn apply(&mut self, actions: Vec<Action>) {
        for a in actions {
            match a {
                Action::Sort(c) => {
                    if self.sort_col == c {
                        self.sort_desc = !self.sort_desc;
                    } else {
                        self.sort_col = c;
                        self.sort_desc = c >= 3;
                    }
                    self.view_dirty = true;
                }
                Action::SetGroup(idx, v) => {
                    let mut items = self.core.items.lock().unwrap();
                    for i in idx {
                        if let Some(it) = items.get_mut(i) {
                            it.checked = v;
                        }
                    }
                }
                Action::ToggleCollapse(root) => {
                    if !self.collapsed.remove(&root) {
                        self.collapsed.insert(root);
                    }
                    self.view_dirty = true;
                }
                Action::Preview(id) => {
                    let path = self.core.items.lock().unwrap().iter().find(|x| x.id == id).map(|x| x.path.clone());
                    if let Some(p) = path {
                        self.preview = Some(build_preview(&p));
                    }
                }
                Action::OpenLocation(id) => {
                    let path = self.core.items.lock().unwrap().iter().find(|x| x.id == id).map(|x| x.path.clone());
                    if let Some(p) = path {
                        platform::open_path(&p);
                    }
                }
                Action::Locks(id) => {
                    let path = self.core.items.lock().unwrap().iter().find(|x| x.id == id).map(|x| x.path.clone());
                    if let Some(p) = path {
                        let core = self.core.clone();
                        std::thread::spawn(move || {
                            let l = cleaner::find_locking_processes(&p);
                            let body = if l.is_empty() {
                                tr("locks.none")
                            } else {
                                l.iter().map(|x| format!("{} [{}]", x.name, x.pid)).collect::<Vec<_>>().join("\n")
                            };
                            core.post_notice(tr("locks.title"), format!("{p}\n\n{body}"));
                        });
                    }
                }
                Action::IgnoreProgram(id) => {
                    let mut items = self.core.items.lock().unwrap();
                    if let Some(prog) = items.iter().find(|x| x.id == id).map(|x| x.program()) {
                        items.retain(|x| {
                            if x.program() == prog {
                                ignore::add(&x.path);
                                false
                            } else {
                                true
                            }
                        });
                    }
                    drop(items);
                    self.core.bump();
                }
                Action::Ignore(id) => {
                    let mut items = self.core.items.lock().unwrap();
                    if let Some(pos) = items.iter().position(|x| x.id == id) {
                        let it = items.remove(pos);
                        ignore::add(&it.path);
                    }
                    drop(items);
                    self.core.bump();
                }
            }
        }
    }

    fn export_report(&mut self) {
        let items = self.visible_items();
        let Some(f) = platform::save_file(&tr("ui.export_report"), "ghostfolderx_report.json") else { return };
        let res = if f.to_lowercase().ends_with(".csv") {
            let mut out = String::from("\u{feff}path;kind;reasons;size;confidence;publisher;last_modified\r\n");
            for it in &items {
                let reasons = it.reasons.iter().map(|r| text(r)).collect::<Vec<_>>().join(" | ");
                let row = [
                    it.path.clone(),
                    it.kind.as_str().to_string(),
                    reasons,
                    it.size.to_string(),
                    it.confidence.to_string(),
                    it.publisher.clone(),
                    fmt_date(it.last_modified),
                ];
                let line: Vec<String> = row.iter().map(|c| format!("\"{}\"", c.replace('"', "\"\""))).collect();
                out.push_str(&line.join(";"));
                out.push_str("\r\n");
            }
            std::fs::write(&f, out)
        } else {
            let json: Vec<_> = items.iter().map(|i| i.to_json()).collect();
            std::fs::write(&f, serde_json::to_string_pretty(&json).unwrap_or_default())
        };
        self.message = Some(match res {
            Ok(()) => (tr("ui.export_report"), trf("ui.export_done", &[&items.len().to_string(), &f])),
            Err(e) => (tr("ui.export_report"), e.to_string()),
        });
        self.undo_batch = None;
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        use egui::Key;
        #[cfg(debug_assertions)]
        if std::env::var("GFX_OPEN").as_deref() == Ok("confirm")
            && self.confirm.is_none()
            && !self.core.items.lock().unwrap().is_empty()
            && !self.core.busy()
        {
            self.chk_all = true;
            let (v, idx) = (true, self.visible_indices());
            self.apply(vec![Action::SetGroup(idx, v)]);
            self.open_confirm();
            std::env::remove_var("GFX_OPEN");
        }
        let (f5, find, all, export, go, esc) = ctx.input(|i| {
            (
                i.key_pressed(Key::F5),
                i.modifiers.command && i.key_pressed(Key::F),
                i.modifiers.command && i.key_pressed(Key::A),
                i.modifiers.command && i.key_pressed(Key::E),
                i.modifiers.command && i.key_pressed(Key::Enter),
                i.key_pressed(Key::Escape),
            )
        });
        if esc {
            if self.message.is_some() {
                self.message = None;
                self.undo_batch = None;
            } else if self.confirm.is_some() {
                self.confirm = None;
            } else if self.ignore_dlg.is_some() {
                self.ignore_dlg = None;
            } else if self.uninstall_dlg.is_some() {
                self.uninstall_dlg = None;
            } else if self.history_dlg.is_some() {
                self.history_dlg = None;
            } else if self.quarantine.is_some() {
                self.quarantine = None;
            } else if self.settings_dlg.is_some() {
                self.settings_dlg = None;
            } else if self.preview.is_some() {
                self.preview = None;
            } else if self.treemap_open {
                self.treemap_open = false;
            }
            return;
        }
        let dialog = self.confirm.is_some() || self.message.is_some() || self.settings_dlg.is_some();
        if dialog {
            return;
        }
        if f5 && !self.core.busy() {
            self.core.start_scan(false);
        }
        if find {
            self.focus_search = true;
        }
        if all && !ctx.wants_keyboard_input() {
            self.chk_all = !self.chk_all;
            let (v, idx) = (self.chk_all, self.visible_indices());
            self.apply(vec![Action::SetGroup(idx, v)]);
        }
        if export {
            self.export_report();
        }
        if go && !self.core.busy() {
            self.open_confirm();
        }
    }

    fn open_confirm(&mut self) {
        let sel: Vec<GhostItem> = self.visible_items().into_iter().filter(|i| i.checked).collect();
        if sel.is_empty() {
            return;
        }
        let mode = tr(if self.opt_quar {
            "mode.quarantine"
        } else {
            "mode.delete"
        });
        let extra = if self.opt_kill { tr("dlg.kill_note") } else { String::new() };
        let msg = trf(
            "dlg.confirm_text",
            &[&sel.len().to_string(), &fmt_size(sel.iter().map(|i| i.size).sum()), &mode, &extra],
        );
        let opts = CleanOptions { quarantine: self.opt_quar, restore_point: self.opt_rp, kill: self.opt_kill };
        let mut summary: Vec<(String, usize, u64)> = Vec::new();
        for it in &sel {
            let label = it.reasons.first().map(|r| text(r)).unwrap_or_default();
            match summary.iter_mut().find(|s| s.0 == label) {
                Some(s) => {
                    s.1 += 1;
                    s.2 += it.size;
                }
                None => summary.push((label, 1, it.size)),
            }
        }
        summary.sort_by(|a, b| b.2.cmp(&a.2));
        let total: u64 = sel.iter().map(|i| i.size).sum();
        let sys = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        let low_space = self.opt_quar
            && platform::disk_free(&format!("{sys}\\")).is_some_and(|(free, _)| total > free.saturating_sub(free / 10));
        self.confirm = Some(ConfirmState { text: msg, items: sel, opts, summary, low_space });
    }

    fn ui_header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if let Some(tex) = &self.logo {
                ui.add(egui::Image::new((tex.id(), egui::vec2(64.0, 64.0))));
            }
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.label(RichText::new("GhostFolderX").size(22.0).strong().color(theme::strong_text()));
                let mode = tr(if self.is_admin { "ui.admin" } else { "ui.not_admin" });
                ui.horizontal(|ui| {
                    ui.label(RichText::new(mode).color(theme::subtle()));
                    let sys = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
                    if let Some((free, total)) = platform::disk_free(&format!("{sys}\\")) {
                        let low = free < 10 * 1024 * 1024 * 1024 || free * 10 < total;
                        let t = trf("ui.disk", &[&sys, &fmt_size(free), &fmt_size(total)]);
                        let t = if low { format!("⚠ {t}") } else { t };
                        ui.label(RichText::new(t).color(if low { theme::danger_color() } else { theme::subtle() }));
                    }
                    let q = self.core.quarantine_bytes.load(SeqCst);
                    if q > 0 {
                        let big = q > 5 * 1024 * 1024 * 1024;
                        let t = trf("ui.quarantine_size", &[&fmt_size(q)]);
                        let t = if big { format!("⚠ {t}") } else { t };
                        ui.label(RichText::new(t).color(if big { theme::danger_color() } else { theme::subtle() }));
                    }
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let scanning = self.core.scanning.load(SeqCst);
                if ui.add_enabled(scanning, egui::Button::new(tr("ui.cancel"))).clicked() {
                    self.core.stop_scan();
                }
                let idle = !self.core.busy();
                ui.add_enabled_ui(idle, |ui| {
                    ui.menu_button("⏷", |ui| {
                        for (key, which) in [
                            ("scan.folders", "folders"),
                            ("scan.registry", "registry"),
                            ("scan.system", "system"),
                            ("scan.caches", "caches"),
                        ] {
                            if ui.button(tr(key)).clicked() {
                                self.core.start_scan_scope(false, Scope::only(which));
                                ui.close_menu();
                            }
                        }
                    })
                    .response
                    .on_hover_text(tr("scan.targeted"));
                });
                if ui.add_enabled(idle, theme::primary(tr("ui.scan_start"))).clicked() {
                    self.core.start_scan(false);
                }
            });
        });
    }

    fn ui_filters(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        egui::Frame::none()
            .fill(theme::card())
            .stroke(egui::Stroke::new(1.0_f32, theme::card_border()))
            .rounding(10.0)
            .inner_margin(Margin::same(10.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text(tr("ui.search_hint"))
                            .desired_width(240.0),
                    );
                    changed |= r.changed();
                    if self.focus_search {
                        r.request_focus();
                        self.focus_search = false;
                    }
                    let cur = if self.cat.is_empty() { tr("ui.all_categories") } else { tr(&self.cat) };
                    egui::ComboBox::from_id_salt("cat").selected_text(cur).show_ui(ui, |ui| {
                        if ui.selectable_value(&mut self.cat, String::new(), tr("ui.all_categories")).changed() {
                            changed = true;
                        }
                        for r in [R_ORPHAN, R_EMPTY, R_JUNK, R_REG, R_STARTUP, R_TASK, R_FW, R_SERVICE, R_UWP, R_GAME, R_GAME_CACHE, R_DRIVER, R_DEVICE, R_CACHE, R_TEMP] {
                            if ui.selectable_value(&mut self.cat, r.to_string(), tr(r)).changed() {
                                changed = true;
                            }
                        }
                    });
                    changed |= ui
                        .add(egui::DragValue::new(&mut self.age).range(0..=3650).suffix(tr("ui.age_suffix")))
                        .changed();
                    changed |= ui
                        .add(egui::DragValue::new(&mut self.min_size).range(0..=100000).suffix(tr("ui.size_suffix")))
                        .changed();
                    changed |= ui
                        .add(egui::DragValue::new(&mut self.min_conf).range(0..=100).suffix(tr("ui.conf_suffix")))
                        .changed();
                    if ui.checkbox(&mut self.advanced, tr("ui.advanced")).on_hover_text(tr("ui.advanced_tip")).changed() {
                        let mut s = settings::get();
                        s.advanced = self.advanced;
                        settings::save(s);
                        changed = true;
                        if self.advanced && !self.core.busy() {
                            self.core.start_scan(false);
                        }
                    }
                });
            });
        if changed {
            self.view_dirty = true;
        }
    }

    fn ui_bar(&mut self, ui: &mut egui::Ui) {
        let (sel, vis, sel_size, tot_size) = {
            let items = self.core.items.lock().unwrap();
            let idx = self.visible_indices();
            let mut s = (0usize, idx.len(), 0u64, 0u64);
            for i in idx {
                if let Some(it) = items.get(i) {
                    s.3 += it.size;
                    if it.checked {
                        s.0 += 1;
                        s.2 += it.size;
                    }
                }
            }
            s
        };
        ui.horizontal(|ui| {
            if ui.checkbox(&mut self.chk_all, tr("ui.check_all")).changed() {
                let v = self.chk_all;
                let idx = self.visible_indices();
                self.apply(vec![Action::SetGroup(idx, v)]);
            }
            if ui.checkbox(&mut self.group_prog, tr("ui.group_program")).changed() {
                self.view_dirty = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let txt = if self.core.items.lock().unwrap().is_empty() && !self.core.scanning.load(SeqCst) {
                    tr("ui.no_scan")
                } else {
                    format!("{sel}/{vis}  •  {}  ({} {})", fmt_size(sel_size), tr("ui.total"), fmt_size(tot_size))
                };
                ui.label(RichText::new(txt).strong().color(theme::accent()));
            });
        });
    }

    fn ui_table(&mut self, ui: &mut egui::Ui) {
        let core = self.core.clone();
        if self.view.is_empty() {
            let none_yet = core.items.lock().unwrap().is_empty();
            if !core.scanning.load(SeqCst) {
                ui.add_space(60.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(tr(if none_yet { "ui.empty_hint" } else { "ui.no_match" })).size(15.0).color(theme::subtle()));
                });
                return;
            }
        }
        let mut actions: Vec<Action> = Vec::new();
        let (sort_col, sort_desc) = (self.sort_col, self.sort_desc);
        {
            let mut items = core.items.lock().unwrap();
            let view = &self.view;
            let collapsed = &self.collapsed;
            TableBuilder::new(ui)
                .striped(true)
                .resizable(true)
                .sense(Sense::click())
                .cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::initial(430.0).at_least(200.0).clip(true))
                .column(Column::initial(200.0).at_least(60.0).clip(true))
                .column(Column::initial(170.0).at_least(60.0).clip(true))
                .column(Column::initial(80.0).at_least(50.0).clip(true))
                .column(Column::initial(100.0).at_least(60.0).clip(true))
                .column(Column::initial(100.0).at_least(60.0).clip(true))
                .column(Column::remainder().at_least(60.0).clip(true))
                .min_scrolled_height(120.0)
                .header(26.0, |mut h| {
                    for (c, name) in COL_KEYS.iter().enumerate() {
                        h.col(|ui| {
                            let arrow = if c == sort_col { if sort_desc { " ⏷" } else { " ⏶" } } else { "" };
                            let r = ui.add(
                                egui::Label::new(RichText::new(format!("{}{arrow}", tr(name))).strong())
                                    .sense(Sense::click()),
                            );
                            if r.clicked() {
                                actions.push(Action::Sort(c));
                            }
                        });
                    }
                })
                .body(|body| {
                    body.rows(24.0, view.len(), |mut row| {
                        match &view[row.index()] {
                            ViewRow::Group { root, children, size } => {
                                row.set_selected(true);
                                let n = children.len();
                                let sel = children.iter().filter(|&&i| items.get(i).is_some_and(|x| x.checked)).count();
                                row.col(|ui| {
                                    let mut all = n > 0 && sel == n;
                                    let r = ui.add(egui::Checkbox::new(&mut all, "").indeterminate(sel > 0 && sel < n));
                                    if r.changed() {
                                        actions.push(Action::SetGroup(children.clone(), all));
                                    }
                                    let arrow = if collapsed.contains(root) { "▶" } else { "⏷" };
                                    let t = RichText::new(format!("{arrow} {}", text(root))).strong();
                                    if ui.add(egui::Label::new(t).sense(Sense::click())).clicked() {
                                        actions.push(Action::ToggleCollapse(root.clone()));
                                    }
                                });
                                row.col(|ui| {
                                    ui.label(n.to_string());
                                });
                                row.col(|_| {});
                                row.col(|ui| {
                                    ui.label(fmt_size(*size));
                                });
                                row.col(|_| {});
                                row.col(|_| {});
                                row.col(|_| {});
                            }
                            ViewRow::Item(i) => {
                                let i = *i;
                                let Some(it) = items.get_mut(i) else { return };
                                row.col(|ui| {
                                    ui.add_space(14.0);
                                    ui.checkbox(&mut it.checked, "");
                                    ui.add(egui::Label::new(it.path.as_str()).truncate()).on_hover_text(it.path.as_str());
                                });
                                row.col(|ui| {
                                    let t = it.reasons.iter().map(|x| text(x)).collect::<Vec<_>>().join(" • ");
                                    ui.add(egui::Label::new(t).truncate());
                                });
                                row.col(|ui| {
                                    ui.add(egui::Label::new(it.publisher.as_str()).truncate());
                                });
                                row.col(|ui| {
                                    ui.label(if it.kind.is_sized() { fmt_size(it.size) } else { "—".into() });
                                });
                                row.col(|ui| {
                                    ui.label(fmt_date(it.last_modified));
                                });
                                row.col(|ui| {
                                    ui.label(fmt_date(it.last_access));
                                });
                                row.col(|ui| {
                                    if ui
                                        .add(egui::Button::new(RichText::new("×").color(theme::subtle())).frame(false).small())
                                        .on_hover_text(tr("menu.ignore"))
                                        .clicked()
                                    {
                                        actions.push(Action::Ignore(it.id));
                                    }
                                    ui.label(RichText::new(format!("{} %", it.confidence)).color(theme::confidence_color(it.confidence)))
                                        .on_hover_ui(|ui| {
                                            ui.label(RichText::new(tr("score.title")).strong());
                                            if it.notes.is_empty() {
                                                ui.label(trf("score.fixed", &[&it.confidence.to_string()]));
                                            } else {
                                                for n in &it.notes {
                                                    ui.label(text(n));
                                                }
                                            }
                                        });
                                });
                                let id = it.id;
                                let (sized, is_dir, exists) =
                                    (it.kind.is_sized(), Path::new(&it.path).is_dir(), Path::new(&it.path).exists());
                                row.response().context_menu(|ui| {
                                    if sized && is_dir && ui.button(tr("menu.preview")).clicked() {
                                        actions.push(Action::Preview(id));
                                        ui.close_menu();
                                    }
                                    if sized && is_dir && ui.button(tr("menu.locks")).clicked() {
                                        actions.push(Action::Locks(id));
                                        ui.close_menu();
                                    }
                                    if sized && exists && ui.button(tr("menu.open_location")).clicked() {
                                        actions.push(Action::OpenLocation(id));
                                        ui.close_menu();
                                    }
                                    if ui.button(tr("menu.ignore")).clicked() {
                                        actions.push(Action::Ignore(id));
                                        ui.close_menu();
                                    }
                                    if ui.button(tr("menu.ignore_program")).clicked() {
                                        actions.push(Action::IgnoreProgram(id));
                                        ui.close_menu();
                                    }
                                });
                            }
                        }
                    });
                });
        }
        self.apply(actions);
    }

    fn ui_bottom(&mut self, ui: &mut egui::Ui) {
        let prog = self.core.progress.lock().unwrap().clone();
        let frac = if prog.total == 0 { 0.0 } else { prog.done as f32 / prog.total as f32 };
        ui.add_space(6.0);
        ui.add(egui::ProgressBar::new(frac.clamp(0.0, 1.0)).desired_height(10.0).fill(theme::accent()));
        ui.label(RichText::new(&prog.label).color(theme::subtle()));
        let busy = self.core.busy();
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.opt_quar, tr("opt.quarantine"));
            ui.checkbox(&mut self.opt_rp, tr("opt.restore_point"));
            ui.checkbox(&mut self.opt_kill, tr("opt.kill"));
        });
        ui.horizontal(|ui| {
            if ui.button(tr("ui.treemap")).clicked() {
                self.treemap_open = true;
            }
            if ui.button(tr("ui.quarantine")).clicked() {
                self.quarantine = Some(QuarantineState { batches: load_batches(), sel: None, note: String::new(), details: Vec::new() });
            }
            if ui.button(tr("ui.programs")).clicked() {
                self.uninstall_dlg = Some(UninstallState { list: crate::registry::installed_programs(), filter: String::new(), sel: None, armed: false });
            }
            if ui.button(tr("ui.history")).clicked() {
                self.history_dlg = Some(history::load());
            }
            if ui.button(tr("ui.exclusions")).clicked() {
                self.ignore_dlg = Some(IgnoreState { list: ignore::list(), sel: None });
            }
            if ui.button(tr("ui.export_report")).clicked() {
                self.export_report();
            }
            if ui.button(tr("ui.export_log")).clicked() {
                if let Some(f) = platform::save_file(&tr("ui.export_log"), "ghostfolderx_log.json") {
                    if let Ok(l) = self.core.log.lock() {
                        if let Err(e) = l.export(&f) {
                            self.message = Some((tr("ui.export_log"), e.to_string()));
                        }
                    }
                }
            }
            if ui.button(tr("ui.settings")).clicked() {
                self.settings_dlg = Some(SettingsState::load());
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let any_sel = {
                    let items = self.core.items.lock().unwrap();
                    self.visible_indices().iter().any(|&i| items.get(i).is_some_and(|x| x.checked))
                };
                if ui.add_enabled(any_sel && !busy, theme::danger(tr("ui.clean"))).clicked() {
                    self.open_confirm();
                }
            });
        });
        ui.add_space(4.0);
    }

    fn ui_dialogs(&mut self, ctx: &egui::Context) {
        let mut close = false;
        if let Some(p) = &self.preview {
            egui::Window::new(&p.path).id(egui::Id::new("preview")).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.screen_rect().center()).default_size([780.0, 520.0]).show(ctx, |ui| {
                ui.label(trf("preview.summary", &[&p.count.to_string(), &fmt_size(p.total)]));
                egui::ScrollArea::vertical().show_rows(ui, 20.0, p.rows.len(), |ui, range| {
                    for (size, rel) in &p.rows[range] {
                        ui.horizontal(|ui| {
                            ui.add_sized([90.0, 18.0], egui::Label::new(fmt_size(*size)));
                            ui.add(egui::Label::new(rel.as_str()).truncate());
                        });
                    }
                });
                if ui.button(tr("ui.close")).clicked() {
                    close = true;
                }
            });
        }
        if close {
            self.preview = None;
        }

        if self.treemap_open {
            let items = self.visible_items();
            let mut open = true;
            egui::Window::new(tr("ui.treemap")).id(egui::Id::new("treemap_win")).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.screen_rect().center()).default_size([1000.0, 640.0]).open(&mut open).show(ctx, |ui| {
                treemap::show(ui, &items);
            });
            self.treemap_open = open;
        }

        let mut q_close = false;
        let mut q_action: Option<&'static str> = None;
        if let Some(q) = &mut self.quarantine {
            egui::Window::new(tr("q.title")).id(egui::Id::new("quarantine_win")).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.screen_rect().center()).default_size([640.0, 420.0]).show(ctx, |ui| {
                egui::Grid::new("qgrid").striped(true).num_columns(3).min_col_width(120.0).show(ui, |ui| {
                    for h in ["q.date", "q.items", "col.size"] {
                        ui.label(RichText::new(tr(h)).strong());
                    }
                    ui.end_row();
                    for (i, b) in q.batches.iter().enumerate() {
                        let label = b.date.format("%Y-%m-%d %H:%M").to_string();
                        if ui.selectable_label(q.sel == Some(i), label).clicked() {
                            q.sel = Some(i);
                            q.details = cleaner::batch_entries(&b.batch);
                        }
                        ui.label(b.count.to_string());
                        ui.label(fmt_size(b.size));
                        ui.end_row();
                    }
                });
                if q.sel.is_some() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(trf("q.contents", &[&q.details.len().to_string()])).color(theme::subtle()));
                    egui::Frame::none()
                        .fill(theme::input_bg())
                        .stroke(egui::Stroke::new(1.0_f32, theme::border()))
                        .rounding(5.0)
                        .inner_margin(Margin::same(4.0))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical().max_height(200.0).id_salt("q_details").show_rows(ui, 18.0, q.details.len(), |ui, range| {
                                ui.set_min_width(ui.available_width());
                                for (kind, original) in &q.details[range] {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(tr(&format!("q.kind.{kind}"))).color(theme::subtle()));
                                        ui.add(egui::Label::new(original.as_str()).truncate());
                                    });
                                }
                            });
                        });
                }
                if !q.note.is_empty() {
                    ui.label(RichText::new(&q.note).color(theme::accent()));
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("q.restore")).clicked() {
                        q_action = Some("restore");
                    }
                    if ui.button(tr("q.delete")).clicked() {
                        q_action = Some("delete");
                    }
                    if ui.button(tr("q.purge")).clicked() {
                        q_action = Some("purge");
                    }
                    if ui.button(tr("ui.close")).clicked() {
                        q_close = true;
                    }
                });
            });
        }
        if let (Some(a), Some(q)) = (q_action, &mut self.quarantine) {
            let sel = q.sel.and_then(|i| q.batches.get(i)).map(|b| b.batch.clone());
            match (a, sel) {
                ("restore", Some(b)) => {
                    let (n, t) = cleaner::restore_batch(&b, &self.core.log);
                    q.note = format!("{} : {n}/{t}", tr("q.restore"));
                }
                ("delete", Some(b)) => {
                    cleaner::purge_batch(&b);
                    q.batches = load_batches();
                    q.sel = None;
                    q.details.clear();
                }
                ("purge", _) => {
                    let n = cleaner::auto_purge(settings::get().purge_days);
                    q.batches = load_batches();
                    q.sel = None;
                    q.details.clear();
                    q.note = format!("{} : {}", tr("q.purge"), trf("q.batches", &[&n.to_string()]));
                }
                _ => {}
            }
        }
        if q_close {
            self.quarantine = None;
        }

        let mut s_close = false;
        let mut s_save = false;
        if let Some(s) = &mut self.settings_dlg {
            egui::Window::new(tr("ui.settings")).id(egui::Id::new("settings_win")).collapsible(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.screen_rect().center()).show(ctx, |ui| {
                egui::Grid::new("sgrid").num_columns(2).show(ui, |ui| {
                    ui.label(tr("set.language"));
                    let langs = i18n::available();
                    let cur = langs.iter().find(|(c, _)| *c == s.lang).map(|(_, n)| n.clone()).unwrap_or_else(|| s.lang.clone());
                    egui::ComboBox::from_id_salt("lang").selected_text(cur).show_ui(ui, |ui| {
                        for (code, name) in &langs {
                            ui.selectable_value(&mut s.lang, code.clone(), name.as_str());
                        }
                    });
                    ui.end_row();
                    ui.label(tr("set.theme"));
                    let tnames = [("dark", tr("set.theme_dark")), ("light", tr("set.theme_light")), ("system", tr("set.theme_system"))];
                    let tcur = tnames.iter().find(|(c, _)| *c == s.theme).map(|(_, n)| n.clone()).unwrap_or_default();
                    egui::ComboBox::from_id_salt("theme").selected_text(tcur).show_ui(ui, |ui| {
                        for (c, n) in &tnames {
                            ui.selectable_value(&mut s.theme, c.to_string(), n.as_str());
                        }
                    });
                    ui.end_row();
                    ui.label(tr("set.auto_scan"));
                    let names = [tr("set.disabled"), tr("set.every_6h"), tr("set.daily"), tr("set.weekly")];
                    egui::ComboBox::from_id_salt("sched").selected_text(names[s.sched].clone()).show_ui(ui, |ui| {
                        for (i, n) in names.iter().enumerate() {
                            ui.selectable_value(&mut s.sched, i, n.as_str());
                        }
                    });
                    ui.end_row();
                    ui.label(tr("set.purge_days"));
                    ui.add(egui::DragValue::new(&mut s.purge).range(1..=3650));
                    ui.end_row();
                    ui.label(tr("set.temp_days"));
                    ui.add(egui::DragValue::new(&mut s.temp).range(0..=365));
                    ui.end_row();
                });
                ui.checkbox(&mut s.auto, tr("set.autostart"));
                ui.checkbox(&mut s.tray, tr("set.tray"));
                ui.checkbox(&mut s.auto_update, tr("set.auto_update"));
                ui.checkbox(&mut s.advanced, tr("ui.advanced")).on_hover_text(tr("ui.advanced_tip"));
                ui.horizontal(|ui| {
                    ui.label(RichText::new(trf("set.version", &[update::current_version()])).color(theme::subtle()));
                    if ui.button(tr("set.check_update")).clicked() {
                        self.core.check_update(true);
                    }
                    if update::installed_by_setup() {
                    } else if update::is_installed() {
                        let key = if s.uninstall_armed { "set.uninstall_confirm" } else { "set.uninstall" };
                        if ui.button(tr(key)).clicked() {
                            if s.uninstall_armed {
                                if update::uninstall().is_ok() {
                                    std::process::exit(0);
                                }
                            } else {
                                s.uninstall_armed = true;
                            }
                        }
                    } else if ui.button(tr("set.install")).clicked() {
                        let (title, body) = match update::install() {
                            Ok(p) => (tr("set.install"), trf("upd.installed", &[&p.display().to_string()])),
                            Err(e) => (tr("set.install"), e),
                        };
                        self.core.post_notice(title, body);
                    }
                });
                if settings::is_portable() {
                    ui.label(RichText::new(trf("set.portable", &[&settings::data_dir().display().to_string()])).small().color(theme::subtle()));
                }
                ui.label(RichText::new(tr("set.tray_restart")).small().color(theme::subtle()));
                ui.label(tr("set.extra_roots"));
                egui::Frame::none()
                    .fill(theme::input_bg())
                    .stroke(egui::Stroke::new(1.0_f32, theme::border()))
                    .rounding(5.0)
                    .inner_margin(Margin::same(4.0))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical().min_scrolled_height(80.0).max_height(110.0).id_salt("roots").show(ui, |ui| {
                            ui.set_min_size(egui::vec2(360.0, 76.0));
                            for (i, r) in s.roots.iter().enumerate() {
                                if ui.selectable_label(s.sel_root == Some(i), r).clicked() {
                                    s.sel_root = Some(i);
                                }
                            }
                        });
                    });
                ui.horizontal(|ui| {
                    if ui.button(tr("set.add_folder")).clicked() {
                        if let Some(d) = platform::pick_folder(&tr("set.add_folder")) {
                            if !s.roots.contains(&d) {
                                s.roots.push(d);
                            }
                        }
                    }
                    if ui.button(tr("set.remove")).clicked() {
                        if let Some(i) = s.sel_root.take() {
                            if i < s.roots.len() {
                                s.roots.remove(i);
                            }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui.add(theme::primary(tr("ui.save"))).clicked() {
                        s_save = true;
                    }
                    if ui.button(tr("ui.close")).clicked() {
                        s_close = true;
                    }
                });
            });
        }
        if s_save {
            if let Some(s) = self.settings_dlg.take() {
                let old = settings::get();
                let new = settings::Settings {
                    lang: s.lang.clone(),
                    schedule_hours: SCHEDULE_HOURS[s.sched.min(3)],
                    purge_days: s.purge,
                    temp_days: s.temp,
                    autostart: s.auto,
                    tray: s.tray,
                    extra_roots: s.roots,
                    auto_update: s.auto_update,
                    advanced: s.advanced,
                    theme: s.theme.clone(),
                };
                self.advanced = new.advanced;
                self.view_dirty = true;
                settings::save(new.clone());
                if old.autostart != new.autostart {
                    settings::set_autostart(new.autostart);
                }
                if let Some(t) = &self.tray {
                    t.set_visible(new.tray);
                }
            }
        } else if s_close {
            self.settings_dlg = None;
        }

        let mut decision: Option<bool> = None;
        if let Some(c) = &self.confirm {
            egui::Window::new(tr("dlg.confirm")).id(egui::Id::new("confirm_win"))
                .collapsible(false)
                .resizable(true)
                .default_width(640.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(&c.text);
                    ui.add_space(4.0);
                    egui::Grid::new("confirm_summary").num_columns(3).spacing([24.0, 4.0]).show(ui, |ui| {
                        for (label, n, size) in &c.summary {
                            ui.label(label);
                            ui.label(n.to_string());
                            ui.label(fmt_size(*size));
                            ui.end_row();
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new(tr("dlg.list_title")).color(theme::subtle()));
                    egui::Frame::none()
                        .fill(theme::input_bg())
                        .stroke(egui::Stroke::new(1.0_f32, theme::border()))
                        .rounding(5.0)
                        .inner_margin(Margin::same(4.0))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical().max_height(220.0).id_salt("confirm_list").show_rows(
                                ui,
                                18.0,
                                c.items.len(),
                                |ui, range| {
                                    ui.set_min_width(ui.available_width());
                                    for it in &c.items[range] {
                                        ui.add(egui::Label::new(it.path.as_str()).truncate());
                                    }
                                },
                            );
                        });
                    if c.low_space {
                        ui.label(RichText::new(tr("dlg.low_space")).color(theme::danger_color()));
                    }
                    ui.label(tr("dlg.continue"));
                    ui.horizontal(|ui| {
                        if ui.add(theme::danger(tr("ui.ok"))).clicked() {
                            decision = Some(true);
                        }
                        if ui.button(tr("ui.cancel")).clicked() {
                            decision = Some(false);
                        }
                    });
                });
        }
        match decision {
            Some(true) => {
                if let Some(c) = self.confirm.take() {
                    self.core.start_clean(c.items, c.opts);
                }
            }
            Some(false) => self.confirm = None,
            None => {}
        }

        let mut msg_close = false;
        let mut undo = false;
        if let Some((title, body)) = &self.message {
            egui::Window::new(title)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(body);
                    ui.horizontal(|ui| {
                        if ui.button(tr("ui.ok")).clicked() {
                            msg_close = true;
                        }
                        if self.undo_batch.is_some() && ui.button(tr("dlg.undo")).clicked() {
                            undo = true;
                        }
                    });
                });
        }
        if undo {
            if let Some(b) = self.undo_batch.take() {
                let (n, t) = cleaner::restore_batch(&b, &self.core.log);
                self.message = Some((tr("dlg.undo"), trf("dlg.undo_done", &[&n.to_string(), &t.to_string()])));
                self.core.refresh_quarantine_size();
                self.core.start_scan(false);
            }
        } else if msg_close {
            self.message = None;
            self.undo_batch = None;
        }

        let mut up_action: Option<bool> = None;
        if let Some(rel) = &self.update_dlg {
            let auto = !rel.url.is_empty() && cfg!(windows);
            egui::Window::new(tr("upd.dlg_title"))
                .id(egui::Id::new("update_win"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(trf("upd.prompt", &[&rel.tag, update::current_version()]));
                    ui.label(tr(if auto { "upd.ask_install" } else { "upd.ask_page" }));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.add(theme::primary(tr(if auto { "upd.yes" } else { "upd.open_page" }))).clicked() {
                            up_action = Some(true);
                        }
                        if ui.button(tr("upd.later")).clicked() {
                            up_action = Some(false);
                        }
                    });
                });
        }
        match up_action {
            Some(true) => {
                if let Some(rel) = self.update_dlg.take() {
                    if rel.url.is_empty() || !cfg!(windows) {
                        platform::open_path(&rel.page);
                    } else if self.core.busy() {
                        self.core.post_notice(tr("upd.title"), tr("upd.busy"));
                    } else {
                        self.core.install_update(rel);
                    }
                }
            }
            Some(false) => self.update_dlg = None,
            None => {}
        }

        let mut un_close = false;
        let mut un_run: Option<(String, String)> = None;
        if let Some(d) = &mut self.uninstall_dlg {
            egui::Window::new(tr("un.title"))
                .id(egui::Id::new("uninstall_win"))
                .pivot(egui::Align2::CENTER_CENTER)
                .default_pos(ctx.screen_rect().center())
                .default_size([560.0, 460.0])
                .show(ctx, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut d.filter).hint_text(tr("ui.search_hint")).desired_width(f32::INFINITY));
                    let f = d.filter.to_lowercase();
                    egui::ScrollArea::vertical().max_height(320.0).id_salt("un_list").show(ui, |ui| {
                        for (i, p) in d.list.iter().enumerate() {
                            if !f.is_empty() && !p.display.to_lowercase().contains(&f) && !p.publisher.to_lowercase().contains(&f) {
                                continue;
                            }
                            let label = if p.publisher.is_empty() { p.display.clone() } else { format!("{}  —  {}", p.display, p.publisher) };
                            if ui.selectable_label(d.sel == Some(i), label).clicked() {
                                d.sel = Some(i);
                                d.armed = false;
                            }
                        }
                    });
                    ui.label(RichText::new(tr("un.hint")).color(theme::subtle()));
                    ui.horizontal(|ui| {
                        if let Some(p) = d.sel.and_then(|i| d.list.get(i)) {
                            let key = if d.armed { "un.confirm" } else { "un.run" };
                            let b = if d.armed { theme::danger(tr(key)) } else { theme::primary(tr(key)) };
                            if ui.add(b).clicked() {
                                if d.armed {
                                    un_run = Some((p.display.clone(), p.uninstall.clone()));
                                } else {
                                    d.armed = true;
                                }
                            }
                        }
                        if ui.button(tr("ui.close")).clicked() {
                            un_close = true;
                        }
                    });
                });
        }
        if let Some((name, cmd)) = un_run {
            self.uninstall_dlg = None;
            let core = self.core.clone();
            std::thread::spawn(move || {
                platform::run_uninstaller(&cmd);
                *core.uninstalled.lock().unwrap() = Some(name);
                core.ctx.request_repaint();
            });
        } else if un_close {
            self.uninstall_dlg = None;
        }
        if let Some(name) = self.core.uninstalled.lock().unwrap().take() {
            self.search = name;
            self.view_dirty = true;
            if !self.core.busy() {
                self.core.start_scan(false);
            }
        }

        let mut h_close = false;
        let mut h_clear = false;
        if let Some(h) = &self.history_dlg {
            egui::Window::new(tr("hist.title"))
                .id(egui::Id::new("history_win"))
                .pivot(egui::Align2::CENTER_CENTER)
                .default_pos(ctx.screen_rect().center())
                .default_size([560.0, 420.0])
                .show(ctx, |ui| {
                    if h.is_empty() {
                        ui.label(RichText::new(tr("hist.empty")).color(theme::subtle()));
                    }
                    egui::ScrollArea::vertical().max_height(300.0).id_salt("hist_list").show(ui, |ui| {
                        egui::Grid::new("hgrid").striped(true).num_columns(4).min_col_width(110.0).show(ui, |ui| {
                            for k in ["q.date", "q.items", "col.size", "hist.mode"] {
                                ui.label(RichText::new(tr(k)).strong());
                            }
                            ui.end_row();
                            for e in h.iter().rev() {
                                ui.label(&e.time);
                                ui.label(e.count.to_string());
                                ui.label(fmt_size(e.size));
                                ui.label(tr(if e.quarantined { "hist.quarantine" } else { "hist.permanent" }));
                                ui.end_row();
                            }
                        });
                    });
                    let (n, size) = history::totals(h);
                    ui.add_space(4.0);
                    ui.label(RichText::new(trf("hist.total", &[&n.to_string(), &fmt_size(size)])).strong());
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!h.is_empty(), egui::Button::new(tr("hist.clear"))).clicked() {
                            h_clear = true;
                        }
                        if ui.button(tr("ui.close")).clicked() {
                            h_close = true;
                        }
                    });
                });
        }
        if h_clear {
            history::clear();
            self.history_dlg = Some(Vec::new());
        }
        if h_close {
            self.history_dlg = None;
        }

        let mut ig_close = false;
        let mut ig_remove: Option<String> = None;
        if let Some(d) = &mut self.ignore_dlg {
            egui::Window::new(tr("ui.exclusions"))
                .id(egui::Id::new("ignore_win"))
                .pivot(egui::Align2::CENTER_CENTER)
                .default_pos(ctx.screen_rect().center())
                .default_size([700.0, 420.0])
                .show(ctx, |ui| {
                    if d.list.is_empty() {
                        ui.label(RichText::new(tr("ign.empty")).color(theme::subtle()));
                    }
                    egui::ScrollArea::vertical().max_height(300.0).id_salt("ign_list").show(ui, |ui| {
                        ui.set_min_width(640.0);
                        for (i, k) in d.list.iter().enumerate() {
                            if ui.selectable_label(d.sel == Some(i), k).clicked() {
                                d.sel = Some(i);
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.add_enabled(d.sel.is_some(), egui::Button::new(tr("ign.remove"))).clicked() {
                            ig_remove = d.sel.and_then(|i| d.list.get(i).cloned());
                        }
                        if ui.button(tr("ui.close")).clicked() {
                            ig_close = true;
                        }
                    });
                });
        }
        if let (Some(k), Some(d)) = (ig_remove, &mut self.ignore_dlg) {
            ignore::remove(&k);
            d.list = ignore::list();
            d.sel = None;
        }
        if ig_close {
            self.ignore_dlg = None;
        }
    }
}

impl SettingsState {
    fn load() -> Self {
        let s = settings::get();
        SettingsState {
            lang: s.lang.clone(),
            sched: SCHEDULE_HOURS.iter().position(|&h| h == s.schedule_hours).unwrap_or(0),
            purge: s.purge_days,
            temp: s.temp_days,
            auto: s.autostart,
            tray: s.tray,
            roots: s.extra_roots,
            sel_root: None,
            auto_update: s.auto_update,
            advanced: s.advanced,
            theme: s.theme.clone(),
            uninstall_armed: false,
        }
    }
}

fn load_batches() -> Vec<BatchInfo> {
    cleaner::list_batches().iter().map(|b| cleaner::batch_info(b)).collect()
}

fn build_preview(path: &str) -> PreviewState {
    let mut rows: Vec<(u64, String)> = Vec::new();
    let mut stack = vec![std::path::PathBuf::from(path)];
    'walk: while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(md) = e.metadata() else { continue };
            if md.is_dir() {
                stack.push(e.path());
            } else {
                let rel = e.path().strip_prefix(path).map(|p| p.display().to_string()).unwrap_or_default();
                rows.push((md.len(), rel));
                if rows.len() > 50_000 {
                    break 'walk;
                }
            }
        }
    }
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    let total = rows.iter().map(|r| r.0).sum();
    let count = rows.len();
    rows.truncate(2000);
    PreviewState { path: path.to_string(), rows, count, total }
}

impl eframe::App for GhostApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let want_light = theme::resolve(&settings::get().theme, ctx);
        if want_light != theme::is_light() {
            theme::set_light(want_light);
            theme::apply(ctx);
        }
        self.handle_close(ctx);
        self.sync();
        self.handle_keys(ctx);
        egui::TopBottomPanel::bottom("bottom")
            .frame(egui::Frame::none().fill(theme::bg()).inner_margin(Margin::symmetric(18.0, 6.0)))
            .show(ctx, |ui| self.ui_bottom(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(theme::bg()).inner_margin(Margin { left: 18.0, right: 18.0, top: 14.0, bottom: 4.0 }))
            .show(ctx, |ui| {
                self.ui_header(ui);
                self.ui_filters(ui);
                self.ui_bar(ui);
                self.ui_table(ui);
            });
        self.ui_dialogs(ctx);
    }
}
