use crate::util::norm_trim;
use std::collections::HashSet;
use std::sync::OnceLock;

const PROTECTED: &[&str] = &[
    "windows", "windows nt", "windows defender", "windows mail", "windows media player",
    "windows photo viewer", "windows portable devices", "windows security",
    "windows sidebar", "windowspowershell", "windowsapps", "modifiablewindowsapps",
    "microsoft", "microsoft shared", "microsoft.net", "common files", "internet explorer",
    "system32", "syswow64", "drivers", "driverstore", "winsxs", "packages", "programs",
    "temp", "uninstall information", "installshield installation information",
    "package cache", "reference assemblies", "dotnet", "msbuild", "appdata", "desktop",
    "connecteddevicesplatform", "comms", "d3dscache", "esent", "ssh", "winget",
    "usoprivate", "usoshared", "nvidia corporation", "nvidia", "intel", "amd", "realtek",
    "$recycle.bin", "system volume information", "recovery", "boot",
];
const PROTECTED_PREFIXES: [&str; 2] = ["microsoft", "windows"];
const HARD_COMPONENTS: &[&str] = &[
    "windows", "system32", "syswow64", "winsxs", "drivers", "driverstore", "windowsapps",
    "$recycle.bin", "system volume information",
];

fn names() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| PROTECTED.iter().copied().collect())
}

fn protected_roots() -> HashSet<String> {
    let mut out = HashSet::new();
    for k in [
        "SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramW6432",
        "LOCALAPPDATA", "APPDATA", "ProgramData", "USERPROFILE", "SystemDrive",
    ] {
        if let Ok(v) = std::env::var(k) {
            if !v.is_empty() {
                out.insert(norm_trim(&if k == "SystemDrive" { format!("{v}\\") } else { v }));
            }
        }
    }
    out
}

fn drive_of(p: &str) -> String {
    let b = p.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        return p[..2].to_string();
    }
    if let Some(rest) = p.strip_prefix("\\\\") {
        let mut it = rest.splitn(3, '\\');
        if let (Some(h), Some(s)) = (it.next(), it.next()) {
            return format!("\\\\{h}\\{s}");
        }
    }
    String::new()
}

pub fn is_protected(path: &str) -> bool {
    let p = norm_trim(path);
    if protected_roots().contains(&p) {
        return true;
    }
    let drive = drive_of(&p);
    if drive.is_empty() || p == norm_trim(&format!("{drive}\\")) {
        return true;
    }
    if let Ok(win) = std::env::var("SystemRoot") {
        let w = norm_trim(&win);
        if p == w || p.starts_with(&format!("{w}\\")) {
            return true;
        }
    }
    let parts: Vec<&str> = p.split('\\').filter(|x| !x.is_empty()).collect();
    if parts.iter().any(|x| HARD_COMPONENTS.contains(x)) {
        return true;
    }
    match parts.last() {
        Some(leaf) => names().contains(leaf) || PROTECTED_PREFIXES.iter().any(|pre| leaf.starts_with(pre)),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protects_system_and_roots() {
        assert!(is_protected("C:\\"));
        assert!(is_protected("C:\\Windows\\System32\\drivers"));
        assert!(is_protected("D:\\Program Files\\Microsoft Office"));
        assert!(is_protected("C:\\Program Files\\WindowsApps\\Foo"));
        assert!(is_protected("relative\\path"));
        assert!(is_protected("C:\\Program Files\\NVIDIA Corporation"));
    }

    #[test]
    fn allows_ordinary_folders() {
        assert!(!is_protected("D:\\Program Files\\SuperApp"));
        assert!(!is_protected("C:\\Users\\Bob\\AppData\\Roaming\\OldTool"));
    }
}
