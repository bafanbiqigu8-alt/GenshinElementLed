//! v20：用“真运行时 Il2CppClass 地址”（klass = 元数据类记录地址 - 0x50，+0x70 处是类名）做对象扫描。
//! 全内存搜 qword == 这些 klass 地址 → 就是各类型的活实例对象地址（对象头第 0 个 qword）。
//! 输出：tmp\objscan_v20.log（计数） + tmp\objscan_v20.txt（每个目标的命中对象地址与前 0x100 字节 hex）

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

fn main() {
    let dir = PathBuf::from(r"D:\GenshinElementLed\tmp");
    let _ = fs::create_dir_all(&dir);
    let mut log = match OpenOptions::new().create(true).write(true).truncate(true).open(dir.join("objscan_v20.log")) {
        Ok(f) => f,
        Err(_) => return,
    };
    let _ = writeln!(log, "v20 objscan start, {} targets", TARGETS.len());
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
            // 跳过元数据区（类本身在那里，不算对象实例）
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
                        if v >= 0x50001700000 && v <= 0x50008000000 {
                            for (ti, (_nm, ta)) in TARGETS.iter().enumerate() {
                                if v == *ta && hits[ti].len() < 4000 {
                                    hits[ti].push(ca + p as u64);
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
    out.push_str("# v20 objscan: 按 klass 地址搜活实例\n");
    for (ti, (nm, ta)) in TARGETS.iter().enumerate() {
        let _ = writeln!(log, "  {} (0x{:X}): {} hits", nm, ta, hits[ti].len());
        out.push_str(&format!("== {} klass=0x{:X} hits={}\n", nm, ta, hits[ti].len()));
        for (hi, &ha) in hits[ti].iter().take(24).enumerate() {
            out.push_str(&format!(" HIT[{}] obj=0x{:X}\n", hi, ha));
            let mut buf = [0u8; 0x100];
            let mut got: usize = 0;
            let ok = unsafe {
                ReadProcessMemory(GetCurrentProcess(), ha as *const c_void, buf.as_mut_ptr() as *mut c_void, 0x100, &mut got) != 0
                    && got == 0x100
            };
            if ok {
                for k in 0..16 {
                    let o = k * 16;
                    let a = u64::from_le_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3], buf[o + 4], buf[o + 5], buf[o + 6], buf[o + 7]]);
                    let b = u64::from_le_bytes([buf[o + 8], buf[o + 9], buf[o + 10], buf[o + 11], buf[o + 12], buf[o + 13], buf[o + 14], buf[o + 15]]);
                    out.push_str(&format!("   +{:02X}: {:016X} {:016X}\n", o, a, b));
                }
            } else {
                out.push_str("   <read failed>\n");
            }
        }
    }
    let _ = fs::write(dir.join("objscan_v20.txt"), out);
    let _ = fs::write(dir.join("objscan_v20_done.txt"), format!("scanned={}\n", scanned));
    let _ = writeln!(log, "written objscan_v20.txt");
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