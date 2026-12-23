//! 原神进程内内存探测 DLL v3（干净全量命中清单）
//! 预分配 hits 缓冲并跳过自身页；扫描全部私有可写内存，把所有 124 个已知 avatarId 的 u32 命中
//! (addr:u64, id:u32) 写入 tmp\hits3.bin，供离线聚类分析。

use std::ffi::c_void;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

type Handle = *mut c_void;
type Bool = i32;

const MEM_COMMIT: u32 = 0x1000;
const MEM_PRIVATE: u32 = 0x20000;
const PAGE_NOACCESS: u32 = 0x01;
const PAGE_GUARD: u32 = 0x100;
const MAX_USER_ADDR: u64 = 0x0000_7FFF_FFFF_FFFF;
const MAX_HITS: usize = 100_000;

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

#[derive(Clone, Copy)]
struct Hit {
    addr: u64,
    id: u32,
}

#[derive(Clone, Copy)]
struct SkipRange {
    start: u64,
    end: u64,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> Handle;
    fn VirtualQuery(addr: *const c_void, mbi: *mut MemoryBasicInformation64, len: usize) -> usize;
    fn ReadProcessMemory(process: Handle, base: *const c_void, buf: *mut c_void, size: usize, read: *mut usize) -> Bool;
}

fn readable_writable(mbi: &MemoryBasicInformation64) -> bool {
    if !(mbi.state == MEM_COMMIT && mbi.typ == MEM_PRIVATE && (mbi.protect & (PAGE_NOACCESS | PAGE_GUARD)) == 0) {
        return false;
    }
    matches!(mbi.protect & 0xFF, 0x04 | 0x08 | 0x40 | 0x80)
}

fn is_skipped(skips: &[SkipRange], addr: u64, len: u64) -> bool {
    let end = addr.saturating_add(len);
    skips.iter().any(|r| addr < r.end && end > r.start)
}

fn push_skip(skips: &mut Vec<SkipRange>, ptr: *const u8, len: usize) {
    let s = ptr as u64;
    skips.push(SkipRange { start: s, end: s + len as u64 });
}

fn scan_chunk(addr: u64, buf: &[u8], ids: &[u32], hits: &mut Vec<Hit>) {
    let align = (4 - (addr % 4) as usize) % 4;
    if buf.len() < align + 4 {
        return;
    }
    let aligned_len = buf.len() - (buf.len() % 4);
    let mut pos = align;
    while pos + 4 <= aligned_len {
        let v = u32::from_le_bytes([buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]]);
        if ids.binary_search(&v).is_ok() && hits.len() < MAX_HITS {
            hits.push(Hit { addr: addr + pos as u64, id: v });
        }
        pos += 4;
    }
}

fn probe_main() {
    let dir = PathBuf::from(r"D:\GenshinElementLed\tmp");
    let _ = fs::create_dir_all(&dir);
    let log_path = dir.join("avatar_inproc3.log");
    let mut logf = match OpenOptions::new().create(true).write(true).truncate(true).open(&log_path) {
        Ok(f) => f,
        Err(_) => return,
    };

    let mut ids: Vec<u32> = Vec::new();
    if let Ok(text) = fs::read_to_string(dir.join("avatar_ids.txt")) {
        for line in text.lines() {
            if let Ok(v) = line.trim().parse::<u32>() {
                ids.push(v);
            }
        }
    }
    ids.sort_unstable();
    ids.dedup();

    let mut hits: Vec<Hit> = Vec::with_capacity(MAX_HITS);
    let chunk_len: usize = 1024 * 1024;
    let mut chunk = vec![0u8; chunk_len];
    let mut skips: Vec<SkipRange> = Vec::with_capacity(16);
    push_skip(&mut skips, ids.as_ptr() as *const u8, ids.capacity() * 4);
    push_skip(&mut skips, hits.as_ptr() as *const u8, hits.capacity() * std::mem::size_of::<Hit>());
    push_skip(&mut skips, chunk.as_ptr(), chunk.capacity());
    let sp = skips.as_ptr() as *const u8;
    let sl = skips.capacity() * std::mem::size_of::<SkipRange>();
    push_skip(&mut skips, sp, sl);

    let mut region_count = 0u32;
    let mut scanned: u64 = 0;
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
            region_count += 1;
            let mut off: u64 = 0;
            while off < size {
                let want = ((size - off) as usize).min(chunk_len);
                let chunk_addr = base + off;
                if is_skipped(&skips, chunk_addr, want as u64) {
                    off += want as u64;
                    continue;
                }
                let mut got: usize = 0;
                let ok = ReadProcessMemory(
                    GetCurrentProcess(),
                    chunk_addr as *const c_void,
                    chunk.as_mut_ptr() as *mut c_void,
                    want,
                    &mut got,
                );
                if ok != 0 && got > 0 {
                    scan_chunk(chunk_addr, &chunk[..got], &ids, &mut hits);
                    scanned += got as u64;
                } else {
                    let mut sub: u64 = 0;
                    while sub < want as u64 {
                        let sub_len = ((want as u64 - sub) as usize).min(64 * 1024);
                        let sub_addr = chunk_addr + sub;
                        let mut sgot: usize = 0;
                        if ReadProcessMemory(
                            GetCurrentProcess(),
                            sub_addr as *const c_void,
                            chunk.as_mut_ptr() as *mut c_void,
                            sub_len,
                            &mut sgot,
                        ) != 0
                            && sgot > 0
                        {
                            scan_chunk(sub_addr, &chunk[..sgot], &ids, &mut hits);
                            scanned += sgot as u64;
                        }
                        sub += sub_len as u64;
                    }
                }
                off += want as u64;
            }
            addr = next.max(addr + 0x1000);
        }
    }

    hits.sort_by_key(|h| h.addr);
    let _ = writeln!(logf, "regions={} scanned={:.0}MB hits={}", region_count, scanned as f64 / 1048576.0, hits.len());
    let bin_path = dir.join("hits3.bin");
    if let Ok(mut bf) = OpenOptions::new().create(true).write(true).truncate(true).open(&bin_path) {
        let _ = bf.write_all(&(hits.len() as u32).to_le_bytes());
        for h in hits.iter() {
            let _ = bf.write_all(&h.addr.to_le_bytes());
            let _ = bf.write_all(&h.id.to_le_bytes());
        }
        let _ = bf.flush();
    }
    let _ = writeln!(logf, "wrote {}", bin_path.display());
    let _ = logf.flush();
}

#[no_mangle]
pub extern "system" fn DllMain(_module: *mut c_void, reason: u32, _reserved: *mut c_void) -> i32 {
    if reason == 1 {
        std::thread::spawn(|| {
            probe_main();
        });
    }
    1
}