//! v14：按 UC 6.7 布局直接找 entity 候选：
//!   dword@+0x0C (entity_type) == 1 (AVATAR)  且 dword@+0x40 (component_count) 在 1..200
//!   且 qword@+0x38 (component_array) 为 8 字节对齐的用户态指针
//! 对每个候选：输出实体头 0x120 字节，并列出 component 数组中各组件指针及其前 0x40 字节
//! 同时统计所有 dword@+0x0C==1 的位置（不看 comp/cnt），用于判断 7.3 的 etype 偏移是否仍成立。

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

fn writable_private(mbi: &MemoryBasicInformation64) -> bool {
    mbi.state == MEM_COMMIT && mbi.typ == 0x20000 && (mbi.protect & (PAGE_NOACCESS | PAGE_GUARD)) == 0 && matches!(mbi.protect & 0xFF, 0x04 | 0x08 | 0x40 | 0x80)
}

unsafe fn read_at(addr: u64, out: *mut u8, len: usize) -> bool {
    let mut got: usize = 0;
    ReadProcessMemory(GetCurrentProcess(), addr as *const c_void, out as *mut c_void, len, &mut got) != 0 && got == len
}

fn main() {
    let dir = PathBuf::from(r"D:\GenshinElementLed\tmp");
    let _ = fs::create_dir_all(&dir);
    let mut log = match OpenOptions::new().create(true).write(true).truncate(true).open(dir.join("etype_scan.log")) {
        Ok(f) => f,
        Err(_) => return,
    };
    let _ = writeln!(log, "etype scan v14 started");
    let _ = log.flush();

    let chunk_len: usize = 2 * 1024 * 1024;
    let mut chunk = vec![0u8; chunk_len];
    let s0 = chunk.as_ptr() as u64;

    let mut etype1_all: Vec<u64> = Vec::new();
    let mut cands: Vec<(u64, u32, u64, u32)> = Vec::new(); // obj, rid, comp, cnt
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
            let next = base.saturating_add(size);
            if !writable_private(&mbi) || size > 2 * 1024 * 1024 * 1024 {
                addr = next.max(addr + 0x1000);
                continue;
            }
            let mut off: u64 = 0;
            while off < size {
                let want = ((size - off) as usize).min(chunk_len);
                let ca = base + off;
                if !(ca < s0 + chunk_len as u64 && ca + want as u64 > s0) {
                    let mut got: usize = 0;
                    if ReadProcessMemory(GetCurrentProcess(), ca as *const c_void, chunk.as_mut_ptr() as *mut c_void, want, &mut got) != 0 && got >= 0x48 {
                        let buf = &chunk[..got];
                        let align = ((4 - (ca % 4) as usize) % 4) as usize;
                        let mut p = align;
                        while p + 0x44 <= buf.len() {
                            let et = u32::from_le_bytes([buf[p + 0x0C], buf[p + 0x0D], buf[p + 0x0E], buf[p + 0x0F]]);
                            if et == 1 && p % 8 == (8 - (ca % 8) as usize) % 8 {
                                if etype1_all.len() < 4000 {
                                    etype1_all.push(ca + p as u64);
                                }
                                let cnt = u32::from_le_bytes([buf[p + 0x40], buf[p + 0x41], buf[p + 0x42], buf[p + 0x43]]);
                                let comp = u64::from_le_bytes([buf[p + 0x38], buf[p + 0x39], buf[p + 0x3A], buf[p + 0x3B], buf[p + 0x3C], buf[p + 0x3D], buf[p + 0x3E], buf[p + 0x3F]]);
                                if cnt >= 1 && cnt <= 200 && comp >= 0x10000 && comp < MAX_USER_ADDR && comp % 8 == 0 && cands.len() < 200 {
                                    let rid = u32::from_le_bytes([buf[p + 8], buf[p + 9], buf[p + 10], buf[p + 11]]);
                                    cands.push((ca + p as u64, rid, comp, cnt));
                                }
                            }
                            p += 4;
                        }
                        scanned += got as u64;
                    }
                }
                off += want as u64;
            }
            addr = next.max(addr + 0x1000);
        }
    }
    let _ = writeln!(log, "scan done scanned={:.0}MB etype1_all={} cands={}", scanned as f64 / 1048576.0, etype1_all.len(), cands.len());
    let _ = log.flush();

    let mut out = String::new();
    out.push_str(&format!("# etype scan v14 scanned={}MB etype1_all={} cands={}\n", scanned / 1048576, etype1_all.len(), cands.len()));
    out.push_str("# etype1_all addresses (first 400):\n");
    for a in etype1_all.iter().take(400) {
        out.push_str(&format!("E1 0x{:X}\n", a));
    }
    for (obj, rid, comp, cnt) in cands.iter() {
        out.push_str(&format!("\nCAND obj=0x{:X} rid={} cnt={} comp=0x{:X}\n", obj, rid, cnt, comp));
        let mut head = [0u8; 0x120];
        if unsafe { read_at(*obj, head.as_mut_ptr(), 0x120) } {
            let mut o = 0usize;
            while o + 16 <= head.len() {
                let q1 = u64::from_le_bytes([head[o], head[o + 1], head[o + 2], head[o + 3], head[o + 4], head[o + 5], head[o + 6], head[o + 7]]);
                let q2 = u64::from_le_bytes([head[o + 8], head[o + 9], head[o + 10], head[o + 11], head[o + 12], head[o + 13], head[o + 14], head[o + 15]]);
                out.push_str(&format!("  +0x{:03X}: {:016X} {:016X}\n", o, q1, q2));
                o += 16;
            }
        } else {
            out.push_str("  head read FAILED\n");
        }
        let n = (*cnt as usize).min(64);
        let mut arr = vec![0u8; n * 8];
        if unsafe { read_at(*comp, arr.as_mut_ptr(), n * 8) } {
            for ci in 0..n {
                let cp = u64::from_le_bytes([arr[ci * 8], arr[ci * 8 + 1], arr[ci * 8 + 2], arr[ci * 8 + 3], arr[ci * 8 + 4], arr[ci * 8 + 5], arr[ci * 8 + 6], arr[ci * 8 + 7]]);
                let mut cbuf = [0u8; 0x40];
                if cp >= 0x10000 && cp < MAX_USER_ADDR && unsafe { read_at(cp, cbuf.as_mut_ptr(), 0x40) } {
                    let q: Vec<String> = (0..0x40).step_by(8).map(|o| format!("{:016X}", u64::from_le_bytes([cbuf[o], cbuf[o + 1], cbuf[o + 2], cbuf[o + 3], cbuf[o + 4], cbuf[o + 5], cbuf[o + 6], cbuf[o + 7]]))).collect();
                    out.push_str(&format!("  COMP[{}] 0x{:X}: {}\n", ci, cp, q.join(" ")));
                } else {
                    out.push_str(&format!("  COMP[{}] 0x{:X}: unreadable\n", ci, cp));
                }
            }
        } else {
            out.push_str("  comp array unreadable\n");
        }
    }
    let _ = fs::write(dir.join("etype_scan.txt"), out);
    let _ = fs::write(dir.join("etype_scan_done.txt"), format!("etype1={} cands={}\n", etype1_all.len(), cands.len()));
    let _ = writeln!(log, "written etype_scan.txt");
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