//! 原神进程内内存探测 DLL v6（两阶段差分快照）
//! 阶段 A：全量扫描私有 RW 中 124 个已知 avatarId 的 u32 命中 → tmp\hitsA.bin，写 tmp\probe6_phaseA_done.txt
//! 等待 tmp\probe6_go.txt 出现（用户在此期间切换角色）
//! 阶段 B：再扫一遍 → tmp\hitsB.bin，写 tmp\probe6_done.txt
//! 离线对比同一地址在 A/B 两阶段的 (idA, idB)，找“从当前角色 X 变成 Y”的槽位。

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

fn is_skipped(skips: &[SkipRange], addr: u64, len: u64) -> bool {
    let end = addr.saturating_add(len);
    skips.iter().any(|r| addr < r.end && end > r.start)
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

unsafe fn full_scan(ids: &[u32], hits: &mut Vec<Hit>, chunk: &mut [u8], skips: &[SkipRange], logf: &mut fs::File) -> (u32, u64) {
    let chunk_len = chunk.len();
    let mut region_count = 0u32;
    let mut scanned: u64 = 0;
    let mut addr: u64 = 0x10000;
    let mut mbi: MemoryBasicInformation64 = std::mem::zeroed();
    let mut last_report = 0u64;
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
            if is_skipped(skips, chunk_addr, want as u64) {
                off += want as u64;
                continue;
            }
            let mut got: usize = 0;
            let ok = ReadProcessMemory(GetCurrentProcess(), chunk_addr as *const c_void, chunk.as_mut_ptr() as *mut c_void, want, &mut got);
            if ok != 0 && got > 0 {
                scan_chunk(chunk_addr, &chunk[..got], ids, hits);
                scanned += got as u64;
            } else {
                let mut sub: u64 = 0;
                while sub < want as u64 {
                    let sub_len = ((want as u64 - sub) as usize).min(64 * 1024);
                    let sub_addr = chunk_addr + sub;
                    let mut sgot: usize = 0;
                    if ReadProcessMemory(GetCurrentProcess(), sub_addr as *const c_void, chunk.as_mut_ptr() as *mut c_void, sub_len, &mut sgot) != 0 && sgot > 0 {
                        scan_chunk(sub_addr, &chunk[..sgot], ids, hits);
                        scanned += sgot as u64;
                    }
                    sub += sub_len as u64;
                }
            }
            off += want as u64;
        }
        if scanned.saturating_sub(last_report) >= 512 * 1024 * 1024 {
            last_report = scanned;
            let _ = writeln!(logf, "  progress scanned={:.0}MB hits={}", scanned as f64 / 1048576.0, hits.len());
            let _ = logf.flush();
        }
        addr = next.max(addr + 0x1000);
    }
    (region_count, scanned)
}

fn write_hits(path: &PathBuf, hits: &mut Vec<Hit>) {
    hits.sort_by_key(|h| h.addr);
    if let Ok(mut bf) = OpenOptions::new().create(true).write(true).truncate(true).open(path) {
        let _ = bf.write_all(&(hits.len() as u32).to_le_bytes());
        for h in hits.iter() {
            let _ = bf.write_all(&h.addr.to_le_bytes());
            let _ = bf.write_all(&h.id.to_le_bytes());
        }
        let _ = bf.flush();
    }
}

fn probe_main() {
    let dir = PathBuf::from(r"D:\GenshinElementLed\tmp");
    let _ = fs::create_dir_all(&dir);
    let log_path = dir.join("avatar_inproc6.log");
    let mut logf = match OpenOptions::new().create(true).write(true).truncate(true).open(&log_path) {
        Ok(f) => f,
        Err(_) => return,
    };
    let _ = writeln!(logf, "probe v6 started");
    let _ = logf.flush();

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

    let chunk_len: usize = 2 * 1024 * 1024;
    let mut chunk = vec![0u8; chunk_len];
    let mut hits: Vec<Hit> = Vec::with_capacity(MAX_HITS);
    let mut skips: Vec<SkipRange> = Vec::with_capacity(8);
    let s0 = chunk.as_ptr() as u64;
    skips.push(SkipRange { start: s0, end: s0 + chunk_len as u64 });
    let h0 = hits.as_ptr() as u64;
    skips.push(SkipRange { start: h0, end: h0 + (MAX_HITS * 16) as u64 });
    let i0 = ids.as_ptr() as u64;
    skips.push(SkipRange { start: i0, end: i0 + ids.capacity() as u64 * 4 });

    // ---- 阶段 A ----
    let (rc, scanned) = unsafe { full_scan(&ids, &mut hits, &mut chunk, &skips, &mut logf) };
    write_hits(&dir.join("hitsA.bin"), &mut hits);
    let _ = writeln!(logf, "phase A done: regions={} scanned={:.0}MB hits={}", rc, scanned as f64 / 1048576.0, hits.len());
    let _ = logf.flush();
    let _ = fs::write(dir.join("probe6_phaseA_done.txt"), format!("hits={}\n", hits.len()));

    // ---- 等待触发文件 ----
    let go = dir.join("probe6_go.txt");
    loop {
        if go.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    let _ = writeln!(logf, "trigger found, starting phase B");
    let _ = logf.flush();

    // ---- 阶段 B ----
    hits.clear();
    let (rc2, scanned2) = unsafe { full_scan(&ids, &mut hits, &mut chunk, &skips, &mut logf) };
    write_hits(&dir.join("hitsB.bin"), &mut hits);
    let _ = writeln!(logf, "phase B done: regions={} scanned={:.0}MB hits={}", rc2, scanned2 as f64 / 1048576.0, hits.len());
    let _ = fs::write(dir.join("probe6_done.txt"), format!("hits={}\n", hits.len()));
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