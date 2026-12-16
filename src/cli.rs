use crate::cleaner::{Cleaner, OperationLog};
use crate::i18n::{text, tr, trf};
use crate::scanner::ScanEngine;
use std::io::Write;
use std::sync::Mutex;

#[derive(Default, Debug, PartialEq)]
pub struct Args {
    pub scan: bool,
    pub report: Option<String>,
    pub min_conf: i32,
    pub clean: bool,
    pub yes: bool,
    pub no_quarantine: bool,
    pub kill: bool,
    pub help: bool,
}

pub fn parse(argv: &[String]) -> Result<Args, String> {
    let mut a = Args { min_conf: 60, ..Default::default() };
    let mut it = argv.iter().peekable();
    while let Some(arg) = it.next() {
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v.to_string())),
            _ => (arg.as_str(), None),
        };
        let mut value = |what: &str| -> Result<String, String> {
            inline.clone().or_else(|| it.next().cloned()).ok_or_else(|| trf("cli.missing_value", &[what]))
        };
        match name {
            "--scan" => a.scan = true,
            "--clean" => a.clean = true,
            "--yes" => a.yes = true,
            "--no-quarantine" => a.no_quarantine = true,
            "--kill" => a.kill = true,
            "-h" | "--help" => a.help = true,
            "--report" => a.report = Some(value("--report")?),
            "--min-conf" => {
                a.min_conf = value("--min-conf")?.parse().map_err(|_| tr("cli.int_expected"))?
            }
            "--elevated" | "--no-elevate" | "--tray" | "--install" | "--uninstall" => {}
            other => return Err(trf("cli.unknown_arg", &[other])),
        }
    }
    Ok(a)
}

pub fn main(argv: &[String]) -> i32 {
    crate::platform::attach_console();
    let a = match parse(argv) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}\n\n{}", tr("cli.help"));
            return 2;
        }
    };
    if a.help {
        println!("{}", tr("cli.help"));
        return 0;
    }

    let items = Mutex::new(Vec::new());
    ScanEngine::new().run(
        crate::scanner::Scope::ALL,
        |it| items.lock().unwrap().push(it),
        |d, t, m| {
            let m: String = m.chars().take(70).collect();
            print!("\r{m:<70} {d}/{t}");
            let _ = std::io::stdout().flush();
        },
    );
    println!();
    let mut items: Vec<_> = items.into_inner().unwrap().into_iter().filter(|i| i.confidence >= a.min_conf).collect();
    items.sort_by(|x, y| y.confidence.cmp(&x.confidence).then(y.size.cmp(&x.size)));
    let total: u64 = items.iter().map(|i| i.size).sum();
    println!("{}", trf("cli.retained", &[&items.len().to_string(), &format!("{:.1}", total as f64 / 1_048_576.0)]));
    for i in &items {
        println!("  [{:3}%] {}  ({})", i.confidence, i.path, i.reasons.iter().map(|r| text(r)).collect::<Vec<_>>().join(" | "));
    }
    if let Some(r) = &a.report {
        let json: Vec<_> = items.iter().map(|i| i.to_json()).collect();
        match std::fs::write(r, serde_json::to_string_pretty(&json).unwrap_or_default()) {
            Ok(()) => println!("{}", trf("cli.report", &[r])),
            Err(e) => eprintln!("{}", trf("cli.report_failed", &[r, &e.to_string()])),
        }
    }

    if a.clean {
        if !a.yes {
            println!("{}", tr("cli.need_yes"));
            return 2;
        }
        let log = Mutex::new(OperationLog::default());
        let mut c = Cleaner::new(&log, !a.no_quarantine, a.kill);
        let ok = items.iter().filter(|i| c.clean(i)).count();
        println!("{}", trf("cli.processed", &[&ok.to_string(), &items.len().to_string(), &c.finish()]));
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn parses_flags_and_values() {
        let a = parse(&v(&["--scan", "--report", "r.json", "--min-conf=80", "--clean"])).unwrap();
        assert!(a.scan && a.clean && !a.yes);
        assert_eq!((a.report.as_deref(), a.min_conf), (Some("r.json"), 80));
        assert_eq!(parse(&v(&["--scan"])).unwrap().min_conf, 60);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(parse(&v(&["--bogus"])).is_err());
        assert!(parse(&v(&["--min-conf", "abc"])).is_err());
        assert!(parse(&v(&["--report"])).is_err());
    }
}
