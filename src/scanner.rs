use crate::i18n::{rs, tr};
use crate::models::*;
use crate::registry::{find_orphan_associations, find_orphan_registry_entries, InstalledPrograms};
use crate::util::{self, ATTR_DIRECTORY, ATTR_REPARSE};
use crate::{ignore, platform, settings, system_scan as ss};
use crate::whitelist::is_protected;
use rayon::prelude::*;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;

const JUNK_EXT: [&str; 2] = ["log", "tmp"];
const EXEC_EXT: [&str; 3] = ["exe", "dll", "sys"];

pub fn scan_roots() -> Vec<(String, String)> {
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let la = env("LOCALAPPDATA");
    let cands: Vec<(&str, Option<String>)> = vec![
        ("Program Files", env("ProgramFiles")),
        ("Program Files (x86)", env("ProgramFiles(x86)")),
        ("AppData\\Local", la.clone()),
        ("AppData\\Local\\Programs", la.as_ref().map(|l| format!("{l}\\Programs"))),
        ("AppData\\Roaming", env("APPDATA")),
        ("ProgramData", env("ProgramData")),
    ];
    let mut roots: Vec<(String, String)> = cands
        .into_iter()
        .filter_map(|(l, p)| p.filter(|p| Path::new(p).is_dir()).map(|p| (l.to_string(), p)))
        .collect();
    let sysdrive = util::normcase(&format!("{}\\", env("SystemDrive").unwrap_or_else(|| "C:".into())));
    for d in platform::fixed_drives() {
        if util::normcase(&d) == sysdrive {
            continue;
        }
        for name in ["Program Files", "Program Files (x86)"] {
            let p = format!("{d}{name}");
            if Path::new(&p).is_dir() {
                roots.push((format!("{}\\{name}", &d[..2]), p));
            }
        }
    }
    for p in settings::get().extra_roots {
        if Path::new(&p).is_dir() {
            roots.push((rs("root.folder", &[&p]), p));
        }
    }
    roots
}

#[derive(Default, Debug, Clone)]
pub struct TreeInfo {
    pub size: u64,
    pub files: u64,
    pub junk_only: bool,
    pub mtime: f64,
    pub atime: f64,
    pub execs: u32,
    pub has_unins: bool,
    pub exe: String,
}

pub fn analyze_tree(path: &str, cancel: &AtomicBool) -> TreeInfo {
    let mut t = TreeInfo { junk_only: true, ..Default::default() };
    let mut stack = vec![std::path::PathBuf::from(path)];
    while let Some(d) = stack.pop() {
        if cancel.load(Relaxed) {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&d) else {
            t.junk_only = false;
            continue;
        };
        for e in rd {
            let Ok(e) = e else {
                t.junk_only = false;
                continue;
            };
            let Ok(md) = e.metadata() else {
                t.junk_only = false;
                continue;
            };
            let attrs = util::file_attributes(&md);
            if attrs & ATTR_REPARSE != 0 && attrs & ATTR_DIRECTORY != 0 {
                continue;
            }
            if md.is_dir() {
                stack.push(e.path());
                continue;
            }
            t.files += 1;
            t.size += md.len();
            t.mtime = t.mtime.max(util::systime_secs(md.modified()));
            t.atime = t.atime.max(util::systime_secs(md.accessed()));
            let fname = e.file_name().to_string_lossy().to_lowercase();
            let ext = fname.rsplit_once('.').map(|x| x.1).unwrap_or("");
            if !JUNK_EXT.contains(&ext) {
                t.junk_only = false;
            }
            if EXEC_EXT.contains(&ext) {
                t.execs += 1;
            }
            if ext == "exe" {
                if fname.starts_with("unins") || fname.starts_with("uninstall") {
                    t.has_unins = true;
                } else if t.exe.is_empty() {
                    t.exe = e.path().display().to_string();
                }
            }
        }
    }
    t
}

