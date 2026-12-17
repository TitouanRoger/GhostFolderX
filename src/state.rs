use crate::cleaner::{self, Cleaner, OperationLog};
use crate::i18n::tr;
use crate::models::GhostItem;
use crate::scanner::{ScanEngine, Scope};
use crate::{platform, settings, util};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub label: String,
}

pub struct CleanResult {
    pub count: usize,
    pub size: u64,
    pub logfile: String,
    pub batch: Option<String>,
}

#[derive(Clone, Copy)]
pub struct CleanOptions {
    pub quarantine: bool,
    pub restore_point: bool,
    pub kill: bool,
}

pub struct Core {
    pub items: Mutex<Vec<GhostItem>>,
    pub progress: Mutex<Progress>,
    pub scanning: AtomicBool,
    pub cleaning: AtomicBool,
    pub version: AtomicU64,
    pub engine: Mutex<Option<ScanEngine>>,
    pub log: Mutex<OperationLog>,
    pub clean_result: Mutex<Option<CleanResult>>,
    pub quarantine_bytes: AtomicU64,
    pub notice: Mutex<Option<(String, String)>>,
    pub update: Mutex<Option<crate::update::Release>>,
    pub updating: AtomicBool,
    pub uninstalled: Mutex<Option<String>>,
    pub ctx: eframe::egui::Context,
}

impl Core {
    pub fn new(ctx: eframe::egui::Context) -> Arc<Self> {
        Arc::new(Core {
            items: Mutex::new(Vec::new()),
            progress: Mutex::new(Progress { label: tr("status.ready"), ..Default::default() }),
            scanning: AtomicBool::new(false),
            cleaning: AtomicBool::new(false),
            version: AtomicU64::new(0),
            engine: Mutex::new(None),
            log: Mutex::new(OperationLog::default()),
            clean_result: Mutex::new(None),
            quarantine_bytes: AtomicU64::new(0),
            notice: Mutex::new(None),
            update: Mutex::new(None),
            updating: AtomicBool::new(false),
            uninstalled: Mutex::new(None),
            ctx,
        })
    }

    pub fn busy(&self) -> bool {
        self.scanning.load(SeqCst) || self.cleaning.load(SeqCst)
    }

    pub fn bump(&self) {
        self.version.fetch_add(1, SeqCst);
        self.ctx.request_repaint();
    }

    fn set_progress(&self, done: usize, total: usize, label: &str) {
        if let Ok(mut p) = self.progress.lock() {
            *p = Progress { done, total, label: label.to_string() };
        }
        self.ctx.request_repaint_after(Duration::from_millis(60));
    }

    pub fn stop_scan(&self) {
        if let Some(e) = self.engine.lock().ok().and_then(|g| g.clone()) {
            e.stop();
        }
    }

    pub fn start_scan(self: &Arc<Self>, background: bool) {
        self.start_scan_scope(background, Scope::ALL);
    }

    pub fn post_notice(&self, title: String, body: String) {
        if let Ok(mut n) = self.notice.lock() {
            *n = Some((title, body));
        }
        self.ctx.request_repaint();
    }

    pub fn check_update(self: &Arc<Self>, manual: bool) {
        let core = self.clone();
        std::thread::spawn(move || {
            match crate::update::check() {
                Ok(Some(rel)) => {
                    if let Ok(mut u) = core.update.lock() {
                        *u = Some(rel);
                    }
                }
                Ok(None) if manual => core.post_notice(
                    tr("upd.title"),
                    crate::i18n::trf("upd.up_to_date", &[crate::update::current_version()]),
                ),
                Err(e) if manual => core.post_notice(tr("upd.title"), format!("{}\n{e}", tr("upd.err_check"))),
                _ => {}
            }
            core.ctx.request_repaint();
        });
    }

