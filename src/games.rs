use crate::models::*;
use crate::reg::{self, Hive};
use crate::util::{self, norm_trim};
use crate::whitelist::is_protected;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

pub fn parse_library_paths(vdf: &str) -> Vec<String> {
    vdf.lines().filter_map(|l| vdf_pair(l).filter(|(k, _)| k == "path").map(|(_, v)| v.replace("\\\\", "\\"))).collect()
}

fn vdf_pair(line: &str) -> Option<(String, String)> {
    let mut it = line.split('"').skip(1).step_by(2);
    Some((it.next()?.to_string(), it.next()?.to_string()))
}

pub fn vdf_field(text: &str, key: &str) -> Option<String> {
    text.lines().filter_map(vdf_pair).find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
}

pub struct Library {
    pub steamapps: PathBuf,
    pub appids: HashSet<String>,
    pub installdirs: HashSet<String>,
}

pub fn read_library(steamapps: &Path) -> Library {
    let mut lib = Library { steamapps: steamapps.to_path_buf(), appids: HashSet::new(), installdirs: HashSet::new() };
    if let Ok(rd) = std::fs::read_dir(steamapps) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !(name.starts_with("appmanifest_") && name.ends_with(".acf")) {
                continue;
            }
            if let Ok(t) = std::fs::read_to_string(e.path()) {
                if let Some(id) = vdf_field(&t, "appid") {
                    lib.appids.insert(id);
                }
                if let Some(d) = vdf_field(&t, "installdir") {
                    lib.installdirs.insert(d.to_lowercase());
                }
            }
        }
    }
    lib
}

pub struct Orphan {
    pub path: PathBuf,
    pub label: String,
    pub cache: bool,
}

pub fn steam_orphans(libs: &[Library]) -> Vec<Orphan> {
    let appids: HashSet<&String> = libs.iter().flat_map(|l| l.appids.iter()).collect();
    let dirs: HashSet<&String> = libs.iter().flat_map(|l| l.installdirs.iter()).collect();
    if appids.is_empty() {
        return Vec::new();
    }
    let subdirs = |p: &Path| -> Vec<(String, PathBuf)> {
        std::fs::read_dir(p)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                    .map(|e| (e.file_name().to_string_lossy().to_string(), e.path()))
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut out = Vec::new();
    for l in libs {
        for (name, path) in subdirs(&l.steamapps.join("common")) {
            if !dirs.contains(&name.to_lowercase()) {
                out.push(Orphan { path, label: name, cache: false });
            }
        }
        for sub in ["shadercache", "workshop\\content"] {
            let base = l.steamapps.join(sub.replace('\\', std::path::MAIN_SEPARATOR_STR));
            for (name, path) in subdirs(&base) {
                if !name.is_empty() && name.chars().all(|c| c.is_ascii_digit()) && !appids.contains(&name) {
                    out.push(Orphan { path, label: name, cache: true });
                }
            }
        }
    }
    out
}

fn steam_libraries() -> Vec<PathBuf> {
    let Some(root) = reg::get_string(Hive::Hkcu, r"Software\Valve\Steam", "SteamPath") else { return Vec::new() };
    let root = PathBuf::from(root.replace('/', "\\"));
    let mut roots = vec![root.clone()];
    if let Ok(t) = std::fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf")) {
        roots.extend(parse_library_paths(&t).into_iter().map(PathBuf::from));
    }
    let mut seen = HashSet::new();
    roots
        .into_iter()
        .filter(|r| seen.insert(norm_trim(&r.display().to_string())))
        .map(|r| r.join("steamapps"))
        .filter(|p| p.is_dir())
        .collect()
}

pub fn scan_games(cancel: &AtomicBool) -> Vec<GhostItem> {
    let libs: Vec<Library> = steam_libraries().iter().map(|p| read_library(p)).collect();
    let mut out = Vec::new();
    for o in steam_orphans(&libs) {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        let p = o.path.display().to_string();
        if is_protected(&p) {
            continue;
        }
        let t = crate::scanner::analyze_tree(&p, cancel);
        let reasons = if o.cache { vec![R_GAME.into(), R_GAME_CACHE.into()] } else { vec![R_GAME.into(), R_ORPHAN.into()] };
        let mut it = GhostItem::new(p, Kind::Folder, ROOT_GAMES, reasons);
        it.size = t.size;
        it.last_modified = t.mtime;
        it.last_access = t.atime;
        it.files = t.files;
        it.publisher = format!("Steam / {}", o.label);
        it.confidence = if o.cache { 90 } else { 70 };
        it.checked = o.cache || (t.mtime > 0.0 && (util::now_secs() - t.mtime) / 86400.0 > 30.0);
        out.push(it);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vdf_is_parsed() {
        let v = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\Games\\\\SteamLibrary\"\n\t}\n}";
        assert_eq!(parse_library_paths(v), vec!["C:\\Program Files (x86)\\Steam", "D:\\Games\\SteamLibrary"]);
        let acf = "\"AppState\"\n{\n\t\"appid\"\t\t\"220\"\n\t\"installdir\"\t\t\"Half-Life 2\"\n}";
        assert_eq!(vdf_field(acf, "appid").as_deref(), Some("220"));
        assert_eq!(vdf_field(acf, "InstallDir").as_deref(), Some("Half-Life 2"));
    }

    #[test]
    fn orphan_games_and_caches_are_found() {
        let base = std::env::temp_dir().join(format!("gfx_steam_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let sa = base.join("steamapps");
        for d in ["common/Half-Life 2", "common/Old Game", "shadercache/220", "shadercache/999", "workshop/content/999"] {
            std::fs::create_dir_all(sa.join(d)).unwrap();
        }
        std::fs::write(sa.join("appmanifest_220.acf"), "\"AppState\"\n{\n\"appid\" \"220\"\n\"installdir\" \"Half-Life 2\"\n}").unwrap();
        let lib = read_library(&sa);
        let mut found: Vec<String> = steam_orphans(&[lib]).into_iter().map(|o| o.label).collect();
        found.sort();
        assert_eq!(found, vec!["999", "999", "Old Game"]);
        assert!(steam_orphans(&[Library { steamapps: sa.clone(), appids: HashSet::new(), installdirs: HashSet::new() }]).is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }
}
