use crate::settings;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const MAX_ENTRIES: usize = 1000;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Entry {
    pub time: String,
    pub count: usize,
    pub size: u64,
    pub quarantined: bool,
}

fn file() -> PathBuf {
    settings::data_dir().join("history.json")
}

pub fn load_from(path: &Path) -> Vec<Entry> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}

pub fn append_to(path: &Path, entry: Entry) {
    let mut all = load_from(path);
    all.push(entry);
    if all.len() > MAX_ENTRIES {
        all.drain(..all.len() - MAX_ENTRIES);
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(t) = serde_json::to_string_pretty(&all) {
        let _ = std::fs::write(path, t);
    }
}

pub fn totals(entries: &[Entry]) -> (usize, u64) {
    (entries.iter().map(|e| e.count).sum(), entries.iter().map(|e| e.size).sum())
}

pub fn load() -> Vec<Entry> {
    load_from(&file())
}

pub fn add(count: usize, size: u64, quarantined: bool) {
    let time = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    append_to(&file(), Entry { time, count, size, quarantined });
}

pub fn clear() {
    let _ = std::fs::remove_file(file());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_roundtrip_and_totals() {
        let dir = std::env::temp_dir().join(format!("gfx_hist_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let f = dir.join("history.json");
        assert!(load_from(&f).is_empty());
        append_to(&f, Entry { time: "2026-01-01 10:00".into(), count: 3, size: 100, quarantined: true });
        append_to(&f, Entry { time: "2026-01-02 10:00".into(), count: 2, size: 50, quarantined: false });
        let all = load_from(&f);
        assert_eq!(all.len(), 2);
        assert_eq!(totals(&all), (5, 150));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_is_capped() {
        let dir = std::env::temp_dir().join(format!("gfx_histcap_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let f = dir.join("history.json");
        for i in 0..(MAX_ENTRIES + 5) {
            append_to(&f, Entry { time: i.to_string(), count: 1, size: 1, quarantined: true });
        }
        let all = load_from(&f);
        assert_eq!(all.len(), MAX_ENTRIES);
        assert_eq!(all[0].time, "5");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
