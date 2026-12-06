use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

#[derive(Debug, Clone)]
struct ProcEntry {
    pid: u32,
    parent_pid: u32,
    exe_lower: String,
}

fn snapshot_processes() -> Vec<ProcEntry> {
    let mut list = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap == 0 {
            return list;
        }

        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = OsString::from_wide(&entry.szExeFile[..len])
                    .to_string_lossy()
                    .to_lowercase();

                list.push(ProcEntry {
                    pid: entry.th32ProcessID,
                    parent_pid: entry.th32ParentProcessID,
                    exe_lower: name,
                });

                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }

        CloseHandle(snap);
    }
    list
}

fn is_whatsapp_exe(exe_lower: &str) -> bool {
    exe_lower == "whatsapp.exe"
        || exe_lower.starts_with("whatsapp.")
        || exe_lower.starts_with("whatsappbeta")
        || exe_lower.starts_with("whatsappdesktop")
}

/// Returns (primary WhatsApp PIDs, descendant WebView2 PIDs owned by WhatsApp).
pub fn find_whatsapp_pids() -> (Vec<u32>, Vec<u32>) {
    let self_pid = std::process::id();
    let procs = snapshot_processes();
    let parent_map: HashMap<u32, u32> = procs.iter().map(|p| (p.pid, p.parent_pid)).collect();

    let mut wa_pids: Vec<u32> = Vec::new();
    let mut wa_set: HashSet<u32> = HashSet::new();

    for p in &procs {
        if p.pid != self_pid && is_whatsapp_exe(&p.exe_lower) {
            wa_pids.push(p.pid);
            wa_set.insert(p.pid);
        }
    }

    let mut webview_pids = Vec::new();
    if !wa_set.is_empty() {
        for p in &procs {
            if p.exe_lower == "msedgewebview2.exe" {
                let mut cur = p.parent_pid;
                for _ in 0..6 {
                    if cur == 0 {
                        break;
                    }
                    if wa_set.contains(&cur) {
                        webview_pids.push(p.pid);
                        break;
                    }
                    match parent_map.get(&cur) {
                        Some(&next_parent) if next_parent != cur => cur = next_parent,
                        _ => break,
                    }
                }
            }
        }
    }

    (wa_pids, webview_pids)
}

pub fn count_running_whatsapp_processes() -> usize {
    let (wa_pids, wv_pids) = find_whatsapp_pids();
    wa_pids.len() + wv_pids.len()
}

pub fn close_whatsapp_processes() -> Result<(), String> {
    let (wa_pids, wv_pids) = find_whatsapp_pids();
    if wa_pids.is_empty() && wv_pids.is_empty() {
        return Ok(());
    }

    for pid in wa_pids.iter().chain(wv_pids.iter()) {
        terminate_pid(*pid);
    }

    std::thread::sleep(Duration::from_millis(600));

    // Catch any straggler processes spawned during shutdown
    let (wa_after, wv_after) = find_whatsapp_pids();
    if !wa_after.is_empty() || !wv_after.is_empty() {
        for pid in wa_after.iter().chain(wv_after.iter()) {
            terminate_pid(*pid);
        }
        std::thread::sleep(Duration::from_millis(600));
    }

    if count_running_whatsapp_processes() > 0 {
        Err("Some WhatsApp processes could not be closed. Please close WhatsApp from Task Manager and try again.".to_string())
    } else {
        Ok(())
    }
}

fn terminate_pid(pid: u32) {
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid);
        if handle != 0 {
            let _ = TerminateProcess(handle, 1);
            let _ = WaitForSingleObject(handle, 1500);
            CloseHandle(handle);
        }
    }
}

pub fn launch_whatsapp() -> Result<(), String> {
    let verb: Vec<u16> = OsString::from("open")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let uri: Vec<u16> = OsString::from("whatsapp:")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let result = unsafe {
        ShellExecuteW(
            0,
            verb.as_ptr(),
            uri.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };

    // ShellExecuteW returns > 32 on success
    if result <= 32 {
        Err("Could not launch WhatsApp automatically. Please open it from the Start menu.".to_string())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_whatsapp_exe_excludes_cleaner() {
        assert!(is_whatsapp_exe("whatsapp.exe"));
        assert!(is_whatsapp_exe("whatsapp.root.exe"));
        assert!(is_whatsapp_exe("whatsappbeta.exe"));
        assert!(is_whatsapp_exe("whatsappdesktop.exe"));
        assert!(!is_whatsapp_exe("whatsapp_clear_cache.exe"));
        assert!(!is_whatsapp_exe("whatsapp-cache-cleaner.exe"));
        assert!(!is_whatsapp_exe("whatsapp_cache_cleaner.exe"));
        assert!(!is_whatsapp_exe("msedgewebview2.exe"));
    }
}