#[cfg(test)]
pub fn score(label: &str, t: &TreeInfo, orphan: bool, age_days: f64) -> i32 {
    score_detail(label, t, orphan, age_days).0
}

pub fn score_detail(label: &str, t: &TreeInfo, orphan: bool, age_days: f64) -> (i32, Vec<String>) {
    let program_files = !label.starts_with("root.") && label.contains("Program Files");
    let mut notes: Vec<String> = Vec::new();
    let mut note = |key: &str, v: i32| notes.push(rs(key, &[&format!("{v:+}")]));
    let mut conf: i32 = if t.files == 0 {
        note("score.empty", 90);
        90
    } else if t.junk_only {
        note("score.junk", 85);
        85
    } else {
        0
    };
    if !orphan {
        notes.push(rs("score.total", &[&conf.to_string()]));
        return (conf, notes);
    }
    if conf != 0 {
        let c = (conf + 10).min(100);
        notes.push(rs("score.orphan_bonus", &[&format!("{:+}", c - conf)]));
        notes.push(rs("score.total", &[&c.to_string()]));
        return (c, notes);
    }
    conf = if program_files {
        note("score.base_pf", 75);
        75
    } else if label == "ProgramData" {
        note("score.base_pd", 55);
        55
    } else {
        note("score.base_other", 40);
        40
    };
    if t.has_unins && program_files {
        conf += 15;
        note("score.unins", 15);
    }
    if age_days > 365.0 {
        conf += 15;
        note("score.age_old", 15);
    } else if age_days > 180.0 {
        conf += 10;
        note("score.age_mid", 10);
    } else if age_days < 30.0 {
        conf -= 25;
        note("score.age_recent", -25);
    }
    if t.execs > 0 && !program_files {
        conf -= 10;
        note("score.execs", -10);
    } else if t.execs == 0 && !program_files {
        conf += 5;
        note("score.no_execs", 5);
    }
    let conf = conf.clamp(0, 100);
    notes.push(rs("score.total", &[&conf.to_string()]));
    (conf, notes)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scope {
    pub folders: bool,
    pub registry: bool,
    pub system: bool,
    pub caches: bool,
}

impl Scope {
    pub const ALL: Scope = Scope { folders: true, registry: true, system: true, caches: true };

    pub fn only(which: &str) -> Scope {
        let none = Scope { folders: false, registry: false, system: false, caches: false };
        match which {
            "folders" => Scope { folders: true, ..none },
            "registry" => Scope { registry: true, ..none },
            "system" => Scope { system: true, ..none },
            "caches" => Scope { caches: true, ..none },
            _ => Scope::ALL,
        }
    }

    pub fn matches(&self, k: Kind) -> bool {
        match k {
            Kind::Folder => self.folders,
            Kind::Registry => self.registry,
            Kind::Startup | Kind::Task | Kind::Firewall | Kind::Shortcut | Kind::Service | Kind::Driver | Kind::Device => self.system,
            Kind::Cache | Kind::Temp => self.caches,
        }
    }
}

#[derive(Clone)]
pub struct ScanEngine {
    pub cancel: Arc<AtomicBool>,
}

impl ScanEngine {
    pub fn new() -> Self {
        ScanEngine { cancel: Arc::new(AtomicBool::new(false)) }
    }

    pub fn stop(&self) {
        self.cancel.store(true, Relaxed);
    }

    pub fn run<F, P>(&self, scope: Scope, on_item: F, on_progress: P)
    where
        F: Fn(GhostItem) + Sync + Send,
        P: Fn(usize, usize, &str) + Sync + Send,
    {
        on_progress(0, 0, &tr("progress.index"));
        let installed = InstalledPrograms::load();
        let ignored = ignore::load();
        let cancel = &*self.cancel;

        let mut candidates: Vec<(String, String)> = Vec::new();
        let roots = if scope.folders { scan_roots() } else { Vec::new() };
        for (label, root) in roots {
            let Ok(rd) = std::fs::read_dir(&root) else { continue };
            for e in rd.flatten() {
                let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                let p = e.path().display().to_string();
                if is_dir && !is_protected(&p) && !ignore::is_ignored(&p, &ignored) {
                    candidates.push((label.clone(), p));
                }
            }
        }
        let total = candidates.len();
        on_progress(0, total, &crate::i18n::trf("progress.folders_to_scan", &[&total.to_string()]));

        let work = |label: &str, path: &str| -> Option<GhostItem> {
            if cancel.load(Relaxed) {
                return None;
            }
            let mut t = analyze_tree(path, cancel);
            if let Ok(md) = std::fs::metadata(path) {
                t.mtime = t.mtime.max(util::systime_secs(md.modified()));
            }
            let mut reasons: Vec<String> = Vec::new();
            if t.files == 0 {
                reasons.push(R_EMPTY.into());
            } else if t.junk_only {
                reasons.push(R_JUNK.into());
            }
            let mut orphan = !installed.is_known(path);
            let mut publisher = String::new();
            if orphan && !t.exe.is_empty() {
                let (company, product) = platform::file_version_info(&t.exe);
                publisher = [company.as_str(), product.as_str()]
                    .iter()
                    .filter(|x| !x.is_empty())
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" / ");
                if (!company.is_empty() && installed.is_known_name(&company))
                    || (!product.is_empty() && installed.is_known_name(&product))
                {
                    orphan = false;
                }
            }
            if orphan {
                reasons.push(R_ORPHAN.into());
                if t.has_unins {
                    reasons.push(R_UNINS.into());
                }
            }
            if reasons.is_empty() {
                return None;
            }
            let age = if t.mtime > 0.0 { (util::now_secs() - t.mtime) / 86400.0 } else { 9999.0 };
            let (conf, notes) = score_detail(label, &t, orphan, age);
            let mut it = GhostItem::new(path, Kind::Folder, label, reasons);
            it.size = t.size;
            it.last_modified = t.mtime;
            it.last_access = t.atime;
            it.files = t.files;
            it.confidence = conf;
            it.checked = conf >= 60;
            it.publisher = publisher;
            it.notes = notes;
            Some(it)
        };

        let done = AtomicUsize::new(0);
        let threads = (std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4) * 4).min(32);
        match rayon::ThreadPoolBuilder::new().num_threads(threads).build() {
            Ok(pool) => pool.install(|| {
                candidates.par_iter().for_each(|(l, p)| {
                    if cancel.load(Relaxed) {
                        return;
                    }
                    let item = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(l, p))).ok().flatten();
                    if let Some(it) = item {
                        on_item(it);
                    }
                    let d = done.fetch_add(1, Relaxed) + 1;
                    if d % 5 == 0 || d == total {
                        on_progress(d, total, &tr("progress.folders"));
                    }
                });
            }),
            Err(_) => {
                for (l, p) in &candidates {
                    if cancel.load(Relaxed) {
                        break;
                    }
                    if let Some(it) = work(l, p) {
                        on_item(it);
                    }
                }
            }
        }

        if !cancel.load(Relaxed) {
            let mut found = Vec::new();
            if scope.registry {
                on_progress(total, total, &tr("progress.registry"));
                found = find_orphan_registry_entries();
                found.extend(find_orphan_associations());
            }
            for (key, why) in found {
                if !ignore::is_ignored(&key, &ignored) {
                    let mut it = GhostItem::new(key, Kind::Registry, ROOT_REGISTRY, vec![R_REG.into(), why]);
                    it.confidence = 70;
                    it.checked = true;
                    on_item(it);
                }
            }
            if scope.folders {
                on_progress(total, total, &tr("progress.games"));
                for it in crate::games::scan_games(cancel).into_iter().chain(ss::scan_uwp(cancel)) {
                    if !ignore::is_ignored(&it.path, &ignored) {
                        on_item(it);
                    }
                }
            }
            type Step<'a> = (&'static str, Box<dyn Fn() -> Vec<GhostItem> + 'a>);
            let mut steps: Vec<Step> = Vec::new();
            if scope.system {
                steps.push((
                    "progress.system",
                    Box::new(|| {
                        let mut v = ss::scan_startup();
                        v.extend(ss::scan_tasks());
                        v.extend(ss::scan_firewall());
                        v.extend(ss::scan_shortcuts());
                        v.extend(ss::scan_services());
                        if crate::settings::get().advanced {
                            v.extend(ss::scan_hardware());
                        }
                        v
                    }),
                ));
            }
            if scope.caches {
                steps.push((
                    "progress.caches",
                    Box::new(move || {
                        let mut v = ss::scan_caches(cancel);
                        v.extend(ss::scan_temp(settings::get().temp_days as u64, cancel));
                        v
                    }),
                ));
            }
            for (label, f) in steps {
                if cancel.load(Relaxed) {
                    break;
                }
                on_progress(total, total, &tr(label));
                for it in f() {
                    if !ignore::is_ignored(&it.path, &ignored) {
                        on_item(it);
                    }
                }
            }
        }
        on_progress(total, total, &tr("status.done"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: u64, junk: bool, execs: u32, unins: bool) -> TreeInfo {
        TreeInfo { files, junk_only: junk, execs, has_unins: unins, ..Default::default() }
    }

    #[test]
    fn empty_and_junk_folders() {
        assert_eq!(score("Program Files", &tree(0, true, 0, false), false, 10.0), 90);
        assert_eq!(score("Program Files", &tree(0, true, 0, false), true, 10.0), 100);
        assert_eq!(score("AppData\\Local", &tree(3, true, 0, false), false, 10.0), 85);
        assert_eq!(score("AppData\\Local", &tree(3, false, 1, false), false, 10.0), 0);
    }

    #[test]
    fn orphan_scoring() {
        assert_eq!(score("Program Files (x86)", &tree(5, false, 2, true), true, 400.0), 100);
        assert_eq!(score("AppData\\Roaming", &tree(5, false, 2, false), true, 5.0), 5);
        assert_eq!(score("ProgramData", &tree(5, false, 0, false), true, 200.0), 70);
    }

    #[test]
    fn score_notes_add_up() {
        let (c, notes) = score_detail("Program Files", &tree(5, false, 2, true), true, 400.0);
        assert_eq!(c, 100);
        assert!(notes.len() >= 4);
        assert!(notes.last().unwrap().starts_with("score.total"));
        let (c, notes) = score_detail("AppData\\Local", &tree(5, false, 2, false), true, 5.0);
        assert_eq!(c, 5);
        assert!(notes.iter().any(|n| n.starts_with("score.age_recent")));
    }

    #[test]
    fn scope_matches_kinds() {
        assert!(Scope::only("system").matches(Kind::Shortcut));
        assert!(!Scope::only("folders").matches(Kind::Registry));
        assert!(Scope::ALL.matches(Kind::Temp));
    }

    #[test]
    fn analyze_real_tree() {
        let dir = std::env::temp_dir().join(format!("gfx_scan_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.log"), b"1234").unwrap();
        std::fs::write(dir.join("sub").join("b.tmp"), b"12").unwrap();
        let cancel = AtomicBool::new(false);
        let t = analyze_tree(dir.to_str().unwrap(), &cancel);
        assert_eq!((t.files, t.size, t.junk_only), (2, 6, true));
        std::fs::write(dir.join("sub").join("unins000.exe"), b"x").unwrap();
        std::fs::write(dir.join("app.exe"), b"x").unwrap();
        let t = analyze_tree(dir.to_str().unwrap(), &cancel);
        assert!(!t.junk_only && t.has_unins && t.execs == 2 && t.exe.ends_with("app.exe"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
