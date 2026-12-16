use crate::i18n::tr;
use crate::platform::{self, ps_quote};
use crate::reg::{self, Hive};
use crate::util::normcase;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const REPO: &str = "TitouanRoger/GhostFolderX";
pub const ASSET: &str = "GhostFolderX.exe";
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\GhostFolderX";

#[derive(Clone, Debug)]
pub struct Release {
    pub tag: String,
    pub url: String,
    pub sha_url: String,
    pub page: String,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let core = s.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u64>());
    let a = it.next()?.ok()?;
    let b = it.next().and_then(|x| x.ok()).unwrap_or(0);
    let c = it.next().and_then(|x| x.ok()).unwrap_or(0);
    Some((a, b, c))
}

pub fn is_newer(remote: &str, local: &str) -> bool {
    match (parse_version(remote), parse_version(local)) {
        (Some(r), Some(l)) => r > l,
        _ => false,
    }
}

fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("GhostFolderX/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::limited(20))
        .connect_timeout(Duration::from_secs(30))
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|_| tr("upd.err_network"))
}

fn asset_url(v: &serde_json::Value, name: &str) -> String {
    v.get("assets")
        .and_then(|a| a.as_array())
        .and_then(|a| a.iter().find(|x| x.get("name").and_then(|n| n.as_str()) == Some(name)))
        .and_then(|x| x.get("browser_download_url")?.as_str().map(String::from))
        .unwrap_or_default()
}

pub fn parse_release(v: &serde_json::Value) -> Option<Release> {
    Some(Release {
        tag: v.get("tag_name")?.as_str()?.to_string(),
        url: asset_url(v, ASSET),
        sha_url: asset_url(v, &format!("{ASSET}.sha256")),
        page: v.get("html_url")?.as_str()?.to_string(),
    })
}

pub fn check() -> Result<Option<Release>, String> {
    let r = client()?
        .get(format!("https://api.github.com/repos/{REPO}/releases/latest"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|_| tr("upd.err_network"))?;
    if !r.status().is_success() {
        return Err(format!("HTTP {}", r.status().as_u16()));
    }
    let v: serde_json::Value = r.json().map_err(|e| e.to_string())?;
    let rel = parse_release(&v).ok_or_else(|| tr("upd.err_network"))?;
    Ok(is_newer(&rel.tag, current_version()).then_some(rel))
}

fn temp_file() -> PathBuf {
    std::env::temp_dir().join("GhostFolderX-update.exe")
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(bytes))
}

pub fn download(rel: &Release) -> Result<PathBuf, String> {
    let http = client()?;
    let net = |_| tr("upd.err_network");
    let bytes = http.get(&rel.url).send().and_then(|r| r.error_for_status()).and_then(|r| r.bytes()).map_err(net)?;
    if bytes.len() < 1_000_000 || !bytes.starts_with(b"MZ") {
        return Err(tr("upd.err_invalid"));
    }
    if !rel.sha_url.is_empty() {
        let txt = http.get(&rel.sha_url).send().and_then(|r| r.error_for_status()).and_then(|r| r.text()).map_err(net)?;
        let expected = txt.split_whitespace().next().unwrap_or("").to_lowercase();
        if expected != sha256_hex(&bytes) {
            return Err(tr("upd.err_hash"));
        }
    }
    let dest = temp_file();
    std::fs::write(&dest, &bytes).map_err(|e| e.to_string())?;
    Ok(dest)
}

pub fn replace_at(exe: &Path, new_exe: &Path) -> Result<(), String> {
    let (new, old) = (exe.with_extension("new"), exe.with_extension("old"));
    std::fs::copy(new_exe, &new).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&old);
    if let Err(e) = std::fs::rename(exe, &old) {
        let _ = std::fs::remove_file(&new);
        return Err(e.to_string());
    }
    if let Err(e) = std::fs::rename(&new, exe) {
        let _ = std::fs::rename(&old, exe);
        return Err(e.to_string());
    }
    let _ = std::fs::remove_file(new_exe);
    Ok(())
}

pub fn replace(new_exe: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    replace_at(&exe, new_exe)
}

pub fn relaunch() -> bool {
    std::env::current_exe().ok().is_some_and(|exe| std::process::Command::new(exe).spawn().is_ok())
}

pub fn cleanup_old() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(exe.with_extension("old"));
    }
}

fn detached_powershell(script: &str) -> std::io::Result<()> {
    platform::hidden_command("powershell")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", script])
        .spawn()
        .map(|_| ())
}

pub fn install_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| "C:\\Users\\Public\\AppData\\Local".into());
    PathBuf::from(base).join("Programs").join("GhostFolderX")
}

fn start_menu_link() -> PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_default();
    PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs\GhostFolderX.lnk")
}

pub fn is_installed() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| normcase(&p.display().to_string())))
        .is_some_and(|p| p == normcase(&install_dir().display().to_string()))
}

pub fn installed_by_setup() -> bool {
    std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("unins000.exe"))).is_some_and(|p| p.is_file())
}

pub fn install() -> Result<PathBuf, String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = install_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let exe = dir.join(ASSET);
    if normcase(&me.display().to_string()) != normcase(&exe.display().to_string()) {
        std::fs::copy(&me, &exe).map_err(|e| e.to_string())?;
    }
    let (lnk, exe_s, dir_s) = (
        ps_quote(&start_menu_link().display().to_string()),
        ps_quote(&exe.display().to_string()),
        ps_quote(&dir.display().to_string()),
    );
    let cmd = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{lnk}'); $s.TargetPath='{exe_s}'; \
         $s.WorkingDirectory='{dir_s}'; $s.IconLocation='{exe_s}'; $s.Save()"
    );
    platform::run_powershell(&cmd, Some(Duration::from_secs(30)));
    let exe_str = exe.display().to_string();
    let entries = [
        ("DisplayName", "GhostFolderX".to_string()),
        ("DisplayVersion", current_version().to_string()),
        ("Publisher", "TitouanRoger".to_string()),
        ("InstallLocation", dir.display().to_string()),
        ("DisplayIcon", exe_str.clone()),
        ("UninstallString", format!("\"{exe_str}\" --uninstall")),
    ];
    for (name, data) in entries {
        reg::set_string(Hive::Hkcu, UNINSTALL_KEY, name, 1, &data).map_err(|e| e.to_string())?;
    }
    Ok(exe)
}

pub fn uninstall() -> Result<(), String> {
    let _ = std::fs::remove_file(start_menu_link());
    let _ = platform::hidden_command("reg").args(["delete", &format!("HKCU\\{UNINSTALL_KEY}"), "/f"]).output();
    crate::settings::set_autostart(false);
    let dir = install_dir();
    let d = ps_quote(&dir.display().to_string());
    let script = format!(
        "try{{Wait-Process -Id {} -Timeout 30 -ErrorAction SilentlyContinue}}catch{{}}; \
         for($i=0;$i -lt 20;$i++){{ try{{Remove-Item -LiteralPath '{d}' -Recurse -Force -ErrorAction Stop; break}}catch{{Start-Sleep -Milliseconds 500}} }}",
        std::process::id()
    );
    detached_powershell(&script).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_keeps_no_leftover_but_old() {
        let dir = std::env::temp_dir().join(format!("gfx_upd_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (exe, fresh) = (dir.join("app.exe"), dir.join("fresh.bin"));
        std::fs::write(&exe, b"old").unwrap();
        std::fs::write(&fresh, b"new").unwrap();
        replace_at(&exe, &fresh).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        assert_eq!(std::fs::read(dir.join("app.old")).unwrap(), b"old");
        assert!(!dir.join("app.new").exists() && !fresh.exists());
        let missing = replace_at(&exe, &dir.join("nope.bin"));
        assert!(missing.is_err() && std::fs::read(&exe).unwrap() == b"new");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn release_json_is_parsed() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"tag_name":"v1.0.1","html_url":"https://x/r","assets":[
            {"name":"GhostFolderX-Setup.exe","browser_download_url":"https://x/setup"},
            {"name":"GhostFolderX.exe","browser_download_url":"https://x/exe"},
            {"name":"GhostFolderX.exe.sha256","browser_download_url":"https://x/sha"}]}"#,
        )
        .unwrap();
        let r = parse_release(&v).unwrap();
        assert_eq!((r.tag.as_str(), r.url.as_str(), r.sha_url.as_str(), r.page.as_str()), ("v1.0.1", "https://x/exe", "https://x/sha", "https://x/r"));
        let none: serde_json::Value = serde_json::from_str(r#"{"tag_name":"v1.0.1","html_url":"p","assets":[]}"#).unwrap();
        assert_eq!(parse_release(&none).unwrap().url, "");
        assert!(parse_release(&serde_json::json!({})).is_none());
    }

    #[test]
    fn sha256_matches_known_value() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn versions() {
        assert_eq!(parse_version("v2.1.0"), Some((2, 1, 0)));
        assert_eq!(parse_version("2.0"), Some((2, 0, 0)));
        assert_eq!(parse_version("v2.1.3-beta.1"), Some((2, 1, 3)));
        assert_eq!(parse_version("abc"), None);
        assert!(is_newer("v2.1.0", "2.0.9"));
        assert!(is_newer("v10.0.0", "9.9.9"));
        assert!(!is_newer("v1.0.0", "2.0.0"));
        assert!(!is_newer("nope", "1.0.0"));
    }
}
