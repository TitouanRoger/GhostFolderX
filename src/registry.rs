use crate::i18n::rs;
use crate::reg::{self, Hive};
use crate::util::{basename, dirname, exe_from_cmd, expand_vars, is_abs, norm, norm_trim, normcase};
use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

pub const UNINSTALL_PATHS: [(Hive, &str); 3] = [
    (Hive::Hklm, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
    (Hive::Hklm, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
    (Hive::Hkcu, r"Software\Microsoft\Windows\CurrentVersion\Uninstall"),
];
pub const APP_PATHS: (Hive, &str) = (Hive::Hklm, r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths");

const GENERIC_KEYS: &[&str] = &[
    "classes", "policies", "clients", "registeredapplications", "wow6432node", "microsoft",
    "windows", "odbc", "partner", "setup", "system", "software", "javasoft", "mozillaplugins",
    "khronos", "vendor", "default",
];

pub struct UninstallEntry {
    pub key: String,
    pub display: String,
    pub publisher: String,
    pub location: String,
    pub icon: String,
    pub uninstall: String,
    pub system: bool,
    pub parent: bool,
}

pub fn iter_uninstall_entries() -> Vec<UninstallEntry> {
    let mut out = Vec::new();
    for (hive, sub) in UNINSTALL_PATHS {
        for name in reg::subkeys(hive, sub) {
            let path = format!("{sub}\\{name}");
            let s = |v: &str| reg::get_string(hive, &path, v).unwrap_or_default();
            out.push(UninstallEntry {
                key: format!("{}\\{path}", hive.name()),
                display: s("DisplayName"),
                publisher: s("Publisher"),
                location: s("InstallLocation").trim_matches('"').to_string(),
                icon: exe_from_cmd(&s("DisplayIcon")),
                uninstall: s("UninstallString"),
                system: reg::get_dword(hive, &path, "SystemComponent") == Some(1),
                parent: !s("ParentKeyName").is_empty(),
            });
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct Program {
    pub display: String,
    pub publisher: String,
    pub uninstall: String,
}

pub fn filter_programs(entries: Vec<UninstallEntry>) -> Vec<Program> {
    let mut seen = HashSet::new();
    let mut out: Vec<Program> = entries
        .into_iter()
        .filter(|e| !e.display.trim().is_empty() && !e.uninstall.trim().is_empty() && !e.system && !e.parent)
        .filter(|e| seen.insert((e.display.to_lowercase(), e.publisher.to_lowercase())))
        .map(|e| Program { display: e.display.trim().to_string(), publisher: e.publisher.trim().to_string(), uninstall: e.uninstall.trim().to_string() })
        .collect();
    out.sort_by_key(|p| p.display.to_lowercase());
    out
}

pub fn installed_programs() -> Vec<Program> {
    filter_programs(iter_uninstall_entries())
}

#[derive(Default)]
pub struct InstalledPrograms {
    pub names: HashSet<String>,
    pub locations: HashSet<String>,
}

impl InstalledPrograms {
    pub fn load() -> Self {
        let mut me = InstalledPrograms::default();
        for e in iter_uninstall_entries() {
            for v in [&e.display, &e.publisher] {
                me.add_name(v, 3);
            }
            let unin_dir = dirname(&exe_from_cmd(&e.uninstall)).to_string();
            for p in [e.location.clone(), dirname(&e.icon).to_string(), unin_dir] {
                if !p.is_empty() && is_abs(&p) {
                    me.locations.insert(norm_trim(&p));
                    me.add_name(basename(p.trim_end_matches(['\\', '/'])), 3);
                }
            }
        }
        me.load_processes();
        me.load_appx();
        me.load_services();
        me.load_vendor_keys();
        me
    }

    fn add_name(&mut self, raw: &str, min_len: usize) {
        let n = norm(raw);
        if n.len() >= min_len {
            self.names.insert(n);
        }
    }

    fn load_processes(&mut self) {
        let mut sys = sysinfo::System::new();
        sys.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            sysinfo::ProcessRefreshKind::new().with_exe(sysinfo::UpdateKind::Always),
        );
        for p in sys.processes().values() {
            if let Some(exe) = p.exe() {
                self.locations.insert(normcase(dirname(&exe.display().to_string())));
            }
        }
    }

    fn load_appx(&mut self) {
        let cmd = "Get-AppxPackage -AllUsers | Select-Object Name,PackageFamilyName,InstallLocation | ConvertTo-Json -Compress";
        for pkg in crate::system_scan::ps_json(cmd, Duration::from_secs(60)) {
            let name = pkg.get("Name").and_then(|v| v.as_str()).unwrap_or("");
            let family = pkg.get("PackageFamilyName").and_then(|v| v.as_str()).unwrap_or("");
            for token in [name, family].into_iter().chain(name.split('.')) {
                self.add_name(token, 4);
            }
            if let Some(loc) = pkg.get("InstallLocation").and_then(|v| v.as_str()) {
                if !loc.is_empty() {
                    self.locations.insert(norm_trim(loc));
                }
            }
        }
    }

    fn load_services(&mut self) {
        const BASE: &str = r"SYSTEM\CurrentControlSet\Services";
        for svc in reg::subkeys(Hive::Hklm, BASE) {
            let path = format!("{BASE}\\{svc}");
            let Some(kind) = reg::get_dword(Hive::Hklm, &path, "Type") else { continue };
            if kind & 0x30 == 0 {
                continue;
            }
            if let Some(img) = reg::get_string(Hive::Hklm, &path, "ImagePath") {
                let exe = exe_from_cmd(&expand_vars(&img));
                if !exe.is_empty() {
                    self.locations.insert(normcase(dirname(&exe)));
                }
            }
            if let Some(d) = reg::get_string(Hive::Hklm, &path, "DisplayName") {
                if !d.starts_with('@') {
                    self.add_name(&d, 4);
                }
            }
        }
    }

    fn load_vendor_keys(&mut self) {
        for (hive, sub) in [
            (Hive::Hklm, r"SOFTWARE"),
            (Hive::Hklm, r"SOFTWARE\WOW6432Node"),
            (Hive::Hkcu, r"Software"),
        ] {
            for k in reg::subkeys(hive, sub) {
                let n = norm(&k);
                if n.len() >= 4 && !GENERIC_KEYS.contains(&n.as_str()) {
                    self.names.insert(n);
                }
            }
        }
    }

    pub fn is_known_name(&self, text: &str) -> bool {
        let n = norm(text);
        n.len() >= 4
            && self.names.iter().any(|k| *k == n || (k.len() >= 4 && (k.contains(&n) || n.contains(k.as_str()))))
    }

    pub fn is_known(&self, folder: &str) -> bool {
        let f = norm_trim(folder);
        let prefix = format!("{f}\\");
        for loc in &self.locations {
            if *loc == f || loc.starts_with(&prefix) || f.starts_with(&format!("{loc}\\")) {
                return true;
            }
        }
        let n = norm(basename(&f));
        if n.is_empty() {
            return true;
        }
        self.names
            .iter()
            .any(|k| *k == n || (n.len() >= 4 && k.contains(&n)) || (k.len() >= 4 && n.contains(k.as_str())))
    }
}

pub fn find_orphan_registry_entries() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for e in iter_uninstall_entries() {
        if e.system || e.parent || e.display.is_empty() {
            continue;
        }
        let (loc, unin) = (&e.location, exe_from_cmd(&e.uninstall));
        if !loc.is_empty() && is_abs(loc) && !Path::new(loc).exists() {
            out.push((e.key.clone(), rs("reason.install_location_missing", &[loc])));
        } else if loc.is_empty()
            && !unin.is_empty()
            && is_abs(&unin)
            && !Path::new(&unin).exists()
            && !unin.to_lowercase().contains("msiexec")
        {
            out.push((e.key.clone(), rs("reason.uninstaller_missing", &[&unin])));
        }
    }
    let (hive, sub) = APP_PATHS;
    for name in reg::subkeys(hive, sub) {
        let exe = reg::get_string(hive, &format!("{sub}\\{name}"), "").unwrap_or_default();
        let exe = exe.trim().trim_matches('"').to_string();
        if !exe.is_empty() && is_abs(&exe) && !Path::new(&exe).exists() {
            out.push((format!("{}\\{sub}\\{name}", hive.name()), rs("reason.exe_missing", &[&exe])));
        }
    }
    out
}

pub fn find_orphan_associations() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (hive, sub) in [
        (Hive::Hkcu, r"Software\Classes\Applications"),
        (Hive::Hklm, r"SOFTWARE\Classes\Applications"),
    ] {
        for name in reg::subkeys(hive, sub) {
            let Some(cmd) = reg::get_string(hive, &format!("{sub}\\{name}\\shell\\open\\command"), "") else {
                continue;
            };
            let exe = expand_vars(&exe_from_cmd(&cmd));
            if !exe.is_empty() && is_abs(&exe) && !Path::new(&exe).exists() {
                out.push((
                    format!("{}\\{sub}\\{name}", hive.name()),
                    rs("reason.assoc_exe_missing", &[&exe]),
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index(names: &[&str], locs: &[&str]) -> InstalledPrograms {
        InstalledPrograms {
            names: names.iter().map(|s| norm(s)).collect(),
            locations: locs.iter().map(|s| norm_trim(s)).collect(),
        }
    }

    #[test]
    fn known_by_name_or_location() {
        let p = index(&["Mozilla Firefox", "Notepad++"], &["C:\\Tools\\Alive"]);
        assert!(p.is_known("C:\\Program Files\\Mozilla Firefox"));
        assert!(p.is_known("C:\\Tools\\Alive\\sub"));
        assert!(p.is_known("C:\\Tools"));
        assert!(!p.is_known("C:\\Program Files\\GhostApp2000"));
    }

    #[test]
    fn known_name_matching() {
        let p = index(&["Adobe Systems"], &[]);
        assert!(p.is_known_name("Adobe"));
        assert!(!p.is_known_name("ab"));
        assert!(!p.is_known_name("Totally Different"));
    }
}