    pub fn install_update(self: &Arc<Self>, rel: crate::update::Release) {
        if self.updating.swap(true, SeqCst) {
            return;
        }
        let core = self.clone();
        std::thread::spawn(move || {
            core.set_progress(0, 0, &crate::i18n::trf("upd.downloading", &[&rel.tag]));
            let res = crate::update::download(&rel).and_then(|p| crate::update::replace(&p));
            match res {
                Ok(()) if crate::update::relaunch() => std::process::exit(0),
                Ok(()) => {
                    core.updating.store(false, SeqCst);
                    core.set_progress(0, 0, &tr("status.ready"));
                    core.post_notice(tr("upd.title"), tr("upd.restart"));
                }
                Err(e) => {
                    core.updating.store(false, SeqCst);
                    core.set_progress(0, 0, &tr("status.ready"));
                    core.post_notice(tr("upd.title"), e);
                }
            }
        });
    }

    pub fn refresh_quarantine_size(self: &Arc<Self>) {
        let core = self.clone();
        std::thread::spawn(move || {
            let total: u64 = cleaner::list_batches().iter().map(|b| cleaner::batch_info(b).size).sum();
            core.quarantine_bytes.store(total, SeqCst);
            core.ctx.request_repaint();
        });
    }

    pub fn start_scan_scope(self: &Arc<Self>, background: bool, scope: Scope) {
        if self.cleaning.load(SeqCst) || self.scanning.swap(true, SeqCst) {
            return;
        }
        if let Ok(mut it) = self.items.lock() {
            it.retain(|i| !scope.matches(i.kind));
        }
        self.bump();
        let engine = ScanEngine::new();
        if let Ok(mut g) = self.engine.lock() {
            *g = Some(engine.clone());
        }
        let core = self.clone();
        std::thread::spawn(move || {
            let (c_item, c_prog) = (core.clone(), core.clone());
            #[cfg(debug_assertions)]
            if std::env::var_os("GFX_DEMO").is_some() {
                for it in demo_items() {
                    core.items.lock().unwrap().push(it);
                }
                core.version.fetch_add(1, SeqCst);
                core.scanning.store(false, SeqCst);
                core.set_progress(1, 1, &tr("status.done"));
                core.bump();
                return;
            }
            engine.run(
                scope,
                move |it| {
                    if let Ok(mut v) = c_item.items.lock() {
                        v.push(it);
                    }
                    c_item.version.fetch_add(1, SeqCst);
                    c_item.ctx.request_repaint_after(Duration::from_millis(100));
                },
                move |d, t, m| c_prog.set_progress(d, t, m),
            );
            core.scanning.store(false, SeqCst);
            let (n, size) = core
                .items
                .lock()
                .map(|v| {
                    let sel: Vec<_> = v.iter().filter(|i| i.checked).collect();
                    (sel.len(), sel.iter().map(|i| i.size).sum::<u64>())
                })
                .unwrap_or((0, 0));
            let count = core.items.lock().map(|v| v.len()).unwrap_or(0);
            core.set_progress(1, 1, &crate::i18n::trf("status.found", &[&count.to_string()]));
            core.bump();
            if background && n > 0 && settings::get().tray {
                platform::notify(&tr("notif.found"), &format!("{n} • {}", util::fmt_size(size)));
            }
        });
    }

    pub fn start_clean(self: &Arc<Self>, items: Vec<GhostItem>, opts: CleanOptions) {
        if self.busy() {
            return;
        }
        self.cleaning.store(true, SeqCst);
        self.ctx.request_repaint();
        let core = self.clone();
        std::thread::spawn(move || {
            let n = items.len();
            let mut c = Cleaner::new(&core.log, opts.quarantine, opts.kill);
            if opts.restore_point {
                core.set_progress(0, n, &tr("progress.restore_point"));
                let (ok, msg) = cleaner::create_restore_point("GhostFolderX");
                if let Ok(mut l) = core.log.lock() {
                    l.add("restore-point", "-", if ok { "OK" } else { "FAILED" }, 0, msg);
                }
            }
            let mut removed: Vec<&GhostItem> = Vec::new();
            for (i, it) in items.iter().enumerate() {
                core.set_progress(i, n, &it.path);
                if c.clean(it) {
                    removed.push(it);
                }
            }
            let logfile = c.finish();
            let batch = c.batch_name();
            core.set_progress(n, n, &tr("status.done"));
            let size = removed.iter().map(|i| i.size).sum();
            let count = removed.len();
            if count > 0 {
                crate::history::add(count, size, opts.quarantine);
            }
            let ids: std::collections::HashSet<u64> = removed.iter().map(|i| i.id).collect();
            if let Ok(mut v) = core.items.lock() {
                v.retain(|i| !ids.contains(&i.id));
            }
            if let Ok(mut r) = core.clean_result.lock() {
                *r = Some(CleanResult { count, size, logfile, batch });
            }
            core.cleaning.store(false, SeqCst);
            core.refresh_quarantine_size();
            core.bump();
        });
    }

