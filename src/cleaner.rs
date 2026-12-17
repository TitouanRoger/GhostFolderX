use crate::i18n::{tr, trf};
use crate::models::*;
use crate::platform::{self, ps_quote};
use crate::reg::{self, Hive};
use crate::settings;
use crate::util::{self, basename, norm_trim, normcase};
use crate::whitelist::is_protected;
use chrono::{Local, NaiveDateTime};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub fn quarantine_root() -> PathBuf {
    settings::data_dir().join("Quarantine")
}

pub fn log_dir() -> PathBuf {
    settings::data_dir().join("Logs")
}

#[derive(Serialize, Clone, Debug)]
pub struct LogEntry {
    pub time: String,
    pub action: String,
    pub path: String,
    pub status: String,
    pub size: u64,
    pub detail: String,
}

#[derive(Default)]
pub struct OperationLog {
    pub entries: Vec<LogEntry>,
}

impl OperationLog {
    pub fn add(&mut self, action: &str, path: &str, status: &str, size: u64, detail: impl Into<String>) {
        self.entries.push(LogEntry {
            time: Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
            action: action.into(),
            path: path.into(),
            status: status.into(),
            size,
            detail: detail.into(),
        });
    }

    pub fn export(&self, file: &str) -> std::io::Result<()> {
        if file.to_lowercase().ends_with(".json") {
            let txt = serde_json::to_string_pretty(&self.entries).unwrap_or_default();
            fs::write(file, txt)
        } else {
            let mut out = String::new();
            for e in &self.entries {
                out.push_str(&format!(
                    "[{}] {:<8} {:<10} {} ({} o) {}\n",
                    e.time, e.status, e.action, e.path, e.size, e.detail
                ));
            }
            fs::write(file, out)
        }
    }

    pub fn autosave(&self) -> String {
        let _ = fs::create_dir_all(log_dir());
        let f = log_dir().join(format!("clean_{}.json", Local::now().format("%Y%m%d_%H%M%S")));
        let f = f.display().to_string();
        let _ = self.export(&f);
        f
    }
}

#[derive(Clone, Debug)]
pub struct Locker {
    pub pid: u32,
    pub name: String,
}

fn is_system_exe(exe: &str) -> bool {
    if exe.is_empty() {
        return true;
    }
    let win = normcase(&std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()));
    normcase(exe).starts_with(&format!("{win}\\"))
}

pub fn find_locking_processes(folder: &str) -> Vec<Locker> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let base = format!("{}\\", norm_trim(folder));
    let me = std::process::id();
    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::new().with_exe(UpdateKind::Always).with_cwd(UpdateKind::Always),
    );
    let mut found = Vec::new();
    for (pid, p) in sys.processes() {
        let pid = pid.as_u32();
        let exe = p.exe().map(|e| e.display().to_string()).unwrap_or_default();
        if pid == 0 || pid == 4 || pid == me || is_system_exe(&exe) {
            continue;
        }
        let cwd = p.cwd().map(|c| format!("{}\\", normcase(&c.display().to_string()))).unwrap_or_default();
        let hit = normcase(&exe).starts_with(&base)
            || (!cwd.is_empty() && cwd.starts_with(&base))
            || platform::module_paths(pid).iter().any(|m| normcase(m).starts_with(&base));
        if hit {
            found.push(Locker { pid, name: p.name().to_string_lossy().to_string() });
        }
    }
    for (pid, name) in platform::open_file_holders(folder) {
        if pid == 0 || pid == 4 || pid == me || found.iter().any(|l| l.pid == pid) {
            continue;
        }
        let exe = sys
            .process(sysinfo::Pid::from_u32(pid))
            .and_then(|p| p.exe().map(|e| e.display().to_string()))
            .unwrap_or_default();
        if is_system_exe(&exe) {
            continue;
        }
        found.push(Locker { pid, name });
    }
    found
}

