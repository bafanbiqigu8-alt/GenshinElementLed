//! 进程内指针扫描 DLL v7
//! 读取 tmp\ptr_targets.txt（每行：0xLO 0xHI [注释]），全量扫描私有 RW 内存中
//! 落在任一 [LO,HI] 区间的 8 字节指针值，结果写入 tmp\ptr_scan.txt。

use std::ffi::c_void;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;

type Handle = *mut c_void;
type Bool = i32;
const MEM_COMMIT: u32 = 0x1000;
const PAGE_NOACCESS: u32 = 0x01;
const PAGE_GUARD: u32 = 0x100;
const MAX_USER_ADDR: u64 = 0x0000_7FFF_FFFF_FFFF;
const MAX_RESULTS: usize = 5000;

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

struct Meta {
    raw: Metalist,
}
struct Metalist {
    start: u64,
    end: u64,
    label: String,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> Handle;
    fn VirtualQuery(addr: *const c_void, mbi: *mut MemoryBasicInformation64, len: usize) -> usize;
    fn ReadProcessMemory(process: Handle, base: *const c_void, buf: *mut c_void, size: usize, read: *mut usize) -> Bool;
}

fn readable_writable(mbi: &MemoryBasicInformation64) -> bool {
    if !(mbi.state == MEM_COMMIT && mbi.typ == 0x20000 && (mbi.protect & (PAGE_NOACCESS | PAGE_GUARD)) == 0) {
        return false;
    }
    matches!(mbi.protect & 0xFF, 0x04 | 0x08 | 0x40 | 0x80)
}

fn main_scan() {
    let dir = PathBuf::from(r"D:\GenshinElementLed\tmp");
    let log_path = dir.join("ptr_scan.txt");
    let mut out = match OpenOptions::new().create(true).write(true).truncate(true).open(&log_path) {
        Ok(f) => f,
        Err(_) => return,
    };
    let mut targets: Vec<Metalist> = Vec::new();
    if let Ok(f) = fs::File::open(dir.join("ptr_targets.txt")) {
        for line in BufReader::new(f).lines().flatten() {
            let line = line.trim().to_string();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut it = line.split_whitespace();
            let lo_s = it.next().unwrap_or("");
            let hi_s = it.next().unwrap_or("");
            let lo = u64::from_str_radix(lo_s.trim_start_matches("0x").trim_start_matches("0X"), 16).unwrap_or(0);
            let hi = u64::from_str_radix(hi_s.trim_start_matches("0x").trim_start_matches("0X"), 16).unwrap_or(0);
            if hi < lo {
                continue;
            }
            let label = it.collect::<Vec<_>>().join(" ");
            targets.push(Metalist { start: lo, end: hi, label });
        }
    }
    let _ = writeln!(out, "# targets={}", targets.len());
    if targets.is_empty() {
        return;
    }
    let mut results: Vec<(u64, u64, usize)> = Vec::new();
    let chunk_len: usize = 2 * 1024 * 1024;
    let mut chunk = vec![0u8; chunk_len];
    let s0 = chunk.as_ptr() as u64;
    let t0 = targets.as_ptr() as u64;
    let r_cap = MAX_RESULTS;
    results.reserve(r_cap);
    let r0 = results.as_ptr() as u64;
    let skip_ranges = [(s0, s0 + chunk_len as u64), (r0, r0 + (r_cap * 24) as u64), (t0, t0 + 4096)];
    let is_skip = |addr: u64, len: u64| -> bool {
        let e = addr + len;
        skip_ranges.iter().any(|(s, ee)| addr < *ee && e > *s)
    };
    unsafe {
        let mut addr: u64 = 0x10000;
        let mut mbi: MemoryBasicInformation64 = std::mem::zeroed();
        while addr < MAX_USER_ADDR {
            let q = VirtualQuery(addr as *const c_void, &mut mbi, std::mem::size_of::<MemoryBasicInformation64>());
            if q == 0 {
                addr += 0x10000;
                continue;
            }
            let base = mbi.base_address;
            let size = mbi.region_size;
            if size == 0 {
                break;
            }
            let next = base.saturating_add(size);
            if !readable_writable(&mbi) || size > 1024 * 1024 * 1024 {
                addr = next.max(addr + 0x1000);
                continue;
            }
            let mut off: u64 = 0;
            while off < size {
                let want = ((size - off) as usize).min(chunk_len);
                let ca = base + off;
                if !is_skip(ca, want as u64) {
                    let mut got: usize = 0;
                    if ReadProcessMemory(GetCurrentProcess(), ca as *const c_void, chunk.as_mut_ptr() as *mut c_void, want, &mut got) != 0 && got >= 8 {
                        let buf = &chunk[..got];
                        let mut p = (8 - (ca % 8) as usize) % 8;
                        while p + 8 <= buf.len() {
                            let v = u64::from_le_bytes([buf[p], buf[p + 1], buf[p + 2], buf[p + 3], buf[p + 4], buf[p + 5], buf[p + 6], buf[p + 7]]);
                            if v >= 0x10000 {
                                for (ti, t) in targets.iter().enumerate() {
                                    if v >= t.start && v <= t.end {
                                        if results.len() < MAX_RESULTS {
                                            results.push((ca + p as u64, v, ti));
                                        }
                                        break;
                                    }
                                }
                            }
                            p += 8;
                        }
                    }
                }
                off += want as u64;
            }
            addr = next.max(addr + 0x1000);
        }
    }
    let _ = writeln!(out, "# results={}", results.len());
    for (ti, t) in targets.iter().enumerate() {
        let _ = writeln!(out, "TARGET {} 0x{:X}-0x{:X}", ti, t.start, t.end);
    }
    for (pa, v, ti) in results.iter() {
        let _ = writeln!(out, "0x{:X} -> 0x{:X} (target {})", pa, v, ti);
    }
    let _ = out.flush();
}

#[no_mangle]
pub extern "system" fn DllMain(_module: *mut c_void, reason: u32, _reserved: *mut c_void) -> i32 {
    if reason == 1 {
        std::thread::spawn(|| {
            main_scan();
        });
    }
    1
}