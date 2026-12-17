use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[allow(dead_code)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn hidden_command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

pub struct CmdOutput {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

fn decode(b: Vec<u8>) -> String {
    String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string()
}

pub fn run_powershell(cmd: &str, timeout: Option<Duration>) -> Option<CmdOutput> {
    let script = format!("try{{[Console]::OutputEncoding=[System.Text.Encoding]::UTF8}}catch{{}}; {cmd}");
    let mut child = hidden_command("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let mut err = child.stderr.take()?;
    let t1 = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = out.read_to_end(&mut b);
        b
    });
    let t2 = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = err.read_to_end(&mut b);
        b
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) => {
                if timeout.is_some_and(|t| start.elapsed() > t) {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(_) => break None,
        }
    };
    let so = t1.join().unwrap_or_default();
    let se = t2.join().unwrap_or_default();
    status.map(|s| CmdOutput { ok: s.success(), stdout: decode(so), stderr: decode(se) })
}

pub fn ps_quote(s: &str) -> String {
    s.replace('\'', "''")
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn fix_msi_command(cmd: &str) -> String {
    let low = cmd.to_ascii_lowercase();
    if !low.contains("msiexec") {
        return cmd.to_string();
    }
    let mut out = String::with_capacity(cmd.len());
    let (b, l) = (cmd.as_bytes(), low.as_bytes());
    let mut i = 0;
    while i < b.len() {
        if i + 2 <= b.len() && &l[i..i + 2] == b"/i" && (i == 0 || b[i - 1] == b' ') && b.get(i + 2).is_none_or(|c| !c.is_ascii_alphabetic()) {
            out.push_str("/X");
            i += 2;
        } else {
            out.push(b[i] as char);
            i += 1;
        }
    }
    out
}

#[cfg(windows)]
pub fn run_uninstaller(cmd: &str) -> bool {
    use std::os::windows::process::CommandExt;
    let line = format!("/S /C \"{}\"", fix_msi_command(cmd));
    Command::new("cmd").raw_arg(line).status().map(|s| s.success()).unwrap_or(false)
}

#[cfg(not(windows))]
pub fn run_uninstaller(_cmd: &str) -> bool {
    false
}

pub fn open_path(path: &str) {
    let _ = Command::new("explorer").arg(path).spawn();
}

#[cfg(test)]
mod tests_uninst {
    use super::fix_msi_command;

    #[test]
    fn msi_install_switch_becomes_uninstall() {
        assert_eq!(fix_msi_command("MsiExec.exe /I{ABC-123}"), "MsiExec.exe /X{ABC-123}");
        assert_eq!(fix_msi_command("msiexec /i {ABC} /qb"), "msiexec /X {ABC} /qb");
        assert_eq!(fix_msi_command("MsiExec.exe /X{ABC}"), "MsiExec.exe /X{ABC}");
        assert_eq!(fix_msi_command("\"C:\\App\\unins000.exe\" /SILENT"), "\"C:\\App\\unins000.exe\" /SILENT");
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::{c_void, OsStr};
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetFileVersionInfoSizeW, GetFileVersionInfoW, GetLogicalDrives, MoveFileExW,
        VerQueryValueW,
    };
    use windows_sys::Win32::System::Console::{
        AttachConsole, SetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, MODULEENTRY32W, TH32CS_SNAPMODULE,
        TH32CS_SNAPMODULE32,
    };
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::RestartManager::{
        RmEndSession, RmGetList, RmRegisterResources, RmStartSession, RM_PROCESS_INFO,
    };
    use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};

    fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
        s.as_ref().encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn is_admin() -> bool {
        unsafe { IsUserAnAdmin() != 0 }
    }

    pub fn relaunch_as_admin() -> bool {
        let Ok(exe) = std::env::current_exe() else { return false };
        let mut params: Vec<String> = std::env::args().skip(1).map(|a| format!("\"{a}\"")).collect();
        params.push("--elevated".into());
        let verb = wide("runas");
        let file = wide(exe.as_os_str());
        let args = wide(params.join(" "));
        let rc = unsafe { ShellExecuteW(0 as _, verb.as_ptr(), file.as_ptr(), args.as_ptr(), 0 as _, 1) };
        (rc as isize) > 32
    }

    pub fn attach_console() {
        unsafe {
            if AttachConsole(ATTACH_PARENT_PROCESS) != 0 {
                if let Ok(f) = std::fs::OpenOptions::new().write(true).open("CONOUT$") {
                    let h = f.as_raw_handle();
                    SetStdHandle(STD_OUTPUT_HANDLE, h as _);
                    SetStdHandle(STD_ERROR_HANDLE, h as _);
                    std::mem::forget(f);
                }
            }
        }
    }

    pub fn fixed_drives() -> Vec<String> {
        let mask = unsafe { GetLogicalDrives() };
        let mut out = Vec::new();
        for i in 0..26u32 {
            if mask >> i & 1 == 1 {
                let root = format!("{}:\\", (b'A' + i as u8) as char);
                if unsafe { GetDriveTypeW(wide(&root).as_ptr()) } == 3 {
                    out.push(root);
                }
            }
        }
        out
    }

    pub fn file_version_info(path: &str) -> (String, String) {
        let none = (String::new(), String::new());
        unsafe {
            let w = wide(path);
            let size = GetFileVersionInfoSizeW(w.as_ptr(), std::ptr::null_mut());
            if size == 0 {
                return none;
            }
            let mut buf = vec![0u8; size as usize];
            if GetFileVersionInfoW(w.as_ptr(), 0, size, buf.as_mut_ptr() as *mut c_void) == 0 {
                return none;
            }
            let mut lp: *mut c_void = std::ptr::null_mut();
            let mut len: u32 = 0;
            let q = wide("\\VarFileInfo\\Translation");
            if VerQueryValueW(buf.as_ptr() as *const c_void, q.as_ptr(), &mut lp, &mut len) == 0 || len < 4 {
                return none;
            }
            let p = lp as *const u8;
            let lang = u16::from_le_bytes([p.read_unaligned(), p.add(1).read_unaligned()]);
            let cp = u16::from_le_bytes([p.add(2).read_unaligned(), p.add(3).read_unaligned()]);
            let mut out = Vec::new();
            for key in ["CompanyName", "ProductName"] {
                let sub = wide(format!("\\StringFileInfo\\{lang:04x}{cp:04x}\\{key}"));
                let mut v = String::new();
                if VerQueryValueW(buf.as_ptr() as *const c_void, sub.as_ptr(), &mut lp, &mut len) != 0 && len > 1 {
                    let u = lp as *const u16;
                    let units: Vec<u16> = (0..(len - 1) as usize).map(|i| u.add(i).read_unaligned()).collect();
                    v = String::from_utf16_lossy(&units).trim().to_string();
                }
                out.push(v);
            }
            (out.remove(0), out.remove(0))
        }
    }

    pub fn schedule_delete_on_reboot(path: &str) {
        let mut all = crate::util::walk_bottom_up(std::path::Path::new(path));
        all.push(std::path::PathBuf::from(path));
        for p in all {
            unsafe {
                MoveFileExW(wide(p.as_os_str()).as_ptr(), 0 as _, 4);
            }
        }
    }

    pub fn module_paths(pid: u32) -> Vec<String> {
        let mut out = Vec::new();
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid);
            if snap == INVALID_HANDLE_VALUE {
                return out;
            }
            let mut me: MODULEENTRY32W = std::mem::zeroed();
            me.dwSize = std::mem::size_of::<MODULEENTRY32W>() as u32;
            let mut ok = Module32FirstW(snap, &mut me) != 0;
            while ok {
                let n = me.szExePath.iter().position(|&c| c == 0).unwrap_or(me.szExePath.len());
                out.push(String::from_utf16_lossy(&me.szExePath[..n]));
                ok = Module32NextW(snap, &mut me) != 0;
            }
            CloseHandle(snap);
        }
        out
    }

    pub fn disk_free(path: &str) -> Option<(u64, u64)> {
        let (mut free, mut total, mut total_free) = (0u64, 0u64, 0u64);
        let w = wide(path);
        let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut free, &mut total, &mut total_free) };
        (ok != 0 && total > 0).then_some((free, total))
    }

    pub fn open_file_holders(folder: &str) -> Vec<(u32, String)> {
        let mut files: Vec<Vec<u16>> = Vec::new();
        for p in crate::util::walk_bottom_up(std::path::Path::new(folder)) {
            if files.len() >= 400 {
                break;
            }
            if p.is_file() {
                files.push(wide(p.as_os_str()));
            }
        }
        if files.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        unsafe {
            let mut session = 0u32;
            let mut key = [0u16; 33];
            if RmStartSession(&mut session, 0, key.as_mut_ptr()) != 0 {
                return out;
            }
            let ptrs: Vec<*const u16> = files.iter().map(|f| f.as_ptr()).collect();
            if RmRegisterResources(session, ptrs.len() as u32, ptrs.as_ptr(), 0, std::ptr::null(), 0, std::ptr::null()) == 0 {
                let (mut needed, mut count, mut reasons) = (0u32, 0u32, 0u32);
                let rc = RmGetList(session, &mut needed, &mut count, std::ptr::null_mut(), &mut reasons);
                if rc == 234 && needed > 0 {
                    let mut info: Vec<RM_PROCESS_INFO> = vec![std::mem::zeroed(); needed as usize];
                    count = needed;
                    if RmGetList(session, &mut needed, &mut count, info.as_mut_ptr(), &mut reasons) == 0 {
                        for i in info.iter().take(count as usize) {
                            let n = i.strAppName.iter().position(|&c| c == 0).unwrap_or(i.strAppName.len());
                            out.push((i.Process.dwProcessId, String::from_utf16_lossy(&i.strAppName[..n])));
                        }
                    }
                }
            }
            RmEndSession(session);
        }
        out
    }

    pub fn pick_folder(title: &str) -> Option<String> {
        rfd::FileDialog::new().set_title(title).pick_folder().map(|p| p.display().to_string())
    }

    pub fn save_file(title: &str, name: &str) -> Option<String> {
        rfd::FileDialog::new()
            .set_title(title)
            .set_file_name(name)
            .add_filter("JSON", &["json"])
            .add_filter("CSV", &["csv"])
            .add_filter("Texte", &["txt"])
            .save_file()
            .map(|p| p.display().to_string())
    }

    pub fn notify(title: &str, body: &str) {
        let _ = notify_rust::Notification::new().summary(title).body(body).show();
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn is_admin() -> bool {
        false
    }
    pub fn relaunch_as_admin() -> bool {
        false
    }
    pub fn attach_console() {}
    pub fn fixed_drives() -> Vec<String> {
        Vec::new()
    }
    pub fn file_version_info(_path: &str) -> (String, String) {
        (String::new(), String::new())
    }
    pub fn schedule_delete_on_reboot(_path: &str) {}
    pub fn module_paths(_pid: u32) -> Vec<String> {
        Vec::new()
    }
    pub fn disk_free(_path: &str) -> Option<(u64, u64)> {
        None
    }
    pub fn open_file_holders(_folder: &str) -> Vec<(u32, String)> {
        Vec::new()
    }
    pub fn pick_folder(_title: &str) -> Option<String> {
        None
    }
    pub fn save_file(_title: &str, _name: &str) -> Option<String> {
        None
    }
    pub fn notify(_title: &str, _body: &str) {}
}

pub use imp::*;
