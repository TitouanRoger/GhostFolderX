use serde_json::json;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Folder,
    Registry,
    Startup,
    Task,
    Firewall,
    Cache,
    Temp,
    Shortcut,
    Service,
    Driver,
    Device,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Folder => "folder",
            Kind::Registry => "registry",
            Kind::Startup => "startup",
            Kind::Task => "task",
            Kind::Firewall => "firewall",
            Kind::Cache => "cache",
            Kind::Temp => "temp",
            Kind::Shortcut => "shortcut",
            Kind::Service => "service",
            Kind::Driver => "driver",
            Kind::Device => "device",
        }
    }

    pub fn is_sized(self) -> bool {
        matches!(self, Kind::Folder | Kind::Cache | Kind::Temp)
    }
}

pub const ROOT_REGISTRY: &str = "root.registry";
pub const ROOT_SYSTEM: &str = "root.system";
pub const ROOT_CACHE: &str = "root.cache";
pub const ROOT_SHORTCUTS: &str = "root.shortcuts";
pub const ROOT_UWP: &str = "root.uwp";
pub const ROOT_GAMES: &str = "root.games";

pub const R_ORPHAN: &str = "reason.orphan";
pub const R_EMPTY: &str = "reason.empty";
pub const R_JUNK: &str = "reason.junk";
pub const R_REG: &str = "reason.registry";
pub const R_STARTUP: &str = "reason.startup";
pub const R_TASK: &str = "reason.task";
pub const R_FW: &str = "reason.firewall";
pub const R_CACHE: &str = "reason.cache";
pub const R_TEMP: &str = "reason.temp";
pub const R_UNINS: &str = "reason.unins";
pub const R_SHORTCUT: &str = "reason.shortcut";
pub const R_SERVICE: &str = "reason.service";
pub const R_UWP: &str = "reason.uwp";
pub const R_DRIVER: &str = "reason.driver";
pub const R_DEVICE: &str = "reason.device";
pub const R_GAME: &str = "reason.game";
pub const R_GAME_CACHE: &str = "reason.game_cache";

#[derive(Clone, Debug, Default)]
pub struct Extra {
    pub hive: String,
    pub sub: String,
    pub name: String,
    pub data: String,
    pub vtype: u32,
    pub task_path: String,
    pub task_name: String,
    pub rule_id: String,
    pub days: u64,
}

#[derive(Clone, Debug)]
pub struct GhostItem {
    pub id: u64,
    pub path: String,
    pub kind: Kind,
    pub root: String,
    pub reasons: Vec<String>,
    pub size: u64,
    pub last_modified: f64,
    pub last_access: f64,
    pub files: u64,
    pub confidence: i32,
    pub checked: bool,
    pub publisher: String,
    pub notes: Vec<String>,
    pub extra: Extra,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

impl GhostItem {
    pub fn new(path: impl Into<String>, kind: Kind, root: impl Into<String>, reasons: Vec<String>) -> Self {
        GhostItem {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            path: path.into(),
            kind,
            root: root.into(),
            reasons,
            size: 0,
            last_modified: 0.0,
            last_access: 0.0,
            files: 0,
            confidence: 0,
            checked: false,
            publisher: String::new(),
            notes: Vec::new(),
            extra: Extra::default(),
        }
    }

    pub fn program(&self) -> String {
        let product = self.publisher.rsplit(" / ").next().unwrap_or("").trim();
        if !product.is_empty() {
            product.to_string()
        } else {
            crate::util::basename(&self.path).to_string()
        }
    }

    pub fn to_json(&self) -> serde_json::Value {
        json!({
            "path": self.path, "kind": self.kind.as_str(), "root": self.root,
            "reasons": self.reasons.iter().map(|r| crate::i18n::text(r)).collect::<Vec<_>>(), "size": self.size, "last_modified": self.last_modified,
            "confidence": self.confidence, "publisher": self.publisher,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_name_prefers_product() {
        let mut a = GhostItem::new("C:\\Program Files\\Foo", Kind::Folder, "x", vec![]);
        assert_eq!(a.program(), "Foo");
        a.publisher = "Acme / Foo Pro".into();
        assert_eq!(a.program(), "Foo Pro");
    }
}
