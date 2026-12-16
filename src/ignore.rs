use crate::{settings, util};
use std::collections::HashSet;

fn file() -> std::path::PathBuf {
    settings::data_dir().join("ignore.json")
}

fn key(p: &str) -> String {
    let up = p.to_uppercase();
    if up.starts_with("HKLM") || up.starts_with("HKCU") {
        p.to_lowercase()
    } else {
        let n = util::normcase(p);
        if n.len() > 3 { n.trim_end_matches('\\').to_string() } else { n }
    }
}

pub fn load() -> HashSet<String> {
    std::fs::read_to_string(file())
        .ok()
        .and_then(|t| serde_json::from_str::<Vec<String>>(t.trim_start_matches('\u{feff}')).ok())
        .map(|v| v.iter().map(|x| key(x)).collect())
        .unwrap_or_default()
}

pub fn list() -> Vec<String> {
    let mut v: Vec<String> = load().into_iter().collect();
    v.sort();
    v
}

pub fn remove(path: &str) {
    let mut s = load();
    s.remove(&key(path));
    save_set(s);
}

pub fn add(path: &str) {
    let mut s = load();
    s.insert(key(path));
    save_set(s);
}

fn save_set(s: HashSet<String>) {
    let mut v: Vec<_> = s.into_iter().collect();
    v.sort();
    let _ = std::fs::create_dir_all(settings::data_dir());
    if let Ok(t) = serde_json::to_string_pretty(&v) {
        let _ = std::fs::write(file(), t);
    }
}

pub fn is_ignored(path: &str, cache: &HashSet<String>) -> bool {
    cache.contains(&key(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_case_insensitive() {
        assert_eq!(key("C:\\Foo\\Bar\\"), key("c:/foo/bar"));
        assert_eq!(key("HKLM\\Software\\X"), key("hklm\\software\\x"));
    }
}
