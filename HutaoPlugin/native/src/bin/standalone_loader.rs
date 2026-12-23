//! 独立加载器：不依赖胡桃工具箱，自己找原神进程并注入 GenshinElementLedHook.dll。
//!
//! 用法：
//!   GenshinElementLedLoader.exe          常驻监视：原神启动后自动注入（游戏重启会重新注入）
//!   GenshinElementLedLoader.exe --once   只对当前已运行的原神注入一次后退出
//!
//! 需要管理员权限（会自己弹 UAC 提权）。注入逻辑与胡桃插件里的 RemoteInjector 一致：
//! OpenProcess -> VirtualAllocEx -> WriteProcessMemory -> CreateRemoteThread(LoadLibraryW)。

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::ptr;
use std::time::{Duration, Instant};

type Handle = *mut c_void;
type Bool = i32;

const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;
const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
const PROCESS_ALL_ACCESS: u32 = 0x001F_0FFF;
const PROCESS_QUERY_INFORMATION: u32 = 0x0400;
const PROCESS_VM_READ: u32 = 0x0010;
const MEM_COMMIT: u32 = 0x1000;
const MEM_RESERVE: u32 = 0x2000;
const MEM_RELEASE: u32 = 0x8000;
const PAGE_READWRITE: u32 = 0x04;
const WAIT_OBJECT_0: u32 = 0;
const ERROR_ALREADY_EXISTS: u32 = 183;
const SW_SHOWNORMAL: i32 = 1;
const DLL_NAME: &str = "GenshinElementLedHook.dll";
const GAME_NAMES: [&str; 2] = ["YuanShen.exe", "GenshinImpact.exe"];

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

#[repr(C)]
struct SystemTime {
    w_year: u16,
    w_month: u16,
    w_day_of_week: u16,
    w_day: u16,
    w_hour: u16,
    w_minute: u16,
    w_second: u16,
    w_milliseconds: u16,
}

#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(desired_access: u32, inherit_handle: Bool, process_id: u32) -> Handle;
    fn CloseHandle(handle: Handle) -> Bool;
    fn CreateToolhelp32Snapshot(flags: u32, process_id: u32) -> Handle;
    fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry32W) -> Bool;
    fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry32W) -> Bool;
    fn VirtualAllocEx(process: Handle, address: *mut c_void, size: usize, alloc_type: u32, protect: u32) -> *mut c_void;
    fn VirtualFreeEx(process: Handle, address: *mut c_void, size: usize, free_type: u32) -> Bool;
    fn WriteProcessMemory(process: Handle, base: *mut c_void, buffer: *const c_void, size: usize, written: *mut usize) -> Bool;
    fn CreateRemoteThread(process: Handle, attrs: *mut c_void, stack_size: usize, start: *mut c_void, param: *mut c_void, flags: u32, thread_id: *mut u32) -> Handle;
    fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
    fn GetExitCodeThread(thread: Handle, exit_code: *mut u32) -> Bool;
    fn GetModuleHandleW(module_name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, proc_name: *const u8) -> *mut c_void;
    fn GetModuleFileNameW(module: *mut c_void, file_name: *mut u16, size: u32) -> u32;
    fn K32EnumProcessModules(process: Handle, modules: *mut Handle, cb: u32, needed: *mut u32) -> Bool;
    fn K32GetModuleBaseNameW(process: Handle, module: Handle, base_name: *mut u16, size: u32) -> u32;
    fn CreateMutexW(attrs: *mut c_void, initial_owner: Bool, name: *const u16) -> Handle;
    fn GetLastError() -> u32;
    fn GetLocalTime(st: *mut SystemTime);
    fn SetConsoleOutputCP(code_page: u32) -> Bool;
    fn Sleep(ms: u32);
}

#[link(name = "shell32")]
extern "system" {
    fn IsUserAnAdmin() -> Bool;
    fn ShellExecuteW(hwnd: *mut c_void, operation: *const u16, file: *const u16, params: *const u16, dir: *const u16, show_cmd: i32) -> Handle;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn exe_path() -> PathBuf {
    let mut buf = [0u16; 1024];
    let n = unsafe { GetModuleFileNameW(ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
    PathBuf::from(String::from_utf16_lossy(&buf[..n.min(buf.len())]))
}

fn local_date_dir() -> PathBuf {
    match std::env::var("LOCALAPPDATA") {
        Ok(v) => PathBuf::from(v).join("SnapHutaoRemastered"),
        Err(_) => PathBuf::from("."),
    }
}

fn timestamp() -> String {
    let mut st: SystemTime = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut st) };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        st.w_year, st.w_month, st.w_day, st.w_hour, st.w_minute, st.w_second, st.w_milliseconds
    )
}

fn log_line(msg: &str) {
    let dir = local_date_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("GenshinElementLed.loader.log");
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "[{}] [pid {}] {}", timestamp(), std::process::id(), msg);
    }
}

fn log(msg: &str) {
    println!("{}", msg);
    log_line(msg);
}

fn is_elevated() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

fn relaunch_elevated() {
    let exe = exe_path();
    let args: Vec<String> = std::env::args()
        .skip(1)
        .map(|a| if a.contains(' ') { format!("\"{}\"", a) } else { a })
        .collect();
    let exe_w = wide(&exe.to_string_lossy());
    let op_w = wide("runas");
    let params = args.join(" ");
    let params_w = wide(&params);
    let h = unsafe {
        ShellExecuteW(ptr::null_mut(), op_w.as_ptr(), exe_w.as_ptr(), params_w.as_ptr(), ptr::null(), SW_SHOWNORMAL)
    };
    if h as usize > 32 {
        println!("已请求管理员权限，请在弹出的 UAC 窗口点「是」...");
    } else {
        println!("请求管理员权限失败（UAC 被取消？），错误码 {}", unsafe { GetLastError() });
        std::process::exit(1);
    }
}

fn list_game_processes() -> Vec<(u32, String)> {
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut pe: ProcessEntry32W = std::mem::zeroed();
        pe.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
        if Process32FirstW(snap, &mut pe) != 0 {
            loop {
                let name = wide_to_string(&pe.sz_exe_file);
                if GAME_NAMES.iter().any(|g| g.eq_ignore_ascii_case(&name)) {
                    out.push((pe.th32_process_id, name));
                }
                if Process32NextW(snap, &mut pe) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    out
}

fn wide_to_string(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

fn module_loaded(pid: u32, dll_name: &str) -> bool {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
        if process.is_null() {
            return false;
        }
        let mut modules: [Handle; 1024] = [ptr::null_mut(); 1024];
        let mut needed = 0u32;
        let ok = K32EnumProcessModules(
            process,
            modules.as_mut_ptr(),
            (modules.len() * std::mem::size_of::<Handle>()) as u32,
            &mut needed,
        );
        let mut found = false;
        if ok != 0 {
            let count = (needed as usize / std::mem::size_of::<Handle>()).min(modules.len());
            for m in modules.iter().take(count) {
                let mut buf = [0u16; 260];
                let n = K32GetModuleBaseNameW(process, *m, buf.as_mut_ptr(), buf.len() as u32) as usize;
                if n > 0 && wide_to_string(&buf[..n]).eq_ignore_ascii_case(dll_name) {
                    found = true;
                    break;
                }
            }
        }
        CloseHandle(process);
        found
    }
}

fn inject_dll(pid: u32, dll_path: &Path) -> Result<(), String> {
    if !dll_path.is_file() {
        return Err(format!("找不到注入模块: {}", dll_path.display()));
    }
    let dll_wide = wide(&dll_path.to_string_lossy());
    unsafe {
        let process = OpenProcess(PROCESS_ALL_ACCESS, 0, pid);
        if process.is_null() {
            let e = GetLastError();
            return Err(format!("OpenProcess 失败 (win32={})，请确认已用管理员权限运行且游戏未退出", e));
        }

        let mut result: Result<(), String> = Ok(());
        let mut remote_thread: Handle = ptr::null_mut();

        let bytes_len = dll_wide.len() * std::mem::size_of::<u16>();
        let remote_mem = VirtualAllocEx(process, ptr::null_mut(), bytes_len, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
        if remote_mem.is_null() {
            result = Err(format!("VirtualAllocEx 失败 (win32={})", GetLastError()));
        } else if WriteProcessMemory(process, remote_mem, dll_wide.as_ptr() as *const c_void, bytes_len, ptr::null_mut()) == 0 {
            result = Err(format!("WriteProcessMemory 失败 (win32={})", GetLastError()));
        } else {
            let k32 = wide("kernel32.dll");
            let load_lib = GetProcAddress(GetModuleHandleW(k32.as_ptr()), b"LoadLibraryW\0".as_ptr());
            if load_lib.is_null() {
                result = Err(format!("找不到 LoadLibraryW (win32={})", GetLastError()));
            } else {
                remote_thread = CreateRemoteThread(process, ptr::null_mut(), 0, load_lib, remote_mem, 0, ptr::null_mut());
                if remote_thread.is_null() {
                    result = Err(format!("CreateRemoteThread 失败 (win32={})", GetLastError()));
                } else {
                    let wait = WaitForSingleObject(remote_thread, 5000);
                    if wait != WAIT_OBJECT_0 {
                        result = Err("等待远程线程超时".to_string());
                    } else {
                        let mut exit_code = 0u32;
                        if GetExitCodeThread(remote_thread, &mut exit_code) != 0 && exit_code == 0 {
                            result = Err("远程 LoadLibraryW 返回 0（DLL 加载失败，可能架构不符或缺少依赖）".to_string());
                        } else if !module_loaded(pid, DLL_NAME) {
                            result = Err("远程线程已结束但进程模块列表里看不到注入模块".to_string());
                        }
                    }
                }
            }
        }

        if !remote_thread.is_null() {
            CloseHandle(remote_thread);
        }
        if !remote_mem.is_null() {
            VirtualFreeEx(process, remote_mem, 0, MEM_RELEASE);
        }
        CloseHandle(process);
        result
    }
}

fn main() {
    unsafe { SetConsoleOutputCP(65001) };
    if std::env::args().any(|a| a == "--help" || a == "-h" || a == "/?") {
        println!("GenshinElementLedLoader 1.0.0");
        println!("用法:");
        println!("  GenshinElementLedLoader.exe          常驻监视，原神启动/重启后自动注入");
        println!("  GenshinElementLedLoader.exe --once   只检查并注入当前已运行的原神，然后退出");
        println!("需要管理员权限（会自动弹 UAC）。{} 需与本程序放在同一目录。", DLL_NAME);
        return;
    }
    let once = std::env::args().any(|a| a == "--once" || a == "--inject");

    if !is_elevated() {
        relaunch_elevated();
        return;
    }

    // 单实例（只约束加载器本身，不影响游戏内 DLL）
    let mutex_name = wide("Local\\GenshinElementLedLoader_v1");
    let _mutex = unsafe { CreateMutexW(ptr::null_mut(), 0, mutex_name.as_ptr()) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        println!("已经有一个 GenshinElementLedLoader 在运行了，无需重复启动。");
        return;
    }

    let exe_dir = exe_path().parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    let dll_path = exe_dir.join(DLL_NAME);
    if !dll_path.is_file() {
        let msg = format!("找不到 {}，请确认它和本程序在同一目录。", DLL_NAME);
        println!("{}", msg);
        log_line(&msg);
        if once {
            std::process::exit(1);
        }
        return;
    }

    println!("=== 原神元素灯效 独立加载器 ===");
    println!("注入模块: {}", dll_path.display());
    println!("配置/日志目录: {}", local_date_dir().display());
    if !once {
        println!("保持本窗口运行即可：原神启动后会自动注入，游戏重启后也会自动重新注入。");
        println!("（注入成功后可以关掉本窗口，但游戏下次重启后需要重新运行它）");
    }
    log_line("独立加载器启动");

    let mut confirmed: HashSet<u32> = HashSet::new();
    let mut pending: HashMap<u32, Instant> = HashMap::new();
    let mut last_found_empty = false;

    loop {
        let games = list_game_processes();
        if games.is_empty() && !last_found_empty {
            println!("未检测到原神，等待 {} / {} 启动...", GAME_NAMES[0], GAME_NAMES[1]);
            last_found_empty = true;
        }
        if !games.is_empty() {
            last_found_empty = false;
        }

        let alive: HashSet<u32> = games.iter().map(|(pid, _)| *pid).collect();
        confirmed.retain(|p| alive.contains(p));
        pending.retain(|p, _| alive.contains(p));

        let mut any_new = false;
        for (pid, name) in &games {
            if confirmed.contains(pid) {
                continue;
            }
            if module_loaded(*pid, DLL_NAME) {
                confirmed.insert(*pid);
                let msg = format!("{} (pid {}) 已加载 {}，无需重复注入", name, pid, DLL_NAME);
                log(&msg);
                any_new = true;
                continue;
            }
            // 失败后最多每 3 秒重试一次
            if let Some(t) = pending.get(pid) {
                if t.elapsed() < Duration::from_secs(3) {
                    continue;
                }
            }
            let msg = format!("发现 {} (pid {})，正在注入...", name, pid);
            println!("{}", msg);
            log_line(&msg);
            pending.insert(*pid, Instant::now());
            match inject_dll(*pid, &dll_path) {
                Ok(()) => {
                    confirmed.insert(*pid);
                    pending.remove(pid);
                    let msg = format!("已向 {} (pid {}) 注入 {}，识别与灯控已在游戏内运行", name, pid, DLL_NAME);
                    log(&msg);
                    any_new = true;
                }
                Err(e) => {
                    let msg = format!("注入 {} (pid {}) 失败: {}", name, pid, e);
                    println!("{}", msg);
                    log_line(&msg);
                }
            }
        }

        if once {
            if games.is_empty() {
                println!("未检测到运行中的原神进程。");
                std::process::exit(2);
            }
            let all_ok = games.iter().all(|(pid, _)| confirmed.contains(pid));
            std::process::exit(if all_ok { 0 } else { 1 });
        }

        let _ = any_new;
        unsafe { Sleep(500) };
    }
}