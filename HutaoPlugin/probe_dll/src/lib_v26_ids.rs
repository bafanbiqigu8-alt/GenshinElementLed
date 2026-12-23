//! v26：全内存统计 10000000..10000150 的 u32 值分布（按 region base 分组）。
//! 输出：tmp\ids_v26.txt / .log / _done.txt

use std::collections::HashMap;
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

fn main() {
    let dir = PathBuf::from(r"D:\GenshinElementLed\tmp");
    let _ = fs::create_dir_all(&dir);
    let mut log = match OpenOptions::new().create(true).write(true).truncate(true).open(dir.join("ids_v26.log")) {
        Ok(f) => f, Err(_) => return,
    };
    let _ = writeln!(log, "v26 scan start");
    let _ = log.flush();

    let mut per_val: HashMap<u32, HashMap<u64, u32>> = HashMap::new();
    let mut samples: HashMap<u32, Vec<u64>> = HashMap::new();
    let chunk_len: usize = 2 * 1024 * 1024;
    let mut chunk = vec![0u8; chunk_len];
    let s0 = chunk.as_ptr() as u64;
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
            if !readable(&mbi) || size > 4 * 1024 * 1024 * 1024 { addr = next; continue; }
            let mut off: u64 = 0;
            while off < size {
                let want = ((size - off) as usize).min(chunk_len);
                let ca = base + off;
                if ca < s0 + chunk_len as u64 && ca + want as u64 > s0 { off += want as u64; continue; }
                let mut got: usize = 0;
                if ReadProcessMemory(GetCurrentProcess(), ca as *const c_void, chunk.as_mut_ptr() as *mut c_void, want, &mut got) != 0 && got >= 4 {
                    let buf = &chunk[..got];
                    let mut p = ((4 - (ca % 4) as usize) % 4) as usize;
                    while p + 4 <= buf.len() {
                        let v = u32::from_le_bytes([buf[p], buf[p + 1], buf[p + 2], buf[p + 3]]);
                        if (10_000_000..=10_000_150).contains(&v) {
                            *per_val.entry(v).or_default().entry(base).or_insert(0) += 1;
                            let sv = samples.entry(v).or_default();
                            if sv.len() < 8 { sv.push(ca + p as u64); }
                        }
                        p += 4;
                    }
                }
                off += want as u64;
            }
            addr = next;
        }
    }
    let mut out = String::new();
    out.push_str("# v26 u32 10000000..10000150 出现分布\n");
    let mut vals: Vec<_> = per_val.iter().collect();
    vals.sort_by_key(|(v, _)| **v);
    let nvals = vals.len();
    let _ = writeln!(log, "values found: {}", nvals);
    for (v, regs) in vals {
        let tot: u32 = regs.values().sum();
        out.push_str(&format!("{} total={} samples={:X?}\n", v, tot, samples.get(v).map(|s| s.iter().map(|x| *x).collect::<Vec<_>>()).unwrap_or_default()));
        let mut rv: Vec<_> = regs.iter().collect();
        rv.sort_by_key(|(_, &c)| std::cmp::Reverse(c));
        for (rb, cnt) in rv.iter().take(12) {
            out.push_str(&format!("    region 0x{:X}: {}\n", rb, cnt));
        }
    }
    let _ = fs::write(dir.join("ids_v26.txt"), out);
    let _ = fs::write(dir.join("ids_v26_done.txt"), format!("values={}\n", nvals));
    let _ = writeln!(log, "done");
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