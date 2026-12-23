//! v17：在全内存里搜索“指向元数据类记录的指针”（用来确认对象头的 klass 指针是不是直接指向 0x5000… 元数据区里的类记录）
//! 目标地址 = 元数据转储 tmp\meta_50000001000.bin 里各类记录的绝对地址（BASE=0x50000001000 + dump 偏移）。
//! 输出：tmp\klass_refs_v17.txt（每个目标的命中数 + 前 40 个命中位置的上下文十六进制）

use std::ffi::c_void;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

type Handle = *mut c_void;
type Bool = i32;
const MEM_COMMIT: u32 = 0x1000;
const PAGE_NOACCESS: u32 = 0x01;
const PAGE_GUARD: u32 = 0x100;
const MAX_USER_ADDR: u64 = 0x0000_7FFF_FFFF_FFFF;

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

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> Handle;
    fn VirtualQuery(addr: *const c_void, mbi: *mut MemoryBasicInformation64, len: usize) -> usize;
    fn ReadProcessMemory(process: Handle, base: *const c_void, buf: *mut c_void, size: usize, read: *mut usize) -> Bool;
}

fn readable(mbi: &MemoryBasicInformation64) -> bool {
    if mbi.state != MEM_COMMIT || (mbi.protect & (PAGE_NOACCESS | PAGE_GUARD)) != 0 {
        return false;
    }
    matches!(mbi.typ, 0x20000 | 0x40000 | 0x1000000) && matches!(mbi.protect & 0xFF, 0x02 | 0x04 | 0x08 | 0x20 | 0x40 | 0x80)
}

// 元数据记录绝对地址（= 0x50000001000 + dump 偏移）
const TARGETS: &[(&str, u64)] = &[
    ("EntityActor", 0x50001768A98),
    ("Avatar#1", 0x50006A26F48),
    ("Avatar#2", 0x5000729EF00),
    ("AvatarActor", 0x50007EF16C0),
    ("ActorManager", 0x50005D6B840),
    ("ActorManagerData", 0x50005013270),
    ("BaseActor", 0x50001768F80),
    ("Team", 0x50007283328),
    ("Entity#1", 0x5000405B218),
    ("Player", 0x50001A49780),
    ("AvatarInfo#1", 0x500068B6080),
];

fn main() {
    let dir = PathBuf::from(r"D:\GenshinElementLed\tmp");
    let _ = fs::create_dir_all(&dir);
    let mut log = match OpenOptions::new().create(true).write(true).truncate(true).open(dir.join("klass_refs_v17.log")) {
        Ok(f) => f,
        Err(_) => return,
    };
    let _ = writeln!(log, "klass refs v17 started, {} targets", TARGETS.len());
    let _ = log.flush();

    let chunk_len: usize = 2 * 1024 * 1024;
    let mut chunk = vec![0u8; chunk_len];
    let s0 = chunk.as_ptr() as u64;
    let mut hits: Vec<Vec<u64>> = vec![Vec::new(); TARGETS.len()];
    let mut scanned = 0u64;

    let mut addr: u64 = 0x10000;
    let mut mbi: MemoryBasicInformation64 = unsafe { std::mem::zeroed() };
    unsafe {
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
            let next = base.saturating_add(size).max(addr + 0x1000);
            // 跳过元数据区本身（避免把元数据内部的引用算进来——其实里面也没引用）
            let skip = base >= 0x50000000000 && base < 0x50010000000;
            if !readable(&mbi) || size > 4 * 1024 * 1024 * 1024 || skip {
                addr = next;
                continue;
            }
            let mut off: u64 = 0;
            while off < size {
                let want = ((size - off) as usize).min(chunk_len);
                let ca = base + off;
                if ca < s0 + chunk_len as u64 && ca + want as u64 > s0 {
                    off += want as u64;
                    continue;
                }
                let mut got: usize = 0;
                if ReadProcessMemory(GetCurrentProcess(), ca as *const c_void, chunk.as_mut_ptr() as *mut c_void, want, &mut got) != 0 && got >= 8 {
                    let buf = &chunk[..got];
                    let mut p = ((8 - (ca % 8) as usize) % 8) as usize;
                    while p + 8 <= buf.len() {
                        let v = u64::from_le_bytes([buf[p], buf[p + 1], buf[p + 2], buf[p + 3], buf[p + 4], buf[p + 5], buf[p + 6], buf[p + 7]]);
                        if v >= 0x50000000000 && v < 0x50010000000 {
                            for (ti, (_nm, ta)) in TARGETS.iter().enumerate() {
                                if v == *ta {
                                    if hits[ti].len() < 500 {
                                        hits[ti].push(ca + p as u64);
                                    }
                                }
                            }
                        }
                        p += 8;
                    }
                    scanned += got as u64;
                }
                off += want as u64;
            }
            addr = next;
        }
    }
    let _ = writeln!(log, "scan done scanned={:.0}MB", scanned as f64 / 1048576.0);
    let mut out = String::new();
    out.push_str("# klass refs v17\n");
    for (ti, (nm, ta)) in TARGETS.iter().enumerate() {
        let _ = writeln!(log, "  {} (0x{:X}): {} hits", nm, ta, hits[ti].len());
        out.push_str(&format!("== {} target=0x{:X} hits={}\n", nm, ta, hits[ti].len()));
        for (hi, &ha) in hits[ti].iter().take(40).enumerate() {
            let _ = hi;
            out.push_str(&format!("  HIT[{}] at 0x{:X}\n", hi, ha));
            // 读该地址附近 ±0x40（对象头上下文）
            let start = ha.saturating_sub(0x20);
            let mut buf = [0u8; 0xC0];
            unsafe {
                let mut got: usize = 0;
                if ReadProcessMemory(GetCurrentProcess(), start as *const c_void, buf.as_mut_ptr() as *mut c_void, 0xC0, &mut got) != 0 && got >= 0x40 {
                    for k in 0..(got.min(0xC0) / 16) {
                        let o = k * 16;
                        let a = u64::from_le_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3], buf[o + 4], buf[o + 5], buf[o + 6], buf[o + 7]]);
                        let b = u64::from_le_bytes([buf[o + 8], buf[o + 9], buf[o + 10], buf[o + 11], buf[o + 12], buf[o + 13], buf[o + 14], buf[o + 15]]);
                        out.push_str(&format!("    0x{:X}: {:016X} {:016X}\n", start + o as u64, a, b));
                    }
                } else {
                    out.push_str("    ctx read failed\n");
                }
            }
        }
    }
    let _ = fs::write(dir.join("klass_refs_v17.txt"), out);
    let _ = fs::write(dir.join("klass_refs_v17_done.txt"), format!("scanned={}\n", scanned));
    let _ = writeln!(log, "written klass_refs_v17.txt");
}

#[no_mangle]
pub extern "system" fn DllMain(_module: *mut c_void, reason: u32, _reserved: *mut c_void) -> i32 {
    if reason == 1 {
        std::thread::spawn(|| {
            main();
        });
    }
    1
}