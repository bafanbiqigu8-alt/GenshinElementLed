//! 原神进程内存探测工具（实验用）
//!
//! 用途：
//!   1. 管理员权限下枚举 YuanShen.exe 模块与内存区域
//!   2. 在运行中进程里查找 IL2CPP 标准元数据头 / Avatar 相关字符串
//!   3. 扫描已知角色 ID 的连续数组，寻找队伍列表 / avatarId 候选结构
//!
//! 用法：
//!   avatar_probe.exe --pid 7756
//! 结果同时写入 D:\GenshinElementLed\tmp\avatar_probe.log

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::ptr;
use std::sync::Mutex;

type Handle = *mut c_void;
type Bool = i32;

const PROCESS_QUERY_INFORMATION: u32 = 0x0400;
const PROCESS_VM_READ: u32 = 0x0010;
const PROCESS_ALL_ACCESS: u32 = 0x001F_0FFF;
const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
const MEM_COMMIT: u32 = 0x1000;
const MEM_PRIVATE: u32 = 0x20000;
const PAGE_NOACCESS: u32 = 0x01;
const PAGE_GUARD: u32 = 0x100;
const SW_SHOWNORMAL: i32 = 1;
const MAX_USER_ADDR: u64 = 0x0000_7FFF_FFFF_FFFF;
const MAGIC: [u8; 4] = [0xAF, 0x1B, 0xB1, 0xFA];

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
struct ModuleInfo {
    base_of_dll: *mut c_void,
    size_of_image: u32,
    entry_point: *mut c_void,
}

#[repr(C)]
struct MemoryBasicInformation64 {
    base_address: u64,
    allocation_base: u64,
    allocation_protect: u32,
    _align1: u32,
    region_size: u64,
    state: u32,
    protect: u32,
    typ: u32,
    _align2: u32,
}

#[derive(Clone)]
struct Module {
    name: String,
    base: u64,
    size: u64,
}

#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: Bool, pid: u32) -> Handle;
    fn CloseHandle(h: Handle) -> Bool;
    fn GetLastError() -> u32;
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
    fn Process32FirstW(snap: Handle, entry: *mut ProcessEntry32W) -> Bool;
    fn Process32NextW(snap: Handle, entry: *mut ProcessEntry32W) -> Bool;
    fn K32EnumProcessModules(process: Handle, modules: *mut Handle, cb: u32, needed: *mut u32) -> Bool;
    fn K32GetModuleBaseNameW(process: Handle, module: Handle, buf: *mut u16, size: u32) -> u32;
    fn K32GetModuleFileNameExW(process: Handle, module: Handle, buf: *mut u16, size: u32) -> u32;
    fn K32GetModuleInformation(process: Handle, module: Handle, info: *mut ModuleInfo, cb: u32) -> Bool;
    fn VirtualQueryEx(process: Handle, addr: *const c_void, mbi: *mut MemoryBasicInformation64, len: usize) -> usize;
    fn ReadProcessMemory(process: Handle, base: *const c_void, buf: *mut c_void, size: usize, read: *mut usize) -> Bool;
    fn GetModuleFileNameW(module: *mut c_void, buf: *mut u16, size: u32) -> u32;
}

#[link(name = "shell32")]
extern "system" {
    fn IsUserAnAdmin() -> Bool;
    fn ShellExecuteW(hwnd: *mut c_void, op: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> Handle;
}

static LOG: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn init_log() {
    let dir = PathBuf::from(r"D:\GenshinElementLed\tmp");
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("avatar_probe.log");
    if let Ok(f) = OpenOptions::new().create(true).write(true).truncate(true).open(path) {
        if let Ok(mut g) = LOG.lock() {
            *g = Some(f);
        }
    }
}

fn log(msg: &str) {
    println!("{}", msg);
    if let Ok(mut g) = LOG.lock() {
        if let Some(f) = g.as_mut() {
            let _ = writeln!(f, "{}", msg);
            let _ = f.flush();
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn exe_path() -> PathBuf {
    let mut buf = [0u16; 1024];
    let n = unsafe { GetModuleFileNameW(ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
    PathBuf::from(String::from_utf16_lossy(&buf[..n.min(buf.len())]))
}

fn wide_to_string(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

fn relaunch_elevated() {
    let exe = exe_path();
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if !args.iter().any(|a| a == "--elevated-run") {
        args.push("--elevated-run".into());
    }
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
        if snap == (-1isize as Handle) {
            return None;
        }
        let mut pe: ProcessEntry32W = std::mem::zeroed();
        pe.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
        let mut found = None;
        if Process32FirstW(snap, &mut pe) != 0 {
            loop {
                let name = wide_to_string(&pe.sz_exe_file);
                if name.eq_ignore_ascii_case("YuanShen.exe") || name.eq_ignore_ascii_case("GenshinImpact.exe") {
                    found = Some(pe.th32_process_id);
                }
                if Process32NextW(snap, &mut pe) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        found
    }
}

fn list_modules(process: Handle) -> Vec<Module> {
    let mut out = Vec::new();
    unsafe {
        let mut mods: [Handle; 2048] = [ptr::null_mut(); 2048];
        let mut needed = 0u32;
        if K32EnumProcessModules(process, mods.as_mut_ptr(), (mods.len() * std::mem::size_of::<Handle>()) as u32, &mut needed) == 0 {
            log(&format!("  [warn] K32EnumProcessModules failed, GetLastError={}", GetLastError()));
            return out;
        }
        let count = (needed as usize / std::mem::size_of::<Handle>()).min(mods.len());
        for &m in &mods[..count] {
            if m.is_null() {
                continue;
            }
            let mut name_buf = [0u16; 260];
            let n = K32GetModuleFileNameExW(process, m, name_buf.as_mut_ptr(), name_buf.len() as u32);
            let name = if n > 0 {
                String::from_utf16_lossy(&name_buf[..n as usize])
            } else {
                let bn = K32GetModuleBaseNameW(process, m, name_buf.as_mut_ptr(), name_buf.len() as u32);
                String::from_utf16_lossy(&name_buf[..bn as usize])
            };
            let mut info: ModuleInfo = std::mem::zeroed();
            if K32GetModuleInformation(process, m, &mut info, std::mem::size_of::<ModuleInfo>() as u32) != 0 {
                out.push(Module { name, base: info.base_of_dll as u64, size: info.size_of_image as u64 });
            }
        }
    }
    out
}

fn module_at(modules: &[Module], addr: u64) -> String {
    for m in modules {
        if addr >= m.base && addr < m.base + m.size {
            let short = m.name.rsplit('\\').next().unwrap_or(&m.name);
            return format!("{} + 0x{:X}", short, addr - m.base);
        }
    }
    String::new()
}

fn region_tag(mbi: &MemoryBasicInformation64) -> String {
    let protect = match mbi.protect & 0xFF {
        0x01 => "NOACCESS",
        0x02 => "R",
        0x04 => "RW",
        0x08 => "WC",
        0x10 => "X",
        0x20 => "RX",
        0x40 => "RWX",
        0x80 => "WCX",
        _ => "?",
    };
    let typ = match mbi.typ {
        0x1000000 => "IMG",
        0x20000 => "PRIV",
        0x40000 => "MAP",
        _ => "?",
    };
    format!("{protect}/{}", typ)
}

fn readable(mbi: &MemoryBasicInformation64) -> bool {
    if mbi.state != MEM_COMMIT {
        return false;
    }
    if mbi.protect & (PAGE_NOACCESS | PAGE_GUARD) != 0 {
        return false;
    }
    (mbi.protect & 0xFF) != 0x01
}

fn writable(mbi: &MemoryBasicInformation64) -> bool {
    matches!(mbi.protect & 0xFF, 0x04 | 0x08 | 0x40 | 0x80)
}

fn regex_find_all(hay: &[u8], needle: &[u8], base: u64, limit: usize, out: &mut Vec<u64>) {
    if needle.is_empty() || out.len() >= limit {
        return;
    }
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        if &hay[i..i + needle.len()] == needle {
            out.push(base + i as u64);
            if out.len() >= limit {
                return;
            }
            i += needle.len();
        } else {
            i += 1;
        }
    }
}

fn main() {
    init_log();
    log("=== avatar_probe start ===");

    if unsafe { IsUserAnAdmin() } == 0 {
        relaunch_elevated();
        return;
    }

    let args: Vec<String> = std::env::args().collect();
    let mut pid_arg: Option<u32> = None;
    let mut dump_addrs: Vec<u64> = Vec::new();
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--pid" && i + 1 < args.len() {
            pid_arg = args[i + 1].parse().ok();
            i += 2;
        } else if args[i] == "--dump" && i + 1 < args.len() {
            for part in args[i + 1].split(',') {
                let t = part.trim().trim_start_matches("0x").trim_start_matches("0X");
                if let Ok(v) = u64::from_str_radix(t, 16) {
                    dump_addrs.push(v);
                }
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    let pid = match pid_arg.or_else(find_game_pid) {
        Some(p) => p,
        None => {
            log("未找到 YuanShen.exe 进程");
            return;
        }
    };
    log(&format!("target pid = {}", pid));

    let mut process = unsafe { OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid) };
    if process.is_null() {
        log(&format!("OpenProcess(QUERY|VM_READ) failed err={}，改试 PROCESS_ALL_ACCESS", unsafe { GetLastError() }));
        process = unsafe { OpenProcess(PROCESS_ALL_ACCESS, 0, pid) };
    }
    if process.is_null() {
        log(&format!("OpenProcess 彻底失败 err={}", unsafe { GetLastError() }));
        return;
    }

    let modules = list_modules(process);
    log(&format!("modules count = {}", modules.len()));
    for m in &modules {
        let short = m.name.rsplit('\\').next().unwrap_or(&m.name);
        log(&format!("  module {:?} base=0x{:X} size=0x{:X} ({:.1} MB)", short, m.base, m.size, m.size as f64 / 1048576.0));
    }

    if !dump_addrs.is_empty() {
        for a in &dump_addrs {
            dump_context(process, *a, "manual", 2048, 2048, "manual");
        }
        log("=== dump mode done ===");
        unsafe { CloseHandle(process); }
        return;
    }

    // 角色 ID 列表
    let ids_path = PathBuf::from(r"D:\GenshinElementLed\tmp\avatar_ids.txt");
    let mut ids: HashSet<u32> = HashSet::new();
    if let Ok(text) = fs::read_to_string(&ids_path) {
        for line in text.lines() {
            if let Ok(v) = line.trim().parse::<u32>() {
                ids.insert(v);
            }
        }
    }
    log(&format!("loaded {} avatar ids from {:?}", ids.len(), ids_path));

    let patterns: [&str; 6] = [
        "AvatarManager", "avatarId", "global-metadata.dat", "AvatarData",
        "il2cpp_domain", "team1AvatarIdList",
    ];
    let mut str_hits: HashMap<String, Vec<(u64, String)>> = HashMap::new();
    for p in patterns {
        str_hits.insert(p.to_string(), Vec::new());
    }
    let mut magic_hits: Vec<(u64, String)> = Vec::new();

    // 角色 ID 命中候选
    // 每个候选窗口：起始地址、区域标签、命中数量、窗口内 int 列表
    let mut id_candidates: Vec<(u64, String, usize, Vec<u32>)> = Vec::new();
    let mut id_windows: HashSet<u64> = HashSet::new();
    let mut id_hit_counts: HashMap<u32, usize> = HashMap::new();
    let mut id_hit_samples: HashMap<u32, Vec<(u64, Vec<u32>)>> = HashMap::new();
    let mut scanned_bytes: u64 = 0;
    let mut scanned_regions: u32 = 0;

    unsafe {
        let mut addr: u64 = 0x10000;
        let mut mbi: MemoryBasicInformation64 = std::mem::zeroed();
        let mut last_progress: u64 = 0;
        let mut fail_streak = 0;
        while addr < MAX_USER_ADDR {
            let q = VirtualQueryEx(process, addr as *const c_void, &mut mbi, std::mem::size_of::<MemoryBasicInformation64>());
            if q == 0 {
                fail_streak += 1;
                addr += 0x10000;
                if fail_streak > 16 {
                    log(&format!("VirtualQueryEx failed at 0x{:X}, stop", addr));
                    break;
                }
                continue;
            }
            fail_streak = 0;
            let base = mbi.base_address;
            let size = mbi.region_size;
            if size == 0 {
                break;
            }
            let next = base.saturating_add(size);
            if !readable(&mbi) || mbi.typ != MEM_PRIVATE || !writable(&mbi) {
                addr = next.max(addr + 0x1000);
                continue;
            }
            if size > 1024 * 1024 * 1024 {
                log(&format!("  [skip] huge private region 0x{:X} size {:.0} MB [{}]", base, size as f64 / 1048576.0, region_tag(&mbi)));
                addr = next.max(addr + 0x1000);
                continue;
            }
            // 按 4MB 逐块读取
            let tag = region_tag(&mbi);
            scanned_regions += 1;
            let mut off: u64 = 0;
            const CHUNK: usize = 4 * 1024 * 1024;
            let mut region_failed = false;
            while off < size {
                let chunk_len = ((size - off) as usize).min(CHUNK);
                let chunk_addr = base + off;
                let mut buf = vec![0u8; chunk_len];
                let mut got: usize = 0;
                let ok = ReadProcessMemory(process, chunk_addr as *const c_void, buf.as_mut_ptr() as *mut c_void, chunk_len, &mut got);
                if ok == 0 || got == 0 {
                    // 逐 64KB 尝试，遇到不可读页跳过
                    let mut sub: u64 = 0;
                    let mut any = false;
                    while sub < chunk_len as u64 {
                        let sub_len = ((chunk_len as u64 - sub) as usize).min(64 * 1024);
                        let mut sbuf = vec![0u8; sub_len];
                        let mut sgot: usize = 0;
                        if ReadProcessMemory(process, (chunk_addr + sub) as *const c_void, sbuf.as_mut_ptr() as *mut c_void, sub_len, &mut sgot) != 0 && sgot > 0 {
                            any = true;
                            // 这里为了简化，小块不做深度扫描，只扫描前半部分关键模式
                            scan_buffer(chunk_addr + sub, &sbuf[..sgot], &tag, &modules, &patterns, &ids, &mut str_hits, &mut magic_hits, &mut id_candidates, &mut id_windows, &mut id_hit_counts, &mut id_hit_samples, &mut scanned_bytes);
                        }
                        sub += sub_len as u64;
                    }
                    if !any {
                        region_failed = true;
                    }
                    off += chunk_len as u64;
                    continue;
                }
                scan_buffer(chunk_addr, &buf[..got], &tag, &modules, &patterns, &ids, &mut str_hits, &mut magic_hits, &mut id_candidates, &mut id_windows, &mut id_hit_counts, &mut id_hit_samples, &mut scanned_bytes);
                off += got as u64;
                if (scanned_bytes - last_progress) > 64 * 1024 * 1024 {
                    last_progress = scanned_bytes;
                    log(&format!("  ... scanned {:.0} MB, current 0x{:X} [{}], regions={}, candidates={}", scanned_bytes as f64 / 1048576.0, chunk_addr, tag, scanned_regions, id_candidates.len()));
                }
            }
            let _ = region_failed;
            addr = next.max(addr + 0x1000);
        }
    }

    log(&format!("scan done: {} regions, {:.0} MB", scanned_regions, scanned_bytes as f64 / 1048576.0));

    log("\n=== IL2CPP metadata magic AF 1B B1 FA hits ===");
    for (a, where_) in magic_hits.iter().take(40) {
        log(&format!("  magic @ 0x{:X} {}", a, where_));
    }
    log(&format!("magic total = {}", magic_hits.len()));

    log("\n=== string hits ===");
    for p in patterns {
        let v = &str_hits[p];
        log(&format!("  [{}] hits={}", p, v.len()));
        for (a, where_) in v.iter().take(12) {
            log(&format!("      0x{:X} {}", a, where_));
        }
    }

    // 对关键字符串命中做上下文转储
    let mut dump_count = 0;
    for p in ["AvatarManager", "AvatarData", "avatarId"] {
        if let Some(v) = str_hits.get(p) {
            for (a, _) in v.iter().take(3) {
                dump_context(process, *a, p, 2048, 2048, p);
                dump_count += 1;
                if dump_count >= 6 {
                    break;
                }
            }
        }
        if dump_count >= 6 {
            break;
        }
    }

    log("\n=== single avatar-id hit stats ===");
    let mut pairs: Vec<(u32, usize)> = id_hit_counts.iter().map(|(k, v)| (*k, *v)).collect();
    pairs.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let total_hits: usize = pairs.iter().map(|x| x.1).sum();
    log(&format!("distinct ids hit = {}, total hits = {}", pairs.len(), total_hits));
    for (id, cnt) in pairs.iter().take(30) {
        log(&format!("  id {} hits={}", id, cnt));
        if let Some(samples) = id_hit_samples.get(id) {
            for (a, vals) in samples.iter().take(3) {
                let vs: Vec<String> = vals.iter().map(|v| {
                    if ids.contains(v) { format!("*{}", v) } else { format!("{}", v) }
                }).collect();
                log(&format!("      0x{:X} [{}]", a, vs.join(", ")));
            }
        }
    }

    log("\n=== avatar-id candidate windows (>=3 known ids in 24 ints) ===");
    let mut packed4 = 0;
    for (a, tag, cnt, vals) in &id_candidates {
        if *cnt >= 4 {
            // 检查是否存在连续4个都在集合内
            let mut run = 0;
            for v in vals {
                if ids.contains(v) { run += 1; } else { run = 0; }
                if run >= 4 { packed4 += 1; break; }
            }
        }
        let _ = (a, tag);
    }
    log(&format!("candidates total = {}, packed4-like = {}", id_candidates.len(), packed4));
    let mut shown = 0;
    for (a, tag, cnt, vals) in id_candidates.iter().filter(|x| x.2 >= 4).take(160) {
        let where_ = module_at(&modules, *a);
        let vals_str: Vec<String> = vals.iter().map(|v| {
            if ids.contains(v) { format!("*{}", v) } else { format!("{}", v) }
        }).collect();
        log(&format!("  0x{:X} [{}] {} hits={} ints=[{}]", a, tag, where_, cnt, vals_str.join(", ")));
        shown += 1;
    }
    if shown == 0 {
        for (a, tag, cnt, vals) in id_candidates.iter().take(120) {
            let where_ = module_at(&modules, *a);
            let vals_str: Vec<String> = vals.iter().map(|v| if ids.contains(v) { format!("*{}", v) } else { format!("{}", v) }).collect();
            log(&format!("  0x{:X} [{}] {} hits={} ints=[{}]", a, tag, where_, cnt, vals_str.join(", ")));
        }
    }

    log("=== avatar_probe done ===");
    unsafe { CloseHandle(process); }
}

unsafe fn read_mem(process: Handle, addr: u64, len: usize) -> Option<(Vec<u8>, u64)> {
    let mut buf = vec![0u8; len];
    let mut got: usize = 0;
    let ok = ReadProcessMemory(process, addr as *const c_void, buf.as_mut_ptr() as *mut c_void, len, &mut got);
    if ok != 0 && got > 0 {
        buf.truncate(got);
        Some((buf, addr))
    } else {
        None
    }
}

fn extract_strings(data: &[u8], base: u64) -> Vec<(u64, String)> {
    let mut out = Vec::new();
    // ASCII
    let mut i = 0;
    while i < data.len() {
        if (0x20..0x7F).contains(&data[i]) {
            let start = i;
            while i < data.len() && ((0x20..0x7F).contains(&data[i]) || data[i] == b'\t') {
                i += 1;
            }
            if i - start >= 4 {
                let s: String = data[start..i].iter().map(|&b| b as char).collect();
                out.push((base + start as u64, s));
            }
        } else {
            i += 1;
        }
    }
    // UTF-16LE（只取 ASCII 范围字符）
    let mut i = 0;
    while i + 1 < data.len() {
        if (0x20..0x7F).contains(&data[i]) && data[i + 1] == 0 {
            let start = i;
            let mut s = String::new();
            while i + 1 < data.len() && (0x20..0x7F).contains(&data[i]) && data[i + 1] == 0 {
                s.push(data[i] as char);
                i += 2;
            }
            if s.len() >= 4 {
                out.push((base + start as u64, format!("[UTF16] {}", s)));
            }
        } else {
            i += 1;
        }
    }
    out.sort_by_key(|x| x.0);
    out
}

fn dump_context(process: Handle, addr: u64, label: &str, before: u64, after: u64, save_prefix: &str) {
    let start = addr.saturating_sub(before) & !0xF;
    let len = (before + after + 16) as usize;
    unsafe {
        if let Some((buf, base)) = read_mem(process, start, len) {
            let dir = PathBuf::from(r"D:\GenshinElementLed\tmp\probe_ctx");
            let _ = fs::create_dir_all(&dir);
            let path = dir.join(format!("{}_{:X}.bin", save_prefix, addr));
            let _ = fs::write(&path, &buf);
            log(&format!("\n--- context around {} @ 0x{:X} (saved {} bytes to {}) ---", label, addr, buf.len(), path.display()));
            let strs = extract_strings(&buf, base);
            let mut count = 0;
            for (a, s) in strs {
                let rel = if a >= addr { format!("+0x{:X}", a - addr) } else { format!("-0x{:X}", addr - a) };
                log(&format!("  0x{:X} ({}) {}", a, rel, s.chars().take(160).collect::<String>()));
                count += 1;
                if count >= 80 {
                    log("  ... (more strings omitted)");
                    break;
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn scan_buffer(
    addr: u64,
    buf: &[u8],
    tag: &str,
    modules: &[Module],
    patterns: &[&str],
    ids: &HashSet<u32>,
    str_hits: &mut HashMap<String, Vec<(u64, String)>>,
    magic_hits: &mut Vec<(u64, String)>,
    id_candidates: &mut Vec<(u64, String, usize, Vec<u32>)>,
    id_windows: &mut HashSet<u64>,
    id_hit_counts: &mut HashMap<u32, usize>,
    id_hit_samples: &mut HashMap<u32, Vec<(u64, Vec<u32>)>>,
    scanned_bytes: &mut u64,
) {
    *scanned_bytes += buf.len() as u64;

    // magic
    if magic_hits.len() < 40 {
        let mut tmp = Vec::new();
        regex_find_all(buf, &MAGIC, addr, 40 - magic_hits.len(), &mut tmp);
        for a in tmp {
            let w = module_at(modules, a);
            magic_hits.push((a, w));
        }
    }

    // strings UTF-8 / UTF-16LE
    if !patterns.is_empty() {
        for p in patterns {
            let arr = str_hits.get_mut(*p).unwrap();
            if arr.len() >= 40 {
                continue;
            }
            // UTF-8
            let mut tmp = Vec::new();
            regex_find_all(buf, p.as_bytes(), addr, 12, &mut tmp);
            for a in tmp {
                let w = module_at(modules, a);
                let w = if w.is_empty() { format!("[{}]", tag) } else { w };
                arr.push((a, w));
                if arr.len() >= 40 { break; }
            }
            if arr.len() >= 40 { continue; }
            // UTF-16LE
            let utf16: Vec<u8> = p.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
            let mut tmp2 = Vec::new();
            regex_find_all(buf, &utf16, addr, 12, &mut tmp2);
            for a in tmp2 {
                let w = module_at(modules, a);
                let w = if w.is_empty() { format!("[{}]", tag) } else { w };
                arr.push((a, w));
                if arr.len() >= 40 { break; }
            }
        }
    }

    // avatar ids：仅从 4 字节对齐处扫描
    if ids.is_empty() {
        return;
    }
    let align = (4 - (addr % 4) as usize) % 4;
    if buf.len() < align + 16 {
        return;
    }
    let mut pos = align;
    let limit = buf.len().saturating_sub(4);
    while pos <= limit {
        let v = u32::from_le_bytes([buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]]);
        if ids.contains(&v) {
            *id_hit_counts.entry(v).or_insert(0) += 1;
            let smp = id_hit_samples.entry(v).or_default();
            if smp.len() < 12 {
                let s = (pos.saturating_sub(32)) & !3;
                let e = (pos + 128).min(buf.len() - (buf.len() % 4));
                let mut ctx = Vec::new();
                let mut q = s;
                while q + 4 <= e {
                    ctx.push(u32::from_le_bytes([buf[q], buf[q + 1], buf[q + 2], buf[q + 3]]));
                    q += 4;
                }
                smp.push((addr + pos as u64, ctx));
            }
            let win_bytes = 96usize; // 24 ints
            let end = (pos + win_bytes).min(buf.len() - (buf.len() % 4));
            let mut vals = Vec::new();
            let mut setcnt: HashSet<u32> = HashSet::new();
            let mut q = pos;
            while q + 4 <= end {
                let x = u32::from_le_bytes([buf[q], buf[q + 1], buf[q + 2], buf[q + 3]]);
                vals.push(x);
                if ids.contains(&x) { setcnt.insert(x); }
                q += 4;
            }
            if setcnt.len() >= 3 {
                let a = addr + pos as u64;
                // 合并邻近起点：检查前面 64 字节内是否已有候选（O(1)）
                let mut near = false;
                let mut d = 4u64;
                while d <= 64 {
                    if a >= d && id_windows.contains(&(a - d)) {
                        near = true;
                        break;
                    }
                    d += 4;
                }
                if !near && id_candidates.len() < 2000 {
                    id_windows.insert(a);
                    let w = module_at(modules, a);
                    let full_tag = if w.is_empty() { tag.to_string() } else { w };
                    id_candidates.push((a, full_tag, setcnt.len(), vals));
                }
            }
            pos += 4;
        } else {
            pos += 4;
        }
    }
}