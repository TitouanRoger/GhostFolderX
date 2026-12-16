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

pub fn check() -> Result<Option<Release>, String> {
    let cmd = format!(
        "[Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; \
         $r=Invoke-RestMethod -UseBasicParsing -Uri 'https://api.github.com/repos/{REPO}/releases/latest' -Headers @{{'User-Agent'='GhostFolderX'}}; \
         $a=@($r.assets | Where-Object {{ $_.name -eq '{ASSET}' }})[0]; \
         $s=@($r.assets | Where-Object {{ $_.name -eq '{ASSET}.sha256' }})[0]; \
         [pscustomobject]@{{tag=$r.tag_name;url=$a.browser_download_url;sha=$s.browser_download_url;page=$r.html_url}} | ConvertTo-Json -Compress"
    );
    let out = platform::run_powershell(&cmd, Some(Duration::from_secs(40))).ok_or_else(|| tr("upd.err_network"))?;
    if !out.ok {
        return Err(out.stderr.trim().lines().next().unwrap_or("").to_string());
    }
    let v: serde_json::Value = serde_json::from_str(out.stdout.trim()).map_err(|e| e.to_string())?;
    let g = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let rel = Release { tag: g("tag"), url: g("url"), sha_url: g("sha") };
    Ok((is_newer(&rel.tag, current_version()) && !rel.url.is_empty()).then_some(rel))
}

fn temp_file() -> PathBuf {
    std::env::temp_dir().join("GhostFolderX-update.exe")
}

pub fn download(rel: &Release) -> Result<PathBuf, String> {
    let dest = temp_file();
    let dest_s = ps_quote(&dest.display().to_string());
    let mut cmd = format!(
        "[Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; \
         Invoke-WebRequest -UseBasicParsing -Uri '{}' -OutFile '{dest_s}'; ",
        ps_quote(&rel.url)
    );
    if !rel.sha_url.is_empty() {
        cmd.push_str(&format!(
            "$want=((Invoke-WebRequest -UseBasicParsing -Uri '{}').Content -split '\\s+')[0].Trim().ToLower(); \
             $got=(Get-FileHash -Algorithm SHA256 -LiteralPath '{dest_s}').Hash.ToLower(); \
             if($want -ne $got){{ Remove-Item -LiteralPath '{dest_s}' -Force; throw 'sha256' }}",
            ps_quote(&rel.sha_url)
        ));
    }
    let out = platform::run_powershell(&cmd, Some(Duration::from_secs(300))).ok_or_else(|| tr("upd.err_network"))?;
    if !out.ok {
        return Err(if out.stderr.contains("sha256") { tr("upd.err_hash") } else { tr("upd.err_network") });
    }
    let head = std::fs::read(&dest).map_err(|e| e.to_string())?;
    if head.len() < 100_000 || &head[..2] != b"MZ" {
        let _ = std::fs::remove_file(&dest);
        return Err(tr("upd.err_invalid"));
    }
    Ok(dest)
}

fn detached_powershell(script: &str) -> std::io::Result<()> {
    platform::hidden_command("powershell")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", script])
        .spawn()
        .map(|_| ())
}

pub fn apply(new_exe: &Path) -> Result<(), String> {
    let target = std::env::current_exe().map_err(|e| e.to_string())?;
    let (src, dst) = (ps_quote(&new_exe.display().to_string()), ps_quote(&target.display().to_string()));
    let relaunch_args = if platform::is_admin() { "-ArgumentList '--elevated'" } else { "" };
    let script = format!(
        "try{{Wait-Process -Id {pid} -Timeout 40 -ErrorAction SilentlyContinue}}catch{{}}; \
         $ok=$false; for($i=0;$i -lt 40 -and -not $ok;$i++){{ try{{Copy-Item -LiteralPath '{src}' -Destination '{dst}' -Force -ErrorAction Stop; $ok=$true}}catch{{Start-Sleep -Milliseconds 500}} }}; \
         Remove-Item -LiteralPath '{src}' -Force -ErrorAction SilentlyContinue; \
         if($ok){{ Start-Process -FilePath '{dst}' {relaunch_args} }}",
        pid = std::process::id()
    );
    detached_powershell(&script).map_err(|e| e.to_string())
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
