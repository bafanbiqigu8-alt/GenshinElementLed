//! v23：把各 klass 的“真实对象”（排除 metadata/代码/探针自身）dump 0x800 字节，并在 dump 中找
//! avatarId 量级的 u32（10000000..10000200）。输出 tmp\objdump_v23.txt / .log / _done.txt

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
    if mbi.state != MEM_COMMIT || (mbi.protect & (PAGE_NOACCESS | PAGE_GUARD)) != 0 { return false; }
    matches!(mbi.typ, 0x20000 | 0x40000 | 0x1000000) && matches!(mbi.protect & 0xFF, 0x02 | 0x04 | 0x08 | 0x20 | 0x40 | 0x80)
}

unsafe fn rd(addr: u64, buf: &mut [u8]) -> bool {
    let mut got: usize = 0;
    ReadProcessMemory(GetCurrentProcess(), addr as *const c_void, buf.as_mut_ptr() as *mut c_void, buf.len(), &mut got) != 0 && got == buf.len()
}

const TARGETS: &[(&str, u64)] = &[
    ("EntityActor", 0x50001768A48),
    ("BaseActor", 0x50001768F30),
    ("Player", 0x50001A49730),
    ("Entity", 0x5000405B1C8),
    ("ActorManagerData", 0x50005013220),
    ("ActorManager", 0x50005D6B7F0),
    ("AvatarInfo", 0x500068B6030),
    ("Avatar", 0x50006A26EF8),
    ("AvatarState", 0x50006B16570),
    ("AvatarStateData", 0x50006B16F90),
    ("Team", 0x500072832D8),
    ("SelfTeam", 0x50007283500),
    ("AvatarActor", 0x50007EF1670),
];

fn skip_addr(a: u64) -> bool {
    (0x50000000000..0x50020000000).contains(&a) || a >= 0x7FF600000000 || (0x245400000..0x245800000).contains(&a)
}

const DLEN: usize = 0x800;

fn main() {
    let dir = PathBuf::from(r"D:\GenshinElementLed\tmp");
    let _ = fs::create_dir_all(&dir);
    let mut log = match OpenOptions::new().create(true).write(true).truncate(true).open(dir.join("objdump_v23.log")) {
        Ok(f) => f, Err(_) => return,
    };
    let _ = writeln!(log, "v23 objdump start");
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
            if q == 0 { addr += 0x10000; continue; }
            let base = mbi.base_address;
            let size = mbi.region_size;
            if size == 0 { break; }
            let next = base.saturating_add(size).max(addr + 0x1000);
            let skip = (0x50000000000..0x50010000000).contains(&base);
            if !readable(&mbi) || size > 4 * 1024 * 1024 * 1024 || skip { addr = next; continue; }
            let mut off: u64 = 0;
            while off < size {
                let want = ((size - off) as usize).min(chunk_len);
                let ca = base + off;
                if ca < s0 + chunk_len as u64 && ca + want as u64 > s0 { off += want as u64; continue; }
                let mut got: usize = 0;
                if ReadProcessMemory(GetCurrentProcess(), ca as *const c_void, chunk.as_mut_ptr() as *mut c_void, want, &mut got) != 0 && got >= 8 {
                    let buf = &chunk[..got];
                    let mut p = ((8 - (ca % 8) as usize) % 8) as usize;
                    while p + 8 <= buf.len() {
                        let v = u64::from_le_bytes([buf[p], buf[p + 1], buf[p + 2], buf[p + 3], buf[p + 4], buf[p + 5], buf[p + 6], buf[p + 7]]);
                        if v >= 0x50001700000 && v <= 0x50008000000 {
                            for (ti, (_nm, ta)) in TARGETS.iter().enumerate() {
                                if v == *ta && hits[ti].len() < 4000 && !skip_addr(ca + p as u64) { hits[ti].push(ca + p as u64); }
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
    out.push_str("# v23 对象 dump 0x800 + avatarId 候选 u32\n");
    for (ti, (nm, ta)) in TARGETS.iter().enumerate() {
        let _ = writeln!(log, "  {}: {} hits", nm, hits[ti].len());
        out.push_str(&format!("\n==== {} klass=0x{:X} hits={}\n", nm, ta, hits[ti].len()));
        for (hi, &ha) in hits[ti].iter().take(40).enumerate() {
            let mut buf = vec![0u8; DLEN];
            if unsafe { !rd(ha, &mut buf) } {
                out.push_str(&format!(" HIT[{}] @0x{:X} <read failed>\n", hi, ha));
                continue;
            }
            // 找 10000000..10000200 的 u32（4 字节对齐）
            let mut cand = String::new();
            for k in (0..DLEN - 4).step_by(4) {
                let v = u32::from_le_bytes([buf[k], buf[k + 1], buf[k + 2], buf[k + 3]]);
                if (10_000_000..=10_000_200).contains(&v) {
                    cand.push_str(&format!("+0x{:X}={} ", k, v));
                }
            }
            out.push_str(&format!(" HIT[{}] @0x{:X}  cand: {}\n", hi, ha, cand));
            for k in 0..(DLEN / 16) {
                let o = k * 16;
                let a = u64::from_le_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3], buf[o + 4], buf[o + 5], buf[o + 6], buf[o + 7]]);
                let b = u64::from_le_bytes([buf[o + 8], buf[o + 9], buf[o + 10], buf[o + 11], buf[o + 12], buf[o + 13], buf[o + 14], buf[o + 15]]);
                out.push_str(&format!("   +{:03X}: {:016X} {:016X}\n", o, a, b));
            }
        }
    }
    let _ = fs::write(dir.join("objdump_v23.txt"), out);
    let _ = fs::write(dir.join("objdump_v23_done.txt"), format!("scanned={}\n", scanned));
    let _ = writeln!(log, "written objdump_v23.txt");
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