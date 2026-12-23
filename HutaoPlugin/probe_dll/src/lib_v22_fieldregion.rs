//! v22：围绕 6 处 avatarId FieldInfo 命中（0x2322xxxx）dump 整段区域 + 扫谁指向这些命中地址。
//! 输出：tmp\fieldinfo_v22.bin（0x23225000 起 0xB000 字节） / fieldinfo_v22.txt / .log / _done.txt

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

const HITS: &[u64] = &[0x23226080, 0x23228C80, 0x23229880, 0x23229C80, 0x2322CC80, 0x2322F080];

fn main() {
    let dir = PathBuf::from(r"D:\GenshinElementLed\tmp");
    let _ = fs::create_dir_all(&dir);
    let mut log = match OpenOptions::new().create(true).write(true).truncate(true).open(dir.join("fieldinfo_v22.log")) {
        Ok(f) => f, Err(_) => return,
    };
    let _ = writeln!(log, "v22 start");
    let _ = log.flush();

    // 1) dump region
    let base: u64 = 0x23225000;
    let len: usize = 0xB000;
    let mut buf = vec![0u8; len];
    let ok = unsafe { rd(base, &mut buf) };
    let _ = writeln!(log, "dump 0x{:X} len=0x{:X} ok={}", base, len, ok);
    if ok { let _ = fs::write(dir.join("fieldinfo_v22.bin"), &buf); }

    // 2) scan pointers to HITS (aligned qword scan)
    let chunk_len: usize = 2 * 1024 * 1024;
    let mut chunk = vec![0u8; chunk_len];
    let s0 = chunk.as_ptr() as u64;
    let mut hits: Vec<Vec<u64>> = vec![Vec::new(); HITS.len()];
    let mut scanned = 0u64;
    let mut addr: u64 = 0x10000;
    let mut mbi: MemoryBasicInformation64 = unsafe { std::mem::zeroed() };
    unsafe {
        while addr < MAX_USER_ADDR {
            let q = VirtualQuery(addr as *const c_void, &mut mbi, std::mem::size_of::<MemoryBasicInformation64>());
            if q == 0 { addr += 0x10000; continue; }
            let b = mbi.base_address;
            let size = mbi.region_size;
            if size == 0 { break; }
            let next = b.saturating_add(size).max(addr + 0x1000);
            if !readable(&mbi) || size > 4 * 1024 * 1024 * 1024 { addr = next; continue; }
            let mut off: u64 = 0;
            while off < size {
                let want = ((size - off) as usize).min(chunk_len);
                let ca = b + off;
                if ca < s0 + chunk_len as u64 && ca + want as u64 > s0 { off += want as u64; continue; }
                let mut got: usize = 0;
                if ReadProcessMemory(GetCurrentProcess(), ca as *const c_void, chunk.as_mut_ptr() as *mut c_void, want, &mut got) != 0 && got >= 8 {
                    let cbuf = &chunk[..got];
                    let mut p = ((8 - (ca % 8) as usize) % 8) as usize;
                    while p + 8 <= cbuf.len() {
                        let v = u64::from_le_bytes([cbuf[p], cbuf[p + 1], cbuf[p + 2], cbuf[p + 3], cbuf[p + 4], cbuf[p + 5], cbuf[p + 6], cbuf[p + 7]]);
                        for (ti, &h) in HITS.iter().enumerate() {
                            if v == h && hits[ti].len() < 100 { hits[ti].push(ca + p as u64); }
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
    let mut out = String::new();
    out.push_str("# v22 指向 FieldInfo 命中地址的指针\n");
    for (ti, &h) in HITS.iter().enumerate() {
        let _ = writeln!(log, "hit 0x{:X}: {} ptr hits", h, hits[ti].len());
        out.push_str(&format!("\n== FieldInfo 0x{:X} ptr-hits={}\n", h, hits[ti].len()));
        for &pa in hits[ti].iter().take(40) {
            out.push_str(&format!("  ptr@0x{:X}\n", pa));
        }
    }
    let _ = fs::write(dir.join("fieldinfo_v22.txt"), out);
    let _ = fs::write(dir.join("fieldinfo_v22_done.txt"), format!("scanned={}\n", scanned));
    let _ = writeln!(log, "done scanned={}", scanned);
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
