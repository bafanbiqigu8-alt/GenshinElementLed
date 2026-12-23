//! v19：整块转储 v18 找到的两个运行时区：
//!   G = [base+0x56ED890] 所在内存区域（约 2.4MB）
//!   A = [G+0x24ED0] 所在内存区域（约 10.4MB）
//! 输出 tmp\v19_G.bin / v19_G.info、tmp\v19_A.bin / v19_A.info，供离线分析。

use std::ffi::c_void;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

type Handle = *mut c_void;
type Bool = i32;
const MEM_COMMIT: u32 = 0x1000;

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
    fn GetModuleHandleW(name: *const u16) -> Handle;
}

fn region_of(addr: u64) -> Option<(u64, u64, u32)> {
    let mut mbi: MemoryBasicInformation64 = unsafe { std::mem::zeroed() };
    let q = unsafe { VirtualQuery(addr as *const c_void, &mut mbi, std::mem::size_of::<MemoryBasicInformation64>()) };
    if q == 0 {
        return None;
    }
    Some((mbi.base_address, mbi.region_size, mbi.state))
}

fn read_mem(addr: u64, buf: &mut [u8]) -> bool {
    if addr < 0x10000 {
        return false;
    }
    let (rb, rs, st) = match region_of(addr) {
        Some(x) => x,
        None => return false,
    };
    if st != MEM_COMMIT {
        return false;
    }
    if addr.checked_add(buf.len() as u64).map_or(true, |e| e > rb.saturating_add(rs)) {
        return false;
    }
    let mut got: usize = 0;
    unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            addr as *const c_void,
            buf.as_mut_ptr() as *mut c_void,
            buf.len(),
            &mut got,
        ) != 0
            && got == buf.len()
    }
}

fn rq(addr: u64) -> Option<u64> {
    let mut b = [0u8; 8];
    if read_mem(addr, &mut b) {
        Some(u64::from_le_bytes(b))
    } else {
        None
    }
}

fn dump_region(tag: &str, addr: u64, dir: &PathBuf, log: &mut std::fs::File) {
    if let Some((rb, rs, _st)) = region_of(addr) {
        let size = rs.min(64 * 1024 * 1024);
        let mut all = vec![0u8; size as usize];
        let mut done: u64 = 0;
        let chunk: u64 = 1024 * 1024;
        while done < size {
            let n = (size - done).min(chunk) as usize;
            let dst = &mut all[done as usize..done as usize + n];
            let mut got: usize = 0;
            let ok = unsafe {
                ReadProcessMemory(
                    GetCurrentProcess(),
                    (rb + done) as *const c_void,
                    dst.as_mut_ptr() as *mut c_void,
                    n,
                    &mut got,
                ) != 0
                    && got == n
            };
            if !ok {
                let _ = writeln!(log, "{} dump failed at +0x{:X}", tag, done);
                break;
            }
            done += n as u64;
        }
        let _ = fs::write(dir.join(format!("v19_{}.bin", tag)), &all[..done as usize]);
        let _ = fs::write(dir.join(format!("v19_{}.info", tag)), format!("base=0x{:X}\nsize=0x{:X}\ndumped=0x{:X}\n", rb, rs, done));
        let _ = writeln!(log, "{} dumped base=0x{:X} size=0x{:X} done=0x{:X}", tag, rb, rs, done);
    } else {
        let _ = writeln!(log, "{}: region_of failed", tag);
    }
}

fn main() {
    let dir = PathBuf::from(r"D:\GenshinElementLed\tmp");
    let _ = fs::create_dir_all(&dir);
    let mut log = match OpenOptions::new().create(true).write(true).truncate(true).open(dir.join("v19_dump.log")) {
        Ok(f) => f,
        Err(_) => return,
    };
    let _ = writeln!(log, "v19 dump start");
    let base = unsafe { GetModuleHandleW(std::ptr::null()) } as u64;
    let _ = writeln!(log, "module base=0x{:X}", base);

    let g = match rq(base.wrapping_add(0x56ED890)) {
        Some(v) => v,
        None => {
            let _ = writeln!(log, "G unreadable");
            return;
        }
    };
    let _ = writeln!(log, "G=0x{:X}", g);
    dump_region("G", g, &dir, &mut log);

    let a = match rq(g.wrapping_add(0x24ED0)) {
        Some(v) => v,
        None => {
            let _ = writeln!(log, "A unreadable");
            return;
        }
    };
    let _ = writeln!(log, "A=0x{:X}", a);
    dump_region("A", a, &dir, &mut log);

    // 顺带记录若干 .data 全局槽（方法里引用到的静态字段候选）
    let _ = writeln!(log, "-- globals --");
    for rva in [
        0x5709210u64, 0x5709008, 0x59F7EF8, 0x59F7F00, 0x59F7F08, 0x59F7F10, 0x57175F8, 0x5797DD0,
        0x5712810, 0x5712FD0, 0x5712FD0, 0x5722750, 0x5A5DE30, 0x5A37694,
    ] {
        let v = rq(base.wrapping_add(rva));
        let _ = writeln!(log, "rva 0x{:X} -> {:?}", rva, v.map(|x| format!("0x{:X}", x)));
    }
    let _ = fs::write(dir.join("v19_dump_done.txt"), "ok");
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