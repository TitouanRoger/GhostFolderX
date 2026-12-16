#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hive {
    Hklm,
    Hkcu,
}

impl Hive {
    pub fn name(self) -> &'static str {
        match self {
            Hive::Hklm => "HKLM",
            Hive::Hkcu => "HKCU",
        }
    }
    pub fn from_name(s: &str) -> Hive {
        if s.eq_ignore_ascii_case("HKLM") { Hive::Hklm } else { Hive::Hkcu }
    }
}

#[allow(dead_code)]
pub const REG_SZ: u32 = 1;
#[allow(dead_code)]
pub const REG_EXPAND_SZ: u32 = 2;

#[derive(Clone, Debug)]
pub struct Value {
    pub name: String,
    pub vtype: u32,
    pub text: Option<String>,
}

#[cfg(windows)]
mod imp {
    use super::{Hive, Value, REG_EXPAND_SZ, REG_SZ};
    use std::io;
    use winreg::enums::{RegType, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE};
    use winreg::{RegKey, RegValue};

    fn root(h: Hive) -> RegKey {
        RegKey::predef(match h {
            Hive::Hklm => HKEY_LOCAL_MACHINE,
            Hive::Hkcu => HKEY_CURRENT_USER,
        })
    }

    fn utf16(bytes: &[u8]) -> String {
        let u: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&u).trim_end_matches('\0').to_string()
    }

    pub fn subkeys(h: Hive, sub: &str) -> Vec<String> {
        match root(h).open_subkey_with_flags(sub, KEY_READ) {
            Ok(k) => k.enum_keys().filter_map(Result::ok).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn get_string(h: Hive, path: &str, name: &str) -> Option<String> {
        let k = root(h).open_subkey_with_flags(path, KEY_READ).ok()?;
        let v = k.get_raw_value(name).ok()?;
        let t = v.vtype as u32;
        if t == REG_SZ || t == REG_EXPAND_SZ { Some(utf16(&v.bytes)) } else { None }
    }

    pub fn get_dword(h: Hive, path: &str, name: &str) -> Option<u32> {
        root(h).open_subkey_with_flags(path, KEY_READ).ok()?.get_value::<u32, _>(name).ok()
    }

    pub fn values(h: Hive, sub: &str) -> Vec<Value> {
        let Ok(k) = root(h).open_subkey_with_flags(sub, KEY_READ) else { return Vec::new() };
        k.enum_values()
            .filter_map(Result::ok)
            .map(|(name, v)| {
                let t = v.vtype as u32;
                let text = if t == REG_SZ || t == REG_EXPAND_SZ { Some(utf16(&v.bytes)) } else { None };
                Value { name, vtype: t, text }
            })
            .collect()
    }

    pub fn delete_value(h: Hive, sub: &str, name: &str) -> io::Result<()> {
        root(h).open_subkey_with_flags(sub, KEY_SET_VALUE)?.delete_value(name)
    }

    pub fn set_string(h: Hive, sub: &str, name: &str, vtype: u32, data: &str) -> io::Result<()> {
        let mut bytes: Vec<u8> = data.encode_utf16().chain(std::iter::once(0)).flat_map(|u| u.to_le_bytes()).collect();
        bytes.shrink_to_fit();
        let v = RegValue {
            bytes,
            vtype: if vtype == REG_EXPAND_SZ { RegType::REG_EXPAND_SZ } else { RegType::REG_SZ },
        };
        root(h).open_subkey_with_flags(sub, KEY_SET_VALUE)?.set_raw_value(name, &v)
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{Hive, Value};
    use std::io;
    pub fn subkeys(_h: Hive, _sub: &str) -> Vec<String> {
        Vec::new()
    }
    pub fn get_string(_h: Hive, _path: &str, _name: &str) -> Option<String> {
        None
    }
    pub fn get_dword(_h: Hive, _path: &str, _name: &str) -> Option<u32> {
        None
    }
    pub fn values(_h: Hive, _sub: &str) -> Vec<Value> {
        Vec::new()
    }
    pub fn delete_value(_h: Hive, _sub: &str, _name: &str) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "registre indisponible"))
    }
    pub fn set_string(_h: Hive, _sub: &str, _name: &str, _vtype: u32, _data: &str) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "registre indisponible"))
    }
}

pub use imp::*;