    pub fn spawn_background_jobs(self: &Arc<Self>) {
        let core = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(3));
            cleaner::auto_purge(settings::get().purge_days);
            core.refresh_quarantine_size();
            if settings::get().auto_update {
                core.check_update(false);
            }
            let mut last_hours = 0u32;
            let mut next: Option<Instant> = None;
            loop {
                let h = settings::get().schedule_hours;
                if h != last_hours {
                    last_hours = h;
                    next = (h > 0).then(|| Instant::now() + Duration::from_secs(h as u64 * 3600));
                }
                if let Some(t) = next {
                    if Instant::now() >= t {
                        core.start_scan(true);
                        next = Some(Instant::now() + Duration::from_secs(h as u64 * 3600));
                    }
                }
                std::thread::sleep(Duration::from_secs(2));
            }
        });
    }
}

#[cfg(debug_assertions)]
fn demo_items() -> Vec<GhostItem> {
    use crate::models::*;
    let now = util::now_secs();
    let mut v = Vec::new();
    for (i, (root, name, size, conf, reasons)) in [
        ("Program Files", "C:\\Program Files\\OldGame Studio", 4_200_000_000u64, 95, vec![R_ORPHAN, R_UNINS]),
        ("Program Files", "C:\\Program Files\\EmptyThing", 0, 90, vec![R_EMPTY]),
        ("Program Files (x86)", "C:\\Program Files (x86)\\Legacy Tool", 120_000_000, 80, vec![R_ORPHAN]),
        ("AppData\\Roaming", "C:\\Users\\User\\AppData\\Roaming\\SomeEditor", 55_000_000, 55, vec![R_ORPHAN]),
        ("AppData\\Local", "C:\\Users\\User\\AppData\\Local\\Logs only", 12_000, 85, vec![R_JUNK]),
        ("Caches & Temp", "C:\\Users\\User\\AppData\\Local\\Google\\Chrome\\User Data\\Default\\Cache", 900_000_000, 95, vec![R_CACHE, "Google"]),
    ]
    .into_iter()
    .enumerate()
    {
        let mut it = GhostItem::new(name, Kind::Folder, root, reasons.into_iter().map(String::from).collect());
        if root == "Caches & Temp" {
            it.kind = Kind::Cache;
        }
        it.size = size;
        it.confidence = conf;
        it.checked = conf >= 60;
        it.last_modified = now - (i as f64 + 1.0) * 90.0 * 86400.0;
        it.last_access = now - (i as f64) * 20.0 * 86400.0;
        it.publisher = if i % 2 == 0 { "Old Corp / Old Product".into() } else { String::new() };
        v.push(it);
    }
    let mut sc = GhostItem::new("C:\\Users\\User\\Desktop\\Old Tool.lnk", Kind::Shortcut, ROOT_SHORTCUTS, vec![R_SHORTCUT.into(), crate::i18n::rs("reason.target_missing", &["D:\\Old\\tool.exe"])]);
    sc.confidence = 85;
    sc.checked = true;
    sc.publisher = "Old Corp / Old Product".into();
    v.push(sc);
    if let Some(f) = v.first_mut() {
        f.notes = crate::scanner::score_detail("Program Files", &crate::scanner::TreeInfo { files: 5, has_unins: true, ..Default::default() }, true, 400.0).1;
    }
    let mut r = GhostItem::new("HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Ghost", Kind::Registry, ROOT_REGISTRY, vec![R_REG.into(), crate::i18n::rs("reason.install_location_missing", &["D:\\Gone"])]);
    r.confidence = 70;
    r.checked = true;
    v.push(r);
    v
}