pub fn terminate_processes(procs: &[Locker]) {
    use sysinfo::{Pid, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::All, true);
    for l in procs {
        if let Some(p) = sys.process(Pid::from_u32(l.pid)) {
            p.kill();
        }
    }
    for _ in 0..30 {
        sys.refresh_processes(ProcessesToUpdate::All, true);
        if procs.iter().all(|l| sys.process(Pid::from_u32(l.pid)).is_none()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn clear_readonly(p: &Path) {
    if let Ok(md) = fs::symlink_metadata(p) {
        let mut perms = md.permissions();
        if perms.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_readonly(false);
            let _ = fs::set_permissions(p, perms);
        }
    }
}

pub fn force_rmtree(path: &Path) -> std::io::Result<()> {
    if fs::symlink_metadata(path).is_ok_and(|m| !m.is_dir()) {
        clear_readonly(path);
        return fs::remove_file(path);
    }
    match fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(_) => {
            for p in util::walk_bottom_up(path) {
                clear_readonly(&p);
            }
            clear_readonly(path);
            fs::remove_dir_all(path)
        }
    }
}

fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for e in fs::read_dir(src)? {
        let e = e?;
        let (from, to) = (e.path(), dst.join(e.file_name()));
        if e.file_type()?.is_dir() {
            copy_dir(&from, &to)?;
        } else {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

pub fn move_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(e) if e.raw_os_error() == Some(17) || e.kind() == std::io::ErrorKind::CrossesDevices => {
            if src.is_file() {
                fs::copy(src, dst)?;
                return force_rmtree(src);
            }
            copy_dir(src, dst)?;
            if let Err(e) = force_rmtree(src) {
                let _ = force_rmtree(dst);
                return Err(e);
            }
            Ok(())
        }
        Err(e) => Err(e),
    }
}

pub fn create_restore_point(name: &str) -> (bool, String) {
    let ps = format!("Checkpoint-Computer -Description \"{name}\" -RestorePointType MODIFY_SETTINGS");
    match platform::run_powershell(&ps, None) {
        Some(o) => (o.ok, if o.stderr.trim().is_empty() { o.stdout.trim().to_string() } else { o.stderr.trim().to_string() }),
        None => (false, "PowerShell indisponible".into()),
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct ManifestEntry {
    #[serde(rename = "type")]
    kind: String,
    original: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stored: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    data: Option<Value>,
}

fn run_cmd(program: &str, args: &[&str]) -> (bool, String) {
    match platform::hidden_command(program).args(args).output() {
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
            (o.status.success(), err)
        }
        Err(e) => (false, e.to_string()),
    }
}

fn ps(cmd: &str) -> (bool, String) {
    match platform::run_powershell(cmd, None) {
        Some(o) => (o.ok, if o.stderr.trim().is_empty() { o.stdout.trim().to_string() } else { o.stderr.trim().to_string() }),
        None => (false, "PowerShell indisponible".into()),
    }
}

pub struct Cleaner<'a> {
    log: &'a std::sync::Mutex<OperationLog>,
    pub quarantine: bool,
    pub kill: bool,
    fw_backup: Option<String>,
    batch_dir: PathBuf,
    manifest: Vec<ManifestEntry>,
    counter: u32,
}

impl<'a> Cleaner<'a> {
    pub fn new(log: &'a std::sync::Mutex<OperationLog>, quarantine: bool, kill: bool) -> Self {
        let batch = Local::now().format("%Y%m%d_%H%M%S").to_string();
        Cleaner {
            log,
            quarantine,
            kill,
            fw_backup: None,
            batch_dir: quarantine_root().join(batch),
            manifest: Vec::new(),
            counter: 0,
        }
    }

    fn log(&self, action: &str, path: &str, status: &str, size: u64, detail: impl Into<String>) {
        if let Ok(mut l) = self.log.lock() {
            l.add(action, path, status, size, detail);
        }
    }

    fn save_manifest(&self) {
        if !self.manifest.is_empty() {
            let _ = fs::create_dir_all(&self.batch_dir);
            if let Ok(t) = serde_json::to_string_pretty(&self.manifest) {
                let _ = fs::write(self.batch_dir.join("manifest.json"), t);
            }
        }
    }

    pub fn batch_name(&self) -> Option<String> {
        if self.manifest.is_empty() {
            return None;
        }
        self.batch_dir.file_name().map(|n| n.to_string_lossy().to_string())
    }

    pub fn finish(&self) -> String {
        self.save_manifest();
        self.log.lock().map(|l| l.autosave()).unwrap_or_default()
    }

    fn remove_folder(&mut self, path: &str) -> std::io::Result<String> {
        if self.quarantine {
            self.counter += 1;
            let dest = self.batch_dir.join(format!("{:05}_{}", self.counter, basename(path)));
            fs::create_dir_all(&self.batch_dir)?;
            move_dir(Path::new(path), &dest)?;
            self.manifest.push(ManifestEntry {
                kind: Kind::Folder.as_str().into(),
                original: path.into(),
                stored: Some(dest.display().to_string()),
                data: None,
            });
            Ok(tr("log.quarantined"))
        } else {
            force_rmtree(Path::new(path))?;
            Ok(tr("log.deleted"))
        }
    }

    pub fn clean_folder(&mut self, item: &GhostItem) -> bool {
        let path = item.path.as_str();
        if is_protected(path) {
            self.log("delete", path, "REFUSED", item.size, tr("log.protected"));
            return false;
        }
        if !Path::new(path).exists() {
            self.log("delete", path, "SKIPPED", 0, tr("log.already_absent"));
            return true;
        }
        let mut last_err = String::new();
        for _ in 0..3 {
            match self.remove_folder(path) {
                Ok(how) => {
                    self.log("delete", path, "OK", item.size, how);
                    return true;
                }
                Err(e) => {
                    last_err = e.to_string();
                    let procs = find_locking_processes(path);
                    if !procs.is_empty() && self.kill {
                        let names = procs.iter().map(|p| format!("{}[{}]", p.name, p.pid)).collect::<Vec<_>>().join(", ");
                        terminate_processes(&procs);
                        self.log("kill", path, "OK", 0, names);
                        std::thread::sleep(Duration::from_millis(500));
                        continue;
                    }
                    if !procs.is_empty() {
                        let names = procs.iter().map(|p| p.name.clone()).collect::<Vec<_>>().join(", ");
                        last_err.push_str(&format!(" | {}", trf("log.blocked_by", &[&names])));
                    }
                    break;
                }
            }
        }
        platform::schedule_delete_on_reboot(path);
        if cfg!(windows) {
            self.log("delete", path, "PENDING", item.size, trf("log.pending_reboot", &[&last_err]));
            true
        } else {
            self.log("delete", path, "FAILED", item.size, last_err);
            false
        }
    }

    fn shortcut_dirs() -> Vec<String> {
        let mut v = Vec::new();
        for (var, rel) in [
            ("APPDATA", "Microsoft\\Windows\\Start Menu"),
            ("ProgramData", "Microsoft\\Windows\\Start Menu"),
            ("USERPROFILE", "Desktop"),
            ("PUBLIC", "Desktop"),
            ("OneDrive", "Desktop"),
        ] {
            if let Ok(b) = std::env::var(var) {
                if !b.is_empty() {
                    v.push(format!("{}\\", norm_trim(&format!("{b}\\{rel}"))));
                }
            }
        }
        v
    }

    pub fn clean_shortcut(&mut self, item: &GhostItem) -> bool {
        let path = item.path.as_str();
        let n = normcase(path);
        let allowed = n.ends_with(".lnk") && Self::shortcut_dirs().iter().any(|d| n.starts_with(d));
        if !allowed {
            self.log("delete", path, "REFUSED", 0, tr("log.protected"));
            return false;
        }
        if !Path::new(path).exists() {
            self.log("delete", path, "SKIPPED", 0, tr("log.already_absent"));
            return true;
        }
        match self.remove_folder(path) {
            Ok(how) => {
                self.log("delete", path, "OK", 0, how);
                true
            }
            Err(e) => {
                self.log("delete", path, "FAILED", 0, e.to_string());
                false
            }
        }
    }

    pub fn clean_registry(&mut self, item: &GhostItem) -> bool {
        let key = item.path.as_str();
        let _ = fs::create_dir_all(&self.batch_dir);
        self.counter += 1;
        let bak = self.batch_dir.join(format!("{:05}.reg", self.counter)).display().to_string();
        let (ok, _) = run_cmd("reg", &["export", key, &bak, "/y"]);
        if !ok {
            self.log("reg-delete", key, "FAILED", 0, tr("log.reg_backup_failed"));
            return false;
        }
        let (ok, err) = run_cmd("reg", &["delete", key, "/f"]);
        if ok {
            self.manifest.push(ManifestEntry {
                kind: Kind::Registry.as_str().into(),
                original: key.into(),
                stored: Some(bak),
                data: None,
            });
        }
        self.log("reg-delete", key, if ok { "OK" } else { "FAILED" }, 0, err);
        ok
    }

    pub fn clean_startup(&mut self, item: &GhostItem) -> bool {
        let e = &item.extra;
        match reg::delete_value(Hive::from_name(&e.hive), &e.sub, &e.name) {
            Ok(()) => {
                self.manifest.push(ManifestEntry {
                    kind: Kind::Startup.as_str().into(),
                    original: item.path.clone(),
                    stored: None,
                    data: Some(json!({"hive": e.hive, "sub": e.sub, "name": e.name, "data": e.data, "type": e.vtype})),
                });
                self.log("startup-del", &item.path, "OK", 0, e.data.clone());
                true
            }
            Err(err) => {
                self.log("startup-del", &item.path, "FAILED", 0, err.to_string());
                false
            }
        }
    }

    pub fn clean_task(&mut self, item: &GhostItem) -> bool {
        let e = &item.extra;
        let (name, tpath) = (ps_quote(&e.task_name), ps_quote(&e.task_path));
        let _ = fs::create_dir_all(&self.batch_dir);
        self.counter += 1;
        let bak = self.batch_dir.join(format!("{:05}_task.xml", self.counter)).display().to_string();
        let (ok, msg) = ps(&format!(
            "Export-ScheduledTask -TaskName '{name}' -TaskPath '{tpath}' | Out-File -Encoding Unicode -FilePath '{}'",
            ps_quote(&bak)
        ));
        if !ok {
            self.log("task-del", &item.path, "FAILED", 0, trf("log.task_backup_failed", &[&msg]));
            return false;
        }
        let (ok, msg) = ps(&format!("Unregister-ScheduledTask -TaskName '{name}' -TaskPath '{tpath}' -Confirm:$false"));
        if ok {
            self.manifest.push(ManifestEntry {
                kind: Kind::Task.as_str().into(),
                original: item.path.clone(),
                stored: Some(bak),
                data: Some(json!({"task_path": e.task_path, "task_name": e.task_name})),
            });
        }
        self.log("task-del", &item.path, if ok { "OK" } else { "FAILED" }, 0, msg);
        ok
    }

    pub fn clean_driver(&mut self, item: &GhostItem) -> bool {
        let inf = item.extra.name.as_str();
        if !crate::system_scan::valid_oem_inf(inf) {
            self.log("driver-del", inf, "REFUSED", 0, tr("log.protected"));
            return false;
        }
        if crate::system_scan::referenced_infs().contains(&inf.to_ascii_lowercase()) {
            self.log("driver-del", inf, "REFUSED", 0, tr("log.driver_in_use"));
            return false;
        }
        self.counter += 1;
        let dir = self.batch_dir.join(format!("{:05}_driver", self.counter));
        let _ = fs::create_dir_all(&dir);
        let dir_s = dir.display().to_string();
        let (ok, _) = run_cmd("pnputil", &["/export-driver", inf, &dir_s]);
        if !ok {
            self.log("driver-del", inf, "FAILED", 0, tr("log.driver_export_failed"));
            return false;
        }
        let (ok, msg) = run_cmd("pnputil", &["/delete-driver", inf]);
        if ok {
            self.manifest.push(ManifestEntry {
                kind: Kind::Driver.as_str().into(),
                original: inf.into(),
                stored: Some(dir_s),
                data: None,
            });
        }
        self.log("driver-del", inf, if ok { "OK" } else { "FAILED" }, 0, msg);
        ok
    }

    pub fn clean_device(&mut self, item: &GhostItem) -> bool {
        let id = item.extra.name.as_str();
        if !crate::system_scan::valid_instance_id(id) {
            self.log("device-del", id, "REFUSED", 0, tr("log.protected"));
            return false;
        }
        let (ok, out) = ps(&format!("(Get-PnpDevice -InstanceId '{}' -ErrorAction SilentlyContinue).Present", ps_quote(id)));
        if ok && out.trim().eq_ignore_ascii_case("true") {
            self.log("device-del", id, "REFUSED", 0, tr("log.device_present"));
            return false;
        }
        let (ok, msg) = run_cmd("pnputil", &["/remove-device", id]);
        self.log("device-del", id, if ok { "OK" } else { "FAILED" }, 0, msg);
        ok
    }

    pub fn clean_service(&mut self, item: &GhostItem) -> bool {
        let name = item.extra.name.as_str();
        if !crate::system_scan::valid_service_name(name) {
            self.log("service-del", name, "REFUSED", 0, tr("log.protected"));
            return false;
        }
        let (ok, cmd) = ps(&format!(
            "(Get-CimInstance Win32_Service -Filter \"Name='{}'\").PathName",
            ps_quote(name)
        ));
        if !ok || cmd.trim().is_empty() {
            self.log("service-del", name, "SKIPPED", 0, tr("log.already_absent"));
            return true;
        }
        if crate::system_scan::service_missing(cmd.trim()).is_none() {
            self.log("service-del", name, "REFUSED", 0, tr("log.service_in_use"));
            return false;
        }
        let _ = fs::create_dir_all(&self.batch_dir);
        self.counter += 1;
        let bak = self.batch_dir.join(format!("{:05}_service.reg", self.counter)).display().to_string();
        let key = format!("HKLM\\SYSTEM\\CurrentControlSet\\Services\\{name}");
        let (ok, _) = run_cmd("reg", &["export", &key, &bak, "/y"]);
        if !ok {
            self.log("service-del", name, "FAILED", 0, tr("log.reg_backup_failed"));
            return false;
        }
        let (ok, msg) = run_cmd("sc", &["delete", name]);
        if ok {
            self.manifest.push(ManifestEntry {
                kind: Kind::Service.as_str().into(),
                original: name.into(),
                stored: Some(bak),
                data: None,
            });
        }
        self.log("service-del", name, if ok { "OK" } else { "FAILED" }, 0, msg);
        ok
    }

    pub fn clean_firewall(&mut self, item: &GhostItem) -> bool {
        if self.fw_backup.is_none() {
            let _ = fs::create_dir_all(&self.batch_dir);
            let f = self.batch_dir.join("firewall_backup.wfw").display().to_string();
            let _ = run_cmd("netsh", &["advfirewall", "export", &f]);
            self.manifest.push(ManifestEntry {
                kind: Kind::Firewall.as_str().into(),
                original: tr("log.fw_policy"),
                stored: Some(f.clone()),
                data: None,
            });
            self.fw_backup = Some(f);
        }
        let (ok, msg) = ps(&format!("Remove-NetFirewallRule -Name '{}'", ps_quote(&item.extra.rule_id)));
        self.log("fw-del", &item.path, if ok { "OK" } else { "FAILED" }, 0, msg);
        ok
    }

    pub fn clean_purge(&mut self, item: &GhostItem) -> bool {
        let path = item.path.as_str();
        let mut cutoff: Option<f64> = None;
        if item.kind == Kind::Temp {
            let tmp = std::env::var("TEMP").unwrap_or_else(|_| "?".into());
            if norm_trim(path) != norm_trim(&tmp) {
                self.log("purge", path, "REFUSED", 0, tr("log.temp_unexpected"));
                return false;
            }
            let days = if item.extra.days == 0 { 7 } else { item.extra.days };
            cutoff = Some(util::now_secs() - days as f64 * 86400.0);
        } else if is_protected(path) {
            self.log("purge", path, "REFUSED", 0, tr("log.protected"));
            return false;
        }
        let sweep = || -> u32 {
            let mut fails = 0;
            let Ok(rd) = fs::read_dir(path) else { return 1 };
            for e in rd.flatten() {
                let p = e.path();
                let res: std::io::Result<()> = (|| {
                    let md = e.metadata()?;
                    if let Some(c) = cutoff {
                        if util::systime_secs(md.modified()) >= c {
                            return Ok(());
                        }
                    }
                    let attrs = util::file_attributes(&md);
                    if md.is_dir() {
                        if attrs & util::ATTR_REPARSE != 0 {
                            fs::remove_dir(&p)
                        } else {
                            force_rmtree(&p)
                        }
                    } else {
                        clear_readonly(&p);
                        fs::remove_file(&p)
                    }
                })();
                if res.is_err() {
                    fails += 1;
                }
            }
            fails
        };
        let mut fails = sweep();
        if fails > 0 && self.kill {
            let procs = find_locking_processes(path);
            if !procs.is_empty() {
                terminate_processes(&procs);
                std::thread::sleep(Duration::from_millis(500));
                fails = sweep();
            }
        }
        let detail = if fails == 0 { String::new() } else { trf("log.locked_items", &[&fails.to_string()]) };
        self.log("purge", path, if fails == 0 { "OK" } else { "PARTIAL" }, item.size, detail);
        true
    }

    pub fn clean(&mut self, item: &GhostItem) -> bool {
        match item.kind {
            Kind::Folder => self.clean_folder(item),
            Kind::Registry => self.clean_registry(item),
            Kind::Startup => self.clean_startup(item),
            Kind::Task => self.clean_task(item),
            Kind::Firewall => self.clean_firewall(item),
            Kind::Shortcut => self.clean_shortcut(item),
            Kind::Service => self.clean_service(item),
            Kind::Driver => self.clean_driver(item),
            Kind::Device => self.clean_device(item),
            Kind::Cache | Kind::Temp => self.clean_purge(item),
        }
    }
}

pub fn list_batches() -> Vec<String> {
    let Ok(rd) = fs::read_dir(quarantine_root()) else { return Vec::new() };
    let mut v: Vec<String> = rd
        .flatten()
        .filter(|e| e.path().join("manifest.json").is_file())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    v.sort_by(|a, b| b.cmp(a));
    v
}

fn read_manifest(batch: &str) -> Vec<ManifestEntry> {
    fs::read_to_string(quarantine_root().join(batch).join("manifest.json"))
        .ok()
        .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}

pub fn batch_entries(batch: &str) -> Vec<(String, String)> {
    read_manifest(batch).into_iter().map(|e| (e.kind, e.original)).collect()
}

pub fn restore_batch(batch: &str, log: &std::sync::Mutex<OperationLog>) -> (usize, usize) {
    let entries = read_manifest(batch);
    let (mut ok, total) = (0, entries.len());
    let add = |action: &str, path: &str, status: &str, detail: String| {
        if let Ok(mut l) = log.lock() {
            l.add(action, path, status, 0, detail);
        }
    };
    for e in entries {
        let stored = e.stored.clone().unwrap_or_default();
        let res: Result<(), String> = (|| match e.kind.as_str() {
            "registry" | "service" => {
                let (ok, _) = run_cmd("reg", &["import", &stored]);
                if ok { Ok(()) } else { Err(tr("log.reg_import_failed")) }
            }
            "startup" => {
                let d = e.data.clone().unwrap_or(Value::Null);
                let g = |k: &str| d.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
                let vtype = d.get("type").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                reg::set_string(Hive::from_name(&g("hive")), &g("sub"), &g("name"), vtype, &g("data"))
                    .map_err(|x| x.to_string())
            }
            "task" => {
                let d = e.data.clone().unwrap_or(Value::Null);
                let g = |k: &str| ps_quote(d.get(k).and_then(|v| v.as_str()).unwrap_or(""));
                let cmd = format!(
                    "Register-ScheduledTask -Xml (Get-Content -Raw -Encoding Unicode '{}') -TaskName '{}' -TaskPath '{}' -Force",
                    ps_quote(&stored), g("task_name"), g("task_path")
                );
                let (ok, _) = ps(&cmd);
                if ok { Ok(()) } else { Err(tr("log.task_register_failed")) }
            }
            "driver" => {
                let pattern = format!("{stored}\\*.inf");
                let (ok, _) = run_cmd("pnputil", &["/add-driver", &pattern, "/install"]);
                if ok { Ok(()) } else { Err(tr("log.driver_restore_failed")) }
            }
            "firewall" => Err("SKIP".into()),
            _ => {
                if let Some(parent) = Path::new(&e.original).parent() {
                    let _ = fs::create_dir_all(parent);
                }
                move_dir(Path::new(&stored), Path::new(&e.original)).map_err(|x| x.to_string())
            }
        })();
        match res {
            Ok(()) => {
                add("restore", &e.original, "OK", String::new());
                ok += 1;
            }
            Err(m) if m == "SKIP" => add(
                "restore",
                &e.original,
                "SKIPPED",
                trf("log.fw_not_restored", &[&stored]),
            ),
            Err(m) => add("restore", &e.original, "FAILED", m),
        }
    }
    (ok, total)
}

pub fn purge_batch(batch: &str) {
    let _ = force_rmtree(&quarantine_root().join(batch));
}

pub struct BatchInfo {
    pub batch: String,
    pub count: usize,
    pub size: u64,
    pub date: NaiveDateTime,
}

pub fn batch_info(batch: &str) -> BatchInfo {
    let dir = quarantine_root().join(batch);
    let count = read_manifest(batch).len();
    let size = util::walk_bottom_up(&dir)
        .iter()
        .filter_map(|p| fs::symlink_metadata(p).ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum();
    let date = NaiveDateTime::parse_from_str(batch, "%Y%m%d_%H%M%S").unwrap_or_else(|_| Local::now().naive_local());
    BatchInfo { batch: batch.into(), count, size, date }
}

pub fn auto_purge(days: u32) -> usize {
    let mut n = 0;
    for b in list_batches() {
        if (Local::now().naive_local() - batch_info(&b).date).num_days() >= days as i64 {
            purge_batch(&b);
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("gfx_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn move_and_force_remove() {
        let base = tmp("move");
        let src = base.join("src");
        fs::create_dir_all(src.join("d")).unwrap();
        fs::write(src.join("d").join("f.txt"), "x").unwrap();
        let mut perms = fs::metadata(src.join("d").join("f.txt")).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(src.join("d").join("f.txt"), perms).unwrap();
        let dst = base.join("dst");
        move_dir(&src, &dst).unwrap();
        assert!(!src.exists() && dst.join("d").join("f.txt").exists());
        force_rmtree(&dst).unwrap();
        assert!(!dst.exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn files_can_be_moved_and_removed() {
        let base = tmp("filemove");
        let (src, dst) = (base.join("a.lnk"), base.join("b.lnk"));
        fs::write(&src, b"x").unwrap();
        move_dir(&src, &dst).unwrap();
        assert!(dst.is_file() && !src.exists());
        force_rmtree(&dst).unwrap();
        assert!(!dst.exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn shortcut_outside_known_folders_is_refused() {
        let log = Mutex::new(OperationLog::default());
        let base = tmp("lnk");
        let f = base.join("x.lnk");
        fs::write(&f, b"x").unwrap();
        let it = GhostItem::new(f.display().to_string(), Kind::Shortcut, ROOT_SHORTCUTS, vec![R_SHORTCUT.into()]);
        let mut c = Cleaner::new(&log, true, false);
        assert!(!c.clean(&it));
        assert!(f.exists());
        assert_eq!(c.batch_name(), None);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn log_text_and_json_export() {
        let mut l = OperationLog::default();
        l.add("delete", "C:\\x", "OK", 12, "quarantaine");
        let base = tmp("log");
        let (j, t) = (base.join("l.json"), base.join("l.txt"));
        l.export(j.to_str().unwrap()).unwrap();
        l.export(t.to_str().unwrap()).unwrap();
        assert!(fs::read_to_string(j).unwrap().contains("\"status\": \"OK\""));
        assert!(fs::read_to_string(t).unwrap().contains("C:\\x (12 o) quarantaine"));
        let _ = fs::remove_dir_all(&base);
    }
}
