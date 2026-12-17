use crate::settings;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};

const BUILTIN: [(&str, &str); 5] = [
    ("fr", include_str!("../lang/fr.json")),
    ("en", include_str!("../lang/en.json")),
    ("es", include_str!("../lang/es.json")),
    ("de", include_str!("../lang/de.json")),
    ("it", include_str!("../lang/it.json")),
];
const DEFAULT_LANG: &str = "fr";
const SEP: char = '\u{1}';

type Map = HashMap<String, String>;

pub fn lang_dir() -> PathBuf {
    settings::data_dir().join("lang")
}

fn parse(txt: &str) -> Map {
    serde_json::from_str::<serde_json::Value>(txt.trim_start_matches('\u{feff}'))
        .ok()
        .and_then(|v| match v {
            serde_json::Value::Object(o) => Some(
                o.into_iter().filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_string()))).collect::<Map>(),
            ),
            _ => None,
        })
        .unwrap_or_default()
}

fn builtin(code: &str) -> Map {
    BUILTIN.iter().find(|(c, _)| *c == code).map(|(_, t)| parse(t)).unwrap_or_default()
}

fn load(code: &str) -> Map {
    let mut m = builtin(code);
    if let Ok(t) = std::fs::read_to_string(lang_dir().join(format!("{code}.json"))) {
        m.extend(parse(&t));
    }
    m
}

pub fn available() -> Vec<(String, String)> {
    let mut codes: Vec<String> = BUILTIN.iter().map(|(c, _)| c.to_string()).collect();
    if let Ok(rd) = std::fs::read_dir(lang_dir()) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("json")) {
                if let Some(c) = p.file_stem().map(|s| s.to_string_lossy().to_string()) {
                    if !codes.contains(&c) {
                        codes.push(c);
                    }
                }
            }
        }
    }
    codes.sort();
    codes
        .into_iter()
        .map(|c| {
            let name = load(&c).get("_name").cloned().unwrap_or_else(|| c.clone());
            (c, name)
        })
        .collect()
}

struct State {
    current: Map,
    fallback: Map,
}

fn state() -> &'static RwLock<State> {
    static S: OnceLock<RwLock<State>> = OnceLock::new();
    S.get_or_init(|| {
        RwLock::new(State { current: load(&settings::get().lang), fallback: load(DEFAULT_LANG) })
    })
}

pub fn set_language(code: &str) {
    let cur = load(code);
    if let Ok(mut s) = state().write() {
        s.current = cur;
    }
}

fn lookup(key: &str) -> Option<String> {
    let s = state().read().ok()?;
    s.current.get(key).or_else(|| s.fallback.get(key)).cloned()
}

pub fn tr(key: &str) -> String {
    lookup(key).unwrap_or_else(|| key.to_string())
}

pub fn trf(key: &str, args: &[&str]) -> String {
    let mut s = tr(key);
    for (i, a) in args.iter().enumerate() {
        s = s.replace(&format!("{{{i}}}"), a);
    }
    s
}

pub fn rs(key: &str, args: &[&str]) -> String {
    let mut out = key.to_string();
    for a in args {
        out.push(SEP);
        out.push_str(a);
    }
    out
}

pub fn text(s: &str) -> String {
    let mut it = s.split(SEP);
    let key = it.next().unwrap_or("");
    let args: Vec<&str> = it.collect();
    if args.is_empty() { tr(key) } else { trf(key, &args) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn languages_have_the_same_keys() {
        let (fr, en) = (builtin("fr"), builtin("en"));
        assert!(!fr.is_empty());
        let a: BTreeSet<_> = fr.keys().collect();
        let b: BTreeSet<_> = en.keys().collect();
        assert_eq!(a, b, "fr.json et en.json doivent avoir les mêmes clés");
        for k in fr.keys().filter(|k| !k.starts_with('_')) {
            let n = |m: &Map| (0..6).filter(|i| m[k].contains(&format!("{{{i}}}"))).count();
            assert_eq!(n(&fr), n(&en), "paramètres {{n}} différents pour {k}");
        }
    }

    #[test]
    fn keys_used_in_code_exist() {
        let fr = builtin("fr");
        let mut used = 0;
        for entry in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap().flatten() {
            let src = std::fs::read_to_string(entry.path()).unwrap();
            for pat in ["tr(\"", "trf(\"", "rs(\"", "text(\"", "tr_key(\""] {
                for part in src.split(pat).skip(1) {
                    if let Some(key) = part.split('"').next() {
                        if key.chars().all(|c| c.is_ascii_lowercase() || c == '.' || c == '_' || c.is_ascii_digit()) && key.contains('.') {
                            used += 1;
                            assert!(fr.contains_key(key), "clé manquante dans fr.json : {key} ({})", entry.path().display());
                        }
                    }
                }
            }
        }
        assert!(used > 50);
    }

    #[test]
    fn deferred_text_roundtrip() {
        assert_eq!(text(&rs("reason.target_missing", &["C:\\x"])), "Cible absente : C:\\x");
        assert_eq!(text("Program Files"), "Program Files");
        assert_eq!(trf("reason.temp_old", &["3", "7"]), "3 éléments > 7 j");
    }
}
