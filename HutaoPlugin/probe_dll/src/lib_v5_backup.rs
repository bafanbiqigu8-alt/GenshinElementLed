//! 原神进程内内存探测 DLL v5（快速玩家存档 JSON 转储）
//! 先只扫描低 2GB 私有 RW（上次命中位于 0x3A76D53 / 0x528C3068），找到 UID JSON 标记后
//! 回溯/前向定位完整 C 字符串并整段写到 tmp\json_blobs\blob_<start>.bin；找不到再全量扫描。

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
const LOW_LIMIT: u64 = 0x0000_0000_9000_0000; // 2.25 GB
const MAX_HITS: usize = 64;
const BACK_LIMIT: u64 = 96 * 1024 * 1024;
const FWD_LIMIT: u64 = 160 * 1024 * 1024;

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
    if !(mbi.state == MEM_COMMIT && mbi.typ == 0x20000 && (mbi.protect & (PAGE_NOACCESS | PAGE_GUARD)) == 0) {
        return false;
    }
    matches!(mbi.protect & 0xFF, 0x04 | 0x08 | 0x40 | 0x80)
}

fn readable(mbi: &MemoryBasicInformation64) -> bool {
    if !(mbi.state == MEM_COMMIT && (mbi.protect & (PAGE_NOACCESS | PAGE_GUARD)) == 0) {
        return false;
    }
    let p = mbi.protect & 0xFF;
    matches!(p, 0x02 | 0x04 | 0x08 | 0x20 | 0x40 | 0x80)
}

fn is_skipped(skips: &[SkipRange], addr: u64, len: u64) -> bool {
    let end = addr.saturating_add(len);
    skips.iter().any(|r| addr < r.end && end > r.start)
}

unsafe fn read_exact(addr: u64, buf: &mut [u8]) -> bool {
    let mut got: usize = 0;
    let ok = ReadProcessMemory(GetCurrentProcess(), addr as *const c_void, buf.as_mut_ptr() as *mut c_void, buf.len(), &mut got);
    ok != 0 && got == buf.len()
}

unsafe fn page_readable(addr: u64) -> bool {
    let mut mbi: MemoryBasicInformation64 = std::mem::zeroed();
    let q = VirtualQuery(addr as *const c_void, &mut mbi, std::mem::size_of::<MemoryBasicInformation64>());
    q != 0 && readable(&mbi) && addr >= mbi.base_address && addr < mbi.base_address + mbi.region_size
}

unsafe fn find_start(addr: u64) -> u64 {
    let first_page = addr & !0xFFFu64;
    let mut page = first_page;
    let mut buf = vec![0u8; 4096];
    let mut scanned = 0u64;
    let limit = addr.saturating_sub(BACK_LIMIT);
    loop {
        if !page_readable(page) || !read_exact(page, &mut buf) {
            return page + 0x1000;
        }
        let end_off = if page == first_page { ((addr - page) as usize).min(4096) } else { 4096 };
        for i in (0..end_off).rev() {
            if buf[i] == 0 {
                return page + i as u64 + 1;
            }
        }
        scanned += end_off as u64;
        if page < 0x1000 || page <= limit || scanned > BACK_LIMIT {
            return page;
        }
        page -= 0x1000;
    }
}

unsafe fn find_end(addr: u64) -> u64 {
    let first_page = addr & !0xFFFu64;
    let mut page = first_page;
    let mut buf = vec![0u8; 4096];
    let mut scanned = 0u64;
    loop {
        if !page_readable(page) || !read_exact(page, &mut buf) {
            return page;
        }
        let start_off = if page == first_page { (addr - page) as usize } else { 0 };
        for i in start_off..4096 {
            if buf[i] == 0 {
                return page + i as u64;
            }
        }
        scanned += (4096 - start_off) as u64;
        if scanned > FWD_LIMIT {
            return page + 4096;
        }
        page += 0x1000;
    }
}

