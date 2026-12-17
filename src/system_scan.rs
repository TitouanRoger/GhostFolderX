use crate::i18n::rs;
use crate::models::*;
use crate::reg::{self, Hive};
use crate::util::{exe_from_cmd, expand_vars, is_abs};
use crate::whitelist::is_protected;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

pub const GROUP_SYS: &str = ROOT_SYSTEM;
pub const GROUP_CACHE: &str = ROOT_CACHE;

pub const RUN_KEYS: [(Hive, &str); 3] = [
    (Hive::Hklm, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run"),
    (Hive::Hklm, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run"),
    (Hive::Hkcu, r"Software\Microsoft\Windows\CurrentVersion\Run"),
];

pub fn ps_json(cmd: &str, timeout: Duration) -> Vec<serde_json::Value> {
    let Some(out) = crate::platform::run_powershell(cmd, Some(timeout)) else { return Vec::new() };
    let txt = out.stdout.trim();
    if txt.is_empty() {
        return Vec::new();
    }
    match serde_json::from_str::<serde_json::Value>(txt) {
        Ok(serde_json::Value::Array(a)) => a,
        Ok(v) => vec![v],
        Err(_) => Vec::new(),
    }
}

fn s<'a>(v: &'a serde_json::Value, k: &str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("")
}

pub fn missing(exe: &str) -> Option<String> {
    let exe = expand_vars(exe.trim().trim_matches('"'));
    if exe.is_empty() || !is_abs(&exe) {
        return None;
    }
    let low = exe.to_lowercase();
    let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| "c:\\windows".into()).to_lowercase();
    if low.contains("msiexec") || low.starts_with(&sysroot) {
        return None;
    }
    if Path::new(&exe).exists() { None } else { Some(exe) }
}

pub fn scan_startup() -> Vec<GhostItem> {
    let mut out = Vec::new();
    for (hive, sub) in RUN_KEYS {
        for v in reg::values(hive, sub) {
            let Some(data) = v.text.clone() else { continue };
            if let Some(miss) = missing(&exe_from_cmd(&expand_vars(&data))) {
                let mut it = GhostItem::new(
                    format!("{}\\{sub}::{}", hive.name(), v.name),
                    Kind::Startup,
                    GROUP_SYS,
                    vec![R_STARTUP.into(), rs("reason.target_missing", &[&miss])],
                );
                it.confidence = 85;
                it.checked = true;
                it.extra = Extra {
                    hive: hive.name().into(),
                    sub: sub.into(),
                    name: v.name.clone(),
                    data,
                    vtype: v.vtype,
                    ..Extra::default()
                };
                out.push(it);
            }
        }
    }
    out
}

const PS_TASKS: &str = r"Get-ScheduledTask | Where-Object {$_.TaskPath -notlike '\Microsoft\*'} | ForEach-Object { $t=$_; foreach($a in $t.Actions){ if($a.Execute){ [pscustomobject]@{TaskPath=$t.TaskPath;TaskName=$t.TaskName;Exe=$a.Execute} } } } | ConvertTo-Json -Compress";

pub fn scan_tasks() -> Vec<GhostItem> {
    let mut out = Vec::new();
    for t in ps_json(PS_TASKS, Duration::from_secs(90)) {
        if let Some(miss) = missing(s(&t, "Exe")) {
            let mut it = GhostItem::new(
                format!("{}{}", s(&t, "TaskPath"), s(&t, "TaskName")),
                Kind::Task,
                GROUP_SYS,
                vec![R_TASK.into(), rs("reason.target_missing", &[&miss])],
            );
            it.confidence = 80;
            it.checked = true;
            it.extra.task_path = s(&t, "TaskPath").into();
            it.extra.task_name = s(&t, "TaskName").into();
            out.push(it);
        }
    }
    out
}

const PS_FW: &str = r"Get-NetFirewallApplicationFilter | Where-Object { $_.Program -and $_.Program -notin @('Any','System') } | ForEach-Object { [pscustomobject]@{Id=$_.InstanceID;Program=$_.Program} } | ConvertTo-Json -Compress";

pub fn scan_firewall() -> Vec<GhostItem> {
    let mut out = Vec::new();
    for r in ps_json(PS_FW, Duration::from_secs(120)) {
        let prog = s(&r, "Program");
        if prog.starts_with('{') {
            continue;
        }
        if let Some(miss) = missing(prog) {
            let mut it = GhostItem::new(
                s(&r, "Id").to_string(),
                Kind::Firewall,
                GROUP_SYS,
                vec![R_FW.into(), rs("reason.program_missing", &[&miss])],
            );
            it.confidence = 75;
            it.checked = true;
            it.extra.rule_id = s(&r, "Id").into();
            out.push(it);
        }
    }
    out
}

const PS_SHORTCUTS: &str = r#"$sh=New-Object -ComObject WScript.Shell; $dirs=@([Environment]::GetFolderPath('Desktop'),[Environment]::GetFolderPath('CommonDesktopDirectory'),[Environment]::GetFolderPath('StartMenu'),[Environment]::GetFolderPath('CommonStartMenu')) | Where-Object { $_ }; Get-ChildItem -LiteralPath $dirs -Filter *.lnk -Recurse -File -ErrorAction SilentlyContinue | ForEach-Object { try { $t=$sh.CreateShortcut($_.FullName).TargetPath } catch { $t='' }; if($t){ [pscustomobject]@{Path=$_.FullName;Target=$t} } } | ConvertTo-Json -Compress"#;

pub fn scan_shortcuts() -> Vec<GhostItem> {
    let mut out = Vec::new();
    for r in ps_json(PS_SHORTCUTS, Duration::from_secs(90)) {
        let target = s(&r, "Target");
        let drive_ok = target.get(..3).is_some_and(|d| Path::new(d).exists());
        if !drive_ok {
            continue;
        }
        if let Some(miss) = missing(target) {
            let mut it = GhostItem::new(
                s(&r, "Path").to_string(),
                Kind::Shortcut,
                ROOT_SHORTCUTS,
                vec![R_SHORTCUT.into(), rs("reason.target_missing", &[&miss])],
            );
            it.confidence = 85;
            it.checked = true;
            out.push(it);
        }
    }
    out
}

const PS_SERVICES: &str = r"Get-CimInstance Win32_Service | Where-Object { $_.PathName } | ForEach-Object { [pscustomobject]@{Name=$_.Name;Display=$_.DisplayName;Path=$_.PathName} } | ConvertTo-Json -Compress";

pub fn service_exe_candidates(cmd: &str) -> Vec<String> {
    let cmd = cmd.trim();
    if let Some(rest) = cmd.strip_prefix('"') {
        return rest.find('"').map(|e| vec![rest[..e].to_string()]).unwrap_or_default();
    }
    let low = cmd.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = low[from..].find(".exe") {
        let end = from + i + 4;
        let boundary = low[end..].chars().next().map_or(true, |c| c == ' ' || c == '\t');
        if boundary {
            out.push(cmd[..end].to_string());
        }
        from = end;
    }
    out
}

pub fn service_missing(cmd: &str) -> Option<String> {
    let cands = service_exe_candidates(cmd);
    if cands.is_empty() {
        return None;
    }
    let mut first = None;
    for c in &cands {
        match missing(c) {
            None => return None,
            Some(m) => {
                first.get_or_insert(m);
            }
        }
    }
    first
}

pub fn valid_service_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 256
        && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '$' | '@' | ' '))
}

pub fn scan_services() -> Vec<GhostItem> {
    let mut out = Vec::new();
    for r in ps_json(PS_SERVICES, Duration::from_secs(60)) {
        let (name, cmd) = (s(&r, "Name"), s(&r, "Path"));
        if !valid_service_name(name) {
            continue;
        }
        if let Some(miss) = service_missing(cmd) {
            let mut it = GhostItem::new(name.to_string(), Kind::Service, GROUP_SYS, vec![R_SERVICE.into(), rs("reason.program_missing", &[&miss])]);
            it.confidence = 75;
            it.checked = false;
            it.publisher = s(&r, "Display").to_string();
            it.extra.name = name.to_string();
            it.extra.data = cmd.to_string();
            out.push(it);
        }
    }
    out
}

const PS_DRIVERS: &str = r"Get-WindowsDriver -Online | ForEach-Object { [pscustomobject]@{Driver=$_.Driver;Orig=$_.OriginalFileName;Provider=$_.ProviderName;Class=$_.ClassName} } | ConvertTo-Json -Compress";
const PS_PHANTOM: &str = r"Get-PnpDevice | Where-Object { -not $_.Present } | ForEach-Object { [pscustomobject]@{Id=$_.InstanceId;Name=$_.FriendlyName;Class=$_.Class} } | ConvertTo-Json -Compress";
const PHANTOM_CLASSES: &[&str] = &["USB", "WPD", "DiskDrive", "Bluetooth", "Net", "Monitor", "Image", "MEDIA", "HIDClass", "CDROM"];
const CLASS_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Class";

pub fn valid_oem_inf(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.strip_prefix("oem")
        .and_then(|r| r.strip_suffix(".inf"))
        .is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()))
}

pub fn valid_instance_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 300
        && id.chars().all(|c| c.is_alphanumeric() || matches!(c, '\\' | '&' | '_' | '-' | '.' | '{' | '}' | '#' | '@' | '(' | ')' | ' ' | ','))
}

pub fn referenced_infs() -> std::collections::HashSet<String> {
    let mut out = std::collections::HashSet::new();
    for g in reg::subkeys(Hive::Hklm, CLASS_KEY) {
        let gpath = format!("{CLASS_KEY}\\{g}");
        for n in reg::subkeys(Hive::Hklm, &gpath) {
            if let Some(v) = reg::get_string(Hive::Hklm, &format!("{gpath}\\{n}"), "InfPath") {
                out.insert(v.to_ascii_lowercase());
            }
        }
    }
    out
}

pub fn is_orphan_driver(inf: &str, referenced: &std::collections::HashSet<String>) -> bool {
    valid_oem_inf(inf) && !referenced.contains(&inf.to_ascii_lowercase())
}

pub fn scan_hardware() -> Vec<GhostItem> {
    let mut out = Vec::new();
    let referenced = referenced_infs();
    if !referenced.is_empty() {
        for r in ps_json(PS_DRIVERS, Duration::from_secs(120)) {
            let (inf, orig) = (s(&r, "Driver"), s(&r, "Orig"));
            if !is_orphan_driver(inf, &referenced) {
                continue;
            }
            let shown = if orig.is_empty() { inf.to_string() } else { orig.to_string() };
            let mut it = GhostItem::new(shown, Kind::Driver, GROUP_SYS, vec![R_DRIVER.into(), s(&r, "Class").to_string()]);
            it.confidence = 65;
            it.checked = false;
            it.publisher = s(&r, "Provider").to_string();
            it.extra.name = inf.to_string();
            out.push(it);
        }
    }
    for r in ps_json(PS_PHANTOM, Duration::from_secs(120)) {
        let (id, class) = (s(&r, "Id"), s(&r, "Class"));
        if !valid_instance_id(id) || !PHANTOM_CLASSES.iter().any(|c| c.eq_ignore_ascii_case(class)) {
            continue;
        }
        let name = if s(&r, "Name").is_empty() { id } else { s(&r, "Name") };
        let mut it = GhostItem::new(id.to_string(), Kind::Device, GROUP_SYS, vec![R_DEVICE.into(), class.to_string()]);
        it.confidence = 60;
        it.checked = false;
        it.publisher = name.to_string();
        it.extra.name = id.to_string();
        out.push(it);
    }
    out
}

const PS_UWP: &str = r"Get-AppxPackage -AllUsers | ForEach-Object { $_.PackageFamilyName } | ConvertTo-Json -Compress";

pub fn uwp_orphans(installed: &std::collections::HashSet<String>, dirs: &[String]) -> Vec<String> {
    if installed.len() < 5 {
        return Vec::new();
    }
    dirs.iter().filter(|d| !installed.contains(&d.to_lowercase())).cloned().collect()
}

fn split_camel(s: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = s.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if i > 0 && c.is_uppercase() && (chars[i - 1].is_lowercase() || chars[i - 1].is_ascii_digit()) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

pub fn uwp_display_name(dir: &str) -> String {
    let family = dir.split('_').next().unwrap_or(dir);
    let mut parts: Vec<&str> = family.split('.').filter(|p| !p.is_empty()).collect();
    let id_like = |p: &str| p.len() >= 8 && p.chars().all(|c| c.is_ascii_alphanumeric()) && p.chars().any(|c| c.is_ascii_digit()) && p.chars().any(|c| c.is_ascii_uppercase()) && !p.chars().any(|c| c.is_ascii_lowercase());
    if parts.len() > 1 && id_like(parts[0]) {
        parts.remove(0);
    }
    match parts.as_slice() {
        [] => dir.to_string(),
        [one] => split_camel(one),
        [first, .., last] => format!("{} / {}", split_camel(first), split_camel(last)),
    }
}

pub fn scan_uwp(cancel: &AtomicBool) -> Vec<GhostItem> {
    let mut out = Vec::new();
    let Ok(la) = std::env::var("LOCALAPPDATA") else { return out };
    let base = Path::new(&la).join("Packages");
    let Ok(rd) = std::fs::read_dir(&base) else { return out };
    let installed: std::collections::HashSet<String> =
        ps_json(PS_UWP, Duration::from_secs(60)).iter().filter_map(|v| v.as_str()).map(|s| s.to_lowercase()).collect();
    let dirs: Vec<String> = rd
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    for d in uwp_orphans(&installed, &dirs) {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        let p = base.join(&d).display().to_string();
        if is_protected(&p) {
            continue;
        }
        let t = crate::scanner::analyze_tree(&p, cancel);
        let mut it = GhostItem::new(p, Kind::Folder, ROOT_UWP, vec![R_UWP.into(), R_ORPHAN.into()]);
        it.size = t.size;
        it.last_modified = t.mtime;
        it.last_access = t.atime;
        it.files = t.files;
        it.publisher = uwp_display_name(&d);
        it.confidence = 80;
        it.checked = t.mtime > 0.0 && (crate::util::now_secs() - t.mtime) / 86400.0 > 30.0;
        out.push(it);
    }
    out
}

const CACHE_PATTERNS: &[&str] = &[
    r"Google\Chrome\User Data\*\Cache",
    r"Google\Chrome\User Data\*\Code Cache",
    r"Google\Chrome\User Data\*\GPUCache",
    r"Microsoft\Edge\User Data\*\Cache",
    r"Microsoft\Edge\User Data\*\Code Cache",
    r"Microsoft\Edge\User Data\*\GPUCache",
    r"BraveSoftware\Brave-Browser\User Data\*\Cache",
    r"BraveSoftware\Brave-Browser\User Data\*\Code Cache",
    r"Opera Software\Opera Stable\Cache",
    r"Mozilla\Firefox\Profiles\*\cache2",
    r"CrashDumps",
    r"pip\Cache",
    r"NuGet\v3-cache",
];

const ROAMING_CACHE_PATTERNS: &[&str] = &[
    r"discord\Cache",
    r"discord\Code Cache",
    r"discord\GPUCache",
    r"Slack\Cache",
    r"Slack\Code Cache",
    r"Code\Cache",
    r"Code\CachedData",
    r"Code\GPUCache",
];

pub fn scan_caches(cancel: &AtomicBool) -> Vec<GhostItem> {
    use std::sync::atomic::Ordering::Relaxed;
    let mut out = Vec::new();
    let Ok(la) = std::env::var("LOCALAPPDATA") else { return out };
    let mut bases: Vec<(String, &[&str])> = vec![(la.clone(), CACHE_PATTERNS)];
    if let Ok(ra) = std::env::var("APPDATA") {
        bases.push((ra, ROAMING_CACHE_PATTERNS));
    }
    let jobs: Vec<(String, String)> = bases
        .iter()
        .flat_map(|(b, pats)| {
            let esc = glob::Pattern::escape(b);
            pats.iter().map(move |p| (b.clone(), format!("{esc}\\{p}")))
        })
        .collect();
    for (root, full) in jobs {
        let Ok(paths) = glob::glob(&full) else { continue };
        for p in paths.flatten() {
            if cancel.load(Relaxed) {
                return out;
            }
            let ps = p.display().to_string();
            if p.is_dir() && !is_protected(&ps) {
                let t = crate::scanner::analyze_tree(&ps, cancel);
                if t.size > 0 {
                    let rel = ps.strip_prefix(&root).unwrap_or(&ps).trim_start_matches('\\');
                    let browser = rel.split('\\').next().unwrap_or("").to_string();
                    let mut it = GhostItem::new(ps.clone(), Kind::Cache, GROUP_CACHE, vec![R_CACHE.into(), browser]);
                    it.size = t.size;
                    it.last_modified = t.mtime;
                    it.last_access = t.atime;
                    it.files = t.files;
                    it.confidence = 95;
                    it.checked = true;
                    out.push(it);
                }
            }
        }
    }
    out
}

pub fn scan_temp(days: u64, cancel: &AtomicBool) -> Vec<GhostItem> {
    let Ok(tmp) = std::env::var("TEMP") else { return Vec::new() };
    if !Path::new(&tmp).is_dir() {
        return Vec::new();
    }
    let cutoff = crate::util::now_secs() - days as f64 * 86400.0;
    let (mut size, mut n) = (0u64, 0u64);
    let Ok(rd) = std::fs::read_dir(&tmp) else { return Vec::new() };
    for e in rd.flatten() {
        let Ok(md) = e.metadata() else { continue };
        if crate::util::systime_secs(md.modified()) < cutoff {
            n += 1;
            size += if md.is_dir() {
                crate::scanner::analyze_tree(&e.path().display().to_string(), cancel).size
            } else {
                md.len()
            };
        }
    }
    if n == 0 {
        return Vec::new();
    }
    let mut it = GhostItem::new(tmp, Kind::Temp, GROUP_CACHE, vec![R_TEMP.into(), rs("reason.temp_old", &[&n.to_string(), &days.to_string()])]);
    it.size = size;
    it.last_modified = cutoff;
    it.files = n;
    it.confidence = 95;
    it.checked = true;
    it.extra.days = days;
    vec![it]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_ignores_relative_and_system_targets() {
        assert_eq!(missing(""), None);
        assert_eq!(missing("notepad.exe"), None);
        assert_eq!(missing("C:\\Windows\\system32\\cmd.exe"), None);
        assert_eq!(missing("C:\\Windows\\system32\\msiexec.exe"), None);
    }

    #[test]
    fn service_command_lines() {
        assert_eq!(service_exe_candidates("\"C:\\A B\\svc.exe\" -k x"), vec!["C:\\A B\\svc.exe"]);
        assert_eq!(service_exe_candidates("C:\\Program Files\\Foo\\svc.exe /run"), vec!["C:\\Program Files\\Foo\\svc.exe"]);
        assert!(service_exe_candidates("\\SystemRoot\\system32\\drv.sys").is_empty());
        assert_eq!(service_missing("\\SystemRoot\\system32\\drv.sys"), None);
        assert!(service_missing("\"Z:\\no\\such\\svc.exe\"").is_some());
        assert_eq!(service_missing("C:\\Windows\\system32\\svchost.exe -k netsvcs"), None);
    }

    #[test]
    fn driver_and_device_names_are_validated() {
        assert!(valid_oem_inf("oem12.inf") && valid_oem_inf("OEM3.INF"));
        assert!(!valid_oem_inf("oem.inf") && !valid_oem_inf("netrtwlane.inf") && !valid_oem_inf("oem1.inf; x"));
        assert!(valid_instance_id("USB\\VID_046D&PID_C52B\\5&2A8B3F9&0&2"));
        assert!(!valid_instance_id("x'; Remove-Item *") && !valid_instance_id("a|b") && !valid_instance_id(""));
        let referenced: std::collections::HashSet<String> = ["oem5.inf".to_string()].into();
        assert!(!is_orphan_driver("OEM5.inf", &referenced));
        assert!(is_orphan_driver("oem6.inf", &referenced));
        assert!(!is_orphan_driver("evil.inf", &referenced));
    }

    #[test]
    fn service_names_are_validated() {
        assert!(valid_service_name("My Service_1"));
        assert!(!valid_service_name("a'; Remove-Item *"));
        assert!(!valid_service_name("x*"));
        assert!(!valid_service_name(""));
    }

    #[test]
    fn uwp_names_are_made_readable() {
        assert_eq!(uwp_display_name("king.com.CandyCrushSaga_kgqvnymyfvs32"), "King / Candy Crush Saga".replace("King", "king"));
        assert_eq!(uwp_display_name("4DF9E0F8.Netflix_mcm4njqhnhss8"), "Netflix");
        assert_eq!(uwp_display_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0"), "Spotify AB / Spotify Music");
        assert_eq!(uwp_display_name("XYZ_abc"), "XYZ");
    }

    #[test]
    fn uwp_orphans_need_a_sane_package_list() {
        let dirs = vec!["Foo_abc".to_string(), "Bar_def".to_string()];
        let few: std::collections::HashSet<String> = ["foo_abc".to_string()].into();
        assert!(uwp_orphans(&few, &dirs).is_empty());
        let many: std::collections::HashSet<String> = (0..6).map(|i| format!("p{i}_x")).chain(["foo_abc".to_string()]).collect();
        assert_eq!(uwp_orphans(&many, &dirs), vec!["Bar_def".to_string()]);
    }
}
