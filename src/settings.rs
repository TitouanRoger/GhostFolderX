use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

pub fn portable_dir_for(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    dir.join("portable.flag").is_file().then(|| dir.join("data"))
}

fn portable_dir() -> Option<&'static PathBuf> {
    static P: OnceLock<Option<PathBuf>> = OnceLock::new();
    P.get_or_init(|| std::env::current_exe().ok().and_then(|e| portable_dir_for(&e))).as_ref()
}

pub fn is_portable() -> bool {
    portable_dir().is_some()
}

pub fn data_dir() -> PathBuf {
    if let Some(d) = portable_dir() {
        return d.clone();
    }
    let base = std::env::var("ProgramData").unwrap_or_else(|_| "C:\\ProgramData".to_string());
    PathBuf::from(base).join("GhostFolderX")
}

fn file() -> PathBuf {
    data_dir().join("settings.json")
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub lang: String,
    pub schedule_hours: u32,
    pub purge_days: u32,
    pub temp_days: u32,
    pub autostart: bool,
    pub tray: bool,
    pub extra_roots: Vec<String>,
    pub auto_update: bool,
    pub advanced: bool,
    pub theme: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            lang: "fr".into(),
            schedule_hours: 0,
            purge_days: 30,
            temp_days: 7,
            autostart: false,
            tray: true,
            extra_roots: Vec::new(),
            auto_update: true,
            advanced: false,
            theme: "dark".into(),
        }
    }
}

static CACHE: OnceLock<RwLock<Settings>> = OnceLock::new();

fn cell() -> &'static RwLock<Settings> {
    CACHE.get_or_init(|| {
        let s = std::fs::read_to_string(file())
            .ok()
            .and_then(|t| serde_json::from_str::<Settings>(t.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default();
        RwLock::new(s)
    })
}

pub fn get() -> Settings {
    cell().read().map(|g| g.clone()).unwrap_or_default()
}

pub fn save(new: Settings) {
    if let Ok(mut g) = cell().write() {
        *g = new.clone();
    }
    crate::i18n::set_language(&new.lang);
    let _ = std::fs::create_dir_all(data_dir());
    if let Ok(txt) = serde_json::to_string_pretty(&new) {
        let _ = std::fs::write(file(), txt);
    }
}

pub fn set_autostart(enabled: bool) {
    let mut cmd = crate::platform::hidden_command("schtasks");
    if enabled {
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        let tr = format!("\"{exe}\" --tray");
        cmd.args(["/create", "/tn", "GhostFolderX", "/tr", &tr, "/sc", "onlogon", "/rl", "highest", "/f"]);
    } else {
        cmd.args(["/delete", "/tn", "GhostFolderX", "/f"]);
    }
    let _ = cmd.output();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_flag_moves_data_next_to_exe() {
        let dir = std::env::temp_dir().join(format!("gfx_portable_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("GhostFolderX.exe");
        assert_eq!(portable_dir_for(&exe), None);
        std::fs::write(dir.join("portable.flag"), b"").unwrap();
        assert_eq!(portable_dir_for(&exe), Some(dir.join("data")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