fn find_sub(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

unsafe fn scan_range(
    start_addr: u64,
    end_addr: u64,
    needles: &[&[u8]],
    chunk: &mut [u8],
    skips: &[SkipRange],
    hits: &mut Vec<u64>,
    scanned: &mut u64,
) -> u32 {
    let mut region_count = 0u32;
    let mut addr = start_addr;
    let mut mbi: MemoryBasicInformation64 = std::mem::zeroed();
    let chunk_len = chunk.len();
    while addr < end_addr {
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
            if is_skipped(skips, chunk_addr, want as u64) {
                off += want as u64;
                continue;
            }
            let mut got: usize = 0;
            let ok = ReadProcessMemory(GetCurrentProcess(), chunk_addr as *const c_void, chunk.as_mut_ptr() as *mut c_void, want, &mut got);
            if ok != 0 && got > 0 {
                *scanned += got as u64;
                let sl = &chunk[..got];
                for nd in needles.iter() {
                    let mut from = 0usize;
                    while from + nd.len() <= sl.len() && hits.len() < MAX_HITS {
                        if let Some(p) = find_sub(&sl[from..], nd) {
                            let a = chunk_addr + (from + p) as u64;
                            hits.push(a);
                            from += p + nd.len();
                        } else {
                            break;
                        }
                    }
                }
            }
            off += want as u64;
        }
        addr = next.max(addr + 0x1000);
    }
    region_count
}

fn probe_main() {
    let dir = PathBuf::from(r"D:\GenshinElementLed\tmp");
    let _ = fs::create_dir_all(&dir);
    let out_dir = dir.join("json_blobs");
    let _ = fs::create_dir_all(&out_dir);
    let log_path = dir.join("avatar_inproc5.log");
    let mut logf = match OpenOptions::new().create(true).write(true).truncate(true).open(&log_path) {
        Ok(f) => f,
        Err(_) => return,
    };
    let _ = writeln!(logf, "probe v5 started");
    let _ = logf.flush();

    let needles: [&[u8]; 3] = [b"{\"uid\":212718643,", b"\\\"uid\\\":212718643", b"\"uid\":212718643"];
    let mut hits: Vec<u64> = Vec::with_capacity(MAX_HITS);
    let chunk_len: usize = 2 * 1024 * 1024;
    let mut chunk = vec![0u8; chunk_len];
    let mut skips: Vec<SkipRange> = Vec::with_capacity(16);
    let s0 = chunk.as_ptr() as u64;
    skips.push(SkipRange { start: s0, end: s0 + chunk_len as u64 });
    let h0 = hits.as_ptr() as u64;
    skips.push(SkipRange { start: h0, end: h0 + (MAX_HITS * 8) as u64 });
    let n0 = needles.as_ptr() as u64;
    skips.push(SkipRange { start: n0, end: n0 + 64 });

    let mut scanned: u64 = 0;
    let rc = unsafe { scan_range(0x10000, LOW_LIMIT, &needles, &mut chunk, &skips, &mut hits, &mut scanned) };
    let _ = writeln!(logf, "phase A low2G: regions={} scanned={:.0}MB hits={}", rc, scanned as f64 / 1048576.0, hits.len());
    let _ = logf.flush();
    if hits.is_empty() {
        let rc2 = unsafe { scan_range(LOW_LIMIT, MAX_USER_ADDR, &needles, &mut chunk, &skips, &mut hits, &mut scanned) };
        let _ = writeln!(logf, "phase B full: regions={} scanned={:.0}MB hits={}", rc2, scanned as f64 / 1048576.0, hits.len());
        let _ = logf.flush();
    }
    hits.sort_unstable();
    hits.dedup();
    for a in hits.iter() {
        let _ = writeln!(logf, "marker 0x{:X}", a);
    }
    let _ = logf.flush();

    let mut done_starts: Vec<u64> = Vec::new();
    for a in hits.iter() {
        let a = *a;
        let (start, end) = unsafe {
            let s = find_start(a);
            let e = find_end(a);
            (s, e)
        };
        let _ = writeln!(logf, "marker 0x{:X} -> [0x{:X},0x{:X}) len={}", a, start, end, end.saturating_sub(start));
        let _ = logf.flush();
        if end <= start || end - start < 256 || done_starts.iter().any(|s| *s == start) {
            continue;
        }
        done_starts.push(start);
        let len = (end - start) as usize;
        let bin_path = out_dir.join(format!("blob_{:X}.bin", start));
        let mut f = match OpenOptions::new().create(true).write(true).truncate(true).open(&bin_path) {
            Ok(f) => f,
            Err(_) => continue,
        };
        let mut cur = start;
        while cur < end {
            let n = ((end - cur) as usize).min(1024 * 1024);
            let mut b = vec![0u8; n];
            if unsafe { read_exact(cur, &mut b) } {
                let _ = f.write_all(&b);
                cur += n as u64;
            } else {
                break;
            }
        }
        let _ = f.flush();
        let _ = writeln!(logf, "  wrote {} ({} bytes)", bin_path.display(), len);
        let _ = logf.flush();
    }
    let _ = writeln!(logf, "done");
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