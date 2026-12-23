//! 通用 DLL 注入器（实验用）：把指定 DLL 用 LoadLibraryW 注入原神进程。
//! 用法: inject_dll.exe D:\path\to\probe.dll

use std::ffi::c_void;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::ptr;

type Handle = *mut c_void;
type Bool = i32;

const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
const PROCESS_ALL_ACCESS: u32 = 0x001F_0FFF;
const MEM_COMMIT: u32 = 0x1000;
const MEM_RESERVE: u32 = 0x2000;
const PAGE_READWRITE: u32 = 0x04;
const WAIT_OBJECT_0: u32 = 0;
const SW_SHOWNORMAL: i32 = 1;
const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;

#[repr(C)]
struct ProcessEntry32W {
    dw_size: u32,
    cnt_usage: u32,
    th32_process_id: u32,
    th32_default_heap_id: usize,
    th32_module_id: u32,
    cnt_threads: u32,
    th32_parent_process_id: u32,
    pc_pri_class_base: i32,
    dw_flags: u32,
    sz_exe_file: [u16; 260],
}

#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: Bool, pid: u32) -> Handle;
    fn CloseHandle(h: Handle) -> Bool;
    fn GetLastError() -> u32;
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
    fn Process32FirstW(snap: Handle, entry: *mut ProcessEntry32W) -> Bool;
    fn Process32NextW(snap: Handle, entry: *mut ProcessEntry32W) -> Bool;
    fn VirtualAllocEx(process: Handle, address: *mut c_void, size: usize, alloc_type: u32, protect: u32) -> *mut c_void;
    fn VirtualFreeEx(process: Handle, address: *mut c_void, size: usize, free_type: u32) -> Bool;
    fn WriteProcessMemory(process: Handle, base: *mut c_void, buffer: *const c_void, size: usize, written: *mut usize) -> Bool;
    fn CreateRemoteThread(process: Handle, attrs: *mut c_void, stack_size: usize, start: *mut c_void, param: *mut c_void, flags: u32, thread_id: *mut u32) -> Handle;
    fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
    fn GetExitCodeThread(thread: Handle, exit_code: *mut u32) -> Bool;
    fn GetModuleHandleW(module_name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, proc_name: *const u8) -> *mut c_void;
    fn GetModuleFileNameW(module: *mut c_void, file_name: *mut u16, size: u32) -> u32;
}

#[link(name = "shell32")]
extern "system" {
    fn IsUserAnAdmin() -> Bool;
    fn ShellExecuteW(hwnd: *mut c_void, operation: *const u16, file: *const u16, params: *const u16, dir: *const u16, show_cmd: i32) -> Handle;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn wide_to_string(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

fn exe_path() -> PathBuf {
    let mut buf = [0u16; 1024];
    let n = unsafe { GetModuleFileNameW(ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
    PathBuf::from(String::from_utf16_lossy(&buf[..n.min(buf.len())]))
}

fn log(msg: &str) {
    println!("{}", msg);
    let _ = fs::create_dir_all(r"D:\GenshinElementLed\tmp");
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(r"D:\GenshinElementLed\tmp\inject_dll.log") {
        let _ = writeln!(f, "{}", msg);
    }
}

fn relaunch_elevated() {
    let exe = exe_path();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let params = args.join(" ");
    let exe_w = wide(&exe.to_string_lossy());
    let op_w = wide("runas");
    let params_w = wide(&params);
    let h = unsafe { ShellExecuteW(ptr::null_mut(), op_w.as_ptr(), exe_w.as_ptr(), params_w.as_ptr(), ptr::null(), SW_SHOWNORMAL) };
    if h as usize > 32 {
        println!("已请求管理员权限（UAC），请点「是」...");
    } else {
        println!("请求管理员权限失败，错误码 {}", unsafe { GetLastError() });
    }
}

fn find_game_pid() -> Option<u32> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE { return None; }
        let mut pe: ProcessEntry32W = std::mem::zeroed();
        pe.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
        let mut found = None;
        if Process32FirstW(snap, &mut pe) != 0 {
            loop {
                let name = wide_to_string(&pe.sz_exe_file);
                if name.eq_ignore_ascii_case("YuanShen.exe") || name.eq_ignore_ascii_case("GenshinImpact.exe") {
                    found = Some(pe.th32_process_id);
                }
                if Process32NextW(snap, &mut pe) == 0 { break; }
            }
        }
        CloseHandle(snap);
        found
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if unsafe { IsUserAnAdmin() } == 0 {
        relaunch_elevated();
        return;
    }
    let dll_arg = match args.iter().find(|a| !a.starts_with("--")) {
        Some(a) => a.clone(),
        None => {
            log("用法: inject_dll.exe <dll路径>");
            return;
        }
    };
    let dll_path = Path::new(&dll_arg);
    if !dll_path.is_file() {
        log(&format!("找不到 DLL: {}", dll_path.display()));
        return;
    }
    let pid = match find_game_pid() {
        Some(p) => p,
        None => { log("找不到 YuanShen.exe 进程"); return; }
    };
    log(&format!("inject {} -> pid {}", dll_path.display(), pid));
    let dll_wide = wide(&dll_path.to_string_lossy());
    unsafe {
        let process = OpenProcess(PROCESS_ALL_ACCESS, 0, pid);
        if process.is_null() {
            log(&format!("OpenProcess 失败 err={}", GetLastError()));
            return;
        }
        let bytes_len = dll_wide.len() * std::mem::size_of::<u16>();
        let remote_mem = VirtualAllocEx(process, ptr::null_mut(), bytes_len, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
        if remote_mem.is_null() {
            log(&format!("VirtualAllocEx 失败 err={}", GetLastError()));
            CloseHandle(process);
            return;
        }
        if WriteProcessMemory(process, remote_mem, dll_wide.as_ptr() as *const c_void, bytes_len, ptr::null_mut()) == 0 {
            log(&format!("WriteProcessMemory 失败 err={}", GetLastError()));
            VirtualFreeEx(process, remote_mem, 0, 0x8000);
            CloseHandle(process);
            return;
        }
        let k32 = wide("kernel32.dll");
        let load_lib = GetProcAddress(GetModuleHandleW(k32.as_ptr()), b"LoadLibraryW\0".as_ptr());
        if load_lib.is_null() {
            log("找不到 LoadLibraryW");
            return;
        }
        let thread = CreateRemoteThread(process, ptr::null_mut(), 0, load_lib, remote_mem, 0, ptr::null_mut());
        if thread.is_null() {
            log(&format!("CreateRemoteThread 失败 err={}", GetLastError()));
        } else {
            let wait = WaitForSingleObject(thread, 10000);
            let mut exit_code = 0u32;
            GetExitCodeThread(thread, &mut exit_code);
            log(&format!("remote thread wait={} exit_code=0x{:X}", wait == WAIT_OBJECT_0, exit_code));
            CloseHandle(thread);
        }
        let _ = VirtualFreeEx(process, remote_mem, 0, 0x8000);
        CloseHandle(process);
    }
    log("inject done");
}