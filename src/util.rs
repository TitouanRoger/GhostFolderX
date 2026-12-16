use std::path::{Path, PathBuf};

pub fn normcase(p: &str) -> String {
    p.replace('/', "\\").to_lowercase()
}

pub fn norm_trim(p: &str) -> String {
    normcase(p).trim_end_matches(['\\', '/']).to_string()
}

pub fn norm(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        .collect()
}

pub fn is_abs(p: &str) -> bool {
    let b = p.as_bytes();
    if b.len() >= 2 && (p.starts_with("\\\\") || p.starts_with("//")) {
        return true;
    }
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}

pub fn dirname(p: &str) -> &str {
    p.rsplit_once(['\\', '/']).map(|x| x.0).unwrap_or("")
}

pub fn basename(p: &str) -> &str {
    p.rsplit(['\\', '/']).next().unwrap_or("")
}

pub fn expand_vars(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 => {
                let name = &after[..end];
                match std::env::var(name) {
                    Ok(v) => out.push_str(&v),
                    Err(_) => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn exe_from_cmd(cmd: &str) -> String {
    let cmd = cmd.trim();
    if cmd.is_empty() {
        return String::new();
    }
    if let Some(rest) = cmd.strip_prefix('"') {
        return rest.find('"').map(|e| rest[..e].to_string()).unwrap_or_default();
    }
    let low = cmd.to_ascii_lowercase();
    let end = [".exe", ".ico", ".dll"]
        .iter()
        .filter_map(|ext| low.get(1..).and_then(|t| t.find(ext)).map(|i| i + 1 + ext.len()))
        .min();
    match end {
        Some(e) => cmd[..e].split(',').next().unwrap_or("").to_string(),
        None => String::new(),
    }
}

pub fn fmt_size(n: u64) -> String {
    let mut v = n as f64;
    for k in ["unit.b", "unit.kb", "unit.mb", "unit.gb", "unit.tb"] {
        if v < 1024.0 || k == "unit.tb" {
            let u = crate::i18n::tr(k);
            return if k == "unit.b" { format!("{v:.0} {u}") } else { format!("{v:.1} {u}") };
        }
        v /= 1024.0;
    }
    unreachable!()
}

pub fn fmt_date(ts: f64) -> String {
    use chrono::TimeZone;
    if ts > 0.0 {
        if let chrono::LocalResult::Single(d) = chrono::Local.timestamp_opt(ts as i64, 0) {
            return d.format("%Y-%m-%d").to_string();
        }
    }
    "—".to_string()
}

pub fn now_secs() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

pub fn systime_secs(t: std::io::Result<std::time::SystemTime>) -> f64 {
    t.ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

pub fn file_attributes(md: &std::fs::Metadata) -> u32 {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        md.file_attributes()
    }
    #[cfg(not(windows))]
    {
        let _ = md;
        0
    }
}

pub const ATTR_DIRECTORY: u32 = 0x10;
pub const ATTR_REPARSE: u32 = 0x400;

pub fn walk_bottom_up(root: &Path) -> Vec<PathBuf> {
    fn rec(p: &Path, out: &mut Vec<PathBuf>) {
        if let Ok(rd) = std::fs::read_dir(p) {
            for e in rd.flatten() {
                let path = e.path();
                let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                if is_dir {
                    rec(&path, out);
                }
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    rec(root, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exe_extraction() {
        assert_eq!(exe_from_cmd("\"C:\\Program Files\\A\\a.exe\" /s"), "C:\\Program Files\\A\\a.exe");
        assert_eq!(exe_from_cmd("C:\\A\\unins000.exe /silent"), "C:\\A\\unins000.exe");
        assert_eq!(exe_from_cmd("C:\\A\\app.exe,0"), "C:\\A\\app.exe");
        assert_eq!(exe_from_cmd("rundll32 foo"), "");
        assert_eq!(exe_from_cmd(""), "");
    }

    #[test]
    fn normalisation() {
        assert_eq!(norm("Mozilla Firefox 1.0!"), "mozillafirefox10");
        assert_eq!(norm_trim("C:/Foo/Bar/"), "c:\\foo\\bar");
        assert!(is_abs("C:\\x") && !is_abs("x\\y") && is_abs("\\\\srv\\share"));
        assert_eq!(dirname("C:\\a\\b.exe"), "C:\\a");
        assert_eq!(basename("C:\\a\\b.exe"), "b.exe");
    }

    #[test]
    fn sizes() {
        assert_eq!(fmt_size(10), "10 o");
        assert_eq!(fmt_size(1536), "1.5 Ko");
        assert_eq!(fmt_size(5 * 1024 * 1024), "5.0 Mo");
    }

    #[test]
    fn env_expansion() {
        std::env::set_var("GFX_TEST_VAR", "ok");
        assert_eq!(expand_vars("%GFX_TEST_VAR%\\x"), "ok\\x");
        assert_eq!(expand_vars("%NOPE_UNKNOWN_VAR%\\x"), "%NOPE_UNKNOWN_VAR%\\x");
        assert_eq!(expand_vars("100%"), "100%");
    }
}
