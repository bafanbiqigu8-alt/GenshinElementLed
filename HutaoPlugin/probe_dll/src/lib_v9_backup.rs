//! 进程内类结构探测 DLL v9：IL2CPP klass.name 反查
//! 思路：
//!  1) 全内存搜索类名字符串（EntityActor / VCBaseCombat / BaseEntity / Avatar ...）
//!  2) 全内存搜索指向这些字符串的指针 P，按 UC 资料 klass.name 在 +0x20，则 klass = P - 0x20
//!  3) 校验 klass 头部（+0x00 为可读的 image 指针等），转储 klass 头 0x100 字节
//!  4) 全内存搜索指向 klass 的指针（= 对象头的 klass 字段），转储对象前 0x300 字节，
//!     并检查对象内是否出现已知 avatarId、runtimeId/entityType、component 数组等信息
//! 输出：tmp\klass_scan.txt；日志：tmp\klass_inproc9.log；完成标记：tmp\klass_scan_done.txt
//! 注意：全部用预分配/排序 Vec，不使用 HashMap/HashSet，避免自身哈希表里的键被扫成假命中。

use std::collections::HashSet;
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

const MAX_STR_HITS_PER_PAT: usize = 2000;
const MAX_STR_HITS: usize = 12000;
const MAX_PTR_CANDS: usize = 30000;
const MAX_OBJ_TOTAL: usize = 4000;
const MAX_OBJ_PER_CLASS: usize = 300;
const HEX_DUMP_OBJ_PER_CLASS: usize = 24;
const HEX_DUMP_OBJ_LEN: usize = 0x140;

const PATS: &[&[u8]] = &[
    b"EntityActor\0",
    b"EntityAvatar\0",
    b"VCBaseCombat\0",
    b"BaseEntity\0",
    b"AvatarData\0",
    b"AvatarManager\0",
    b"TeamManager\0",
    b"EntityManager\0",
    b"LocalAvatar\0",
    b"Avatar\0",
];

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

fn readable(mbi: &MemoryBasicInformation64) -> bool {
    if mbi.state != MEM_COMMIT || (mbi.protect & (PAGE_NOACCESS | PAGE_GUARD)) != 0 {
        return false;
    }
    matches!(mbi.typ, 0x20000 | 0x40000 | 0x1000000) && matches!(mbi.protect & 0xFF, 0x02 | 0x04 | 0x08 | 0x20 | 0x40 | 0x80)
}

fn writable_private(mbi: &MemoryBasicInformation64) -> bool {
    mbi.state == MEM_COMMIT && mbi.typ == 0x20000 && (mbi.protect & (PAGE_NOACCESS | PAGE_GUARD)) == 0 && matches!(mbi.protect & 0xFF, 0x04 | 0x08 | 0x40 | 0x80)
}

fn skipped(skips: &[SkipRange], addr: u64, len: u64) -> bool {
    let end = addr.saturating_add(len);
    skips.iter().any(|r| addr < r.end && end > r.start)
}

unsafe fn read_at(addr: u64, out: *mut u8, len: usize) -> bool {
    let mut got: usize = 0;
    ReadProcessMemory(GetCurrentProcess(), addr as *const c_void, out as *mut c_void, len, &mut got) != 0 && got == len
}

unsafe fn read_u64(addr: u64) -> Option<u64> {
    let mut b = [0u8; 8];
    if read_at(addr, b.as_mut_ptr(), 8) {
        Some(u64::from_le_bytes(b))
    } else {
        None
    }
}

fn canonical_ptr(v: u64) -> bool {
    v >= 0x10000 && v < MAX_USER_ADDR
}

fn hex_dump(buf: &[u8], base_addr: u64, prefix: &str, out: &mut String) {
    let mut off = 0usize;
    while off < buf.len() {
        let n = (buf.len() - off).min(16);
        out.push_str(prefix);
        out.push_str(&format!("0x{:X}: ", base_addr + off as u64));
        for i in 0..n {
            out.push_str(&format!("{:02X} ", buf[off + i]));
        }
        out.push('\n');
        off += 16;
    }
}

/// 第一遍：搜索类名字符串
fn pass_strings(chunk: &mut [u8], skips: &[SkipRange], hits: &mut Vec<(u64, usize)>, per_pat: &mut [usize], log: &mut fs::File) -> (u64, u64) {
    let chunk_len = chunk.len();
    let mut regions = 0u64;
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
            if !readable(&mbi) || size > 2 * 1024 * 1024 * 1024 {
                addr = next.max(addr + 0x1000);
                continue;
            }
            regions += 1;
            let mut off: u64 = 0;
            while off < size {
                let want = ((size - off) as usize).min(chunk_len);
                let ca = base + off;
                if skipped(skips, ca, want as u64) {
                    off += want as u64;
                    continue;
                }
                let mut got: usize = 0;
                let ok = ReadProcessMemory(GetCurrentProcess(), ca as *const c_void, chunk.as_mut_ptr() as *mut c_void, want, &mut got);
                if ok != 0 && got > 0 {
                    let buf = &chunk[..got];
                    let mut i = 0usize;
                    while i < buf.len() {
                        let b = buf[i];
                        if matches!(b, b'E' | b'V' | b'B' | b'A' | b'T' | b'L') && (i == 0 || buf[i - 1] == 0) {
                            for (pi, p) in PATS.iter().enumerate() {
                                if buf[i] == p[0] && i + p.len() <= buf.len() && &buf[i..i + p.len()] == *p {
                                    if per_pat[pi] < MAX_STR_HITS_PER_PAT && hits.len() < hits.capacity() {
                                        hits.push((ca + i as u64, pi));
                                        per_pat[pi] += 1;
                                    }
                                }
                            }
                        }
                        i += 1;
                    }
                    scanned += got as u64;
                }
                off += want as u64;
            }
            addr = next.max(addr + 0x1000);
        }
    }
    let _ = writeln!(log, "pass1 strings done: regions={} scanned={:.0}MB hits={} per={:?}", regions, scanned as f64 / 1048576.0, hits.len(), per_pat);
    let _ = log.flush();
    (regions, scanned)
}

/// 第二遍：搜索指向字符串的指针
fn pass_ptr_refs(chunk: &mut [u8], skips: &[SkipRange], str_hits_sorted: &[(u64, usize)], cands: &mut Vec<(u64, u64, usize)>, log: &mut fs::File) -> u64 {
    let chunk_len = chunk.len();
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
            if !readable(&mbi) || size > 2 * 1024 * 1024 * 1024 {
                addr = next.max(addr + 0x1000);
                continue;
            }
            let mut off: u64 = 0;
            while off < size {
                let want = ((size - off) as usize).min(chunk_len);
                let ca = base + off;
                if skipped(skips, ca, want as u64) {
                    off += want as u64;
                    continue;
                }
                let mut got: usize = 0;
                let ok = ReadProcessMemory(GetCurrentProcess(), ca as *const c_void, chunk.as_mut_ptr() as *mut c_void, want, &mut got);
                if ok != 0 && got >= 8 {
                    let buf = &chunk[..got];
                    let start = ((8 - (ca % 8) as usize) % 8) as usize;
                    let mut p = start;
                    while p + 8 <= buf.len() {
                        let v = u64::from_le_bytes([buf[p], buf[p + 1], buf[p + 2], buf[p + 3], buf[p + 4], buf[p + 5], buf[p + 6], buf[p + 7]]);
                        if v >= 0x10000 {
                            if let Ok(idx) = str_hits_sorted.binary_search_by_key(&v, |x| x.0) {
                                if cands.len() < cands.capacity() {
                                    let p_addr = ca + p as u64;
                                    cands.push((p_addr.wrapping_sub(0x20), v, str_hits_sorted[idx].1));
                                }
                            }
                        }
                        p += 8;
                    }
                    scanned += got as u64;
                }
                off += want as u64;
            }
            addr = next.max(addr + 0x1000);
        }
    }
    let _ = writeln!(log, "pass2 ptr refs done: scanned={:.0}MB raw_cands={}", scanned as f64 / 1048576.0, cands.len());
    let _ = log.flush();
    scanned
}

struct KlassInfo {
    klass: u64,
    name_ptr: u64,
    pat: usize,
    image: u64,
    valid: bool,
    head: [u8; 0x100],
}

fn pat_name(pi: usize) -> &'static str {
    let p = PATS[pi];
    std::str::from_utf8(&p[..p.len() - 1]).unwrap_or("?")
}

fn main() {
    let dir = PathBuf::from(r"D:\GenshinElementLed\tmp");
    let _ = fs::create_dir_all(&dir);
    let log_path = dir.join("klass_inproc9.log");
    let mut log = match OpenOptions::new().create(true).write(true).truncate(true).open(&log_path) {
        Ok(f) => f,
        Err(_) => return,
    };
    let _ = writeln!(log, "klass scan v9 started");
    let _ = log.flush();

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
    let id_set: HashSet<u32> = ids.iter().copied().collect();

    // ---- 固定容量缓冲（地址稳定，便于 skip） ----
    let chunk_len: usize = 2 * 1024 * 1024;
    let mut chunk = vec![0u8; chunk_len];
    let mut str_hits: Vec<(u64, usize)> = Vec::with_capacity(MAX_STR_HITS);
    let mut cands: Vec<(u64, u64, usize)> = Vec::with_capacity(MAX_PTR_CANDS);
    // 对象命中：(klass_idx, obj_addr)
    let mut objs: Vec<(usize, u64)> = Vec::with_capacity(MAX_OBJ_TOTAL);

    let mut skips: Vec<SkipRange> = Vec::with_capacity(8);
    let push_skip = |skips: &mut Vec<SkipRange>, ptr: u64, len: usize| {
        skips.push(SkipRange { start: ptr, end: ptr + len as u64 });
    };
    push_skip(&mut skips, chunk.as_ptr() as u64, chunk_len);
    push_skip(&mut skips, str_hits.as_ptr() as u64, MAX_STR_HITS * std::mem::size_of::<(u64, usize)>());
    push_skip(&mut skips, cands.as_ptr() as u64, MAX_PTR_CANDS * std::mem::size_of::<(u64, u64, usize)>());
    push_skip(&mut skips, objs.as_ptr() as u64, MAX_OBJ_TOTAL * std::mem::size_of::<(usize, u64)>());
    push_skip(&mut skips, ids.as_ptr() as u64, ids.capacity() * 4);

    // ---- pass 1 ----
    let mut per_pat = vec![0usize; PATS.len()];
    pass_strings(&mut chunk, &skips, &mut str_hits, &mut per_pat, &mut log);

    // 按字符串地址排序去重（保留第一个 pattern）
    str_hits.sort_unstable_by_key(|x| x.0);
    str_hits.dedup_by_key(|x| x.0);
    for (pi, p) in PATS.iter().enumerate() {
        let _ = writeln!(log, "  pattern {}: {} hits", pat_name(pi), per_pat[pi]);
        let _ = p.len();
    }
    let _ = log.flush();

    // ---- pass 2 ----
    pass_ptr_refs(&mut chunk, &skips, &str_hits, &mut cands, &mut log);

    // ---- klass 候选校验 ----
    let mut klasses: Vec<KlassInfo> = Vec::new();
    let mut invalid_samples: Vec<(u64, u64, usize)> = Vec::new();
    // 不用 HashSet 去重（其键会残留 klass 指针，干扰 pass3），改为排序后线性去重
    cands.sort_unstable_by_key(|c| c.0);
    let mut last_klass: u64 = u64::MAX;
    for &(klass, name_ptr, pat) in cands.iter() {
        if klass == last_klass {
            continue;
        }
        last_klass = klass;
        let mut head = [0u8; 0x100];
        let mut valid = false;
        let mut image = 0u64;
        if klass % 8 == 0 && unsafe { read_at(klass, head.as_mut_ptr(), 0x100) } {
            let image_ptr = u64::from_le_bytes([head[0], head[1], head[2], head[3], head[4], head[5], head[6], head[7]]);
            let name_field = u64::from_le_bytes([head[0x20], head[0x21], head[0x22], head[0x23], head[0x24], head[0x25], head[0x26], head[0x27]]);
            if name_field == name_ptr && canonical_ptr(image_ptr) && unsafe { read_u64(image_ptr) }.is_some() {
                valid = true;
                image = image_ptr;
            }
        }
        if valid {
            klasses.push(KlassInfo { klass, name_ptr, pat, image, valid, head });
        } else {
            if invalid_samples.len() < 60 {
                invalid_samples.push((klass, name_ptr, pat));
            }
            klasses.push(KlassInfo { klass, name_ptr, pat, image, valid, head });
        }
    }
    let valid_count = klasses.iter().filter(|k| k.valid).count();
    let _ = writeln!(log, "klass candidates: total={} valid={}", klasses.len(), valid_count);
    let _ = log.flush();

    // 排序有效 klass 表用于 pass3 查找（该 Vec 也加入 skip）
    let mut klass_keys: Vec<(u64, usize)> = Vec::new();
    for (i, k) in klasses.iter().enumerate() {
        if k.valid {
            klass_keys.push((k.klass, i));
        }
    }
    klass_keys.sort_unstable_by_key(|x| x.0);
    push_skip(&mut skips, klass_keys.as_ptr() as u64, klass_keys.capacity() * std::mem::size_of::<(u64, usize)>());
    push_skip(&mut skips, klasses.as_ptr() as u64, klasses.capacity() * std::mem::size_of::<KlassInfo>());

    // ---- pass 3：对象实例扫描（只扫私有可写内存） ----
    let mut per_class_count: Vec<usize> = vec![0usize; klasses.len()];
    {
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
                    if skipped(&skips, ca, want as u64) {
                        off += want as u64;
                        continue;
                    }
                    let mut got: usize = 0;
                    let ok = ReadProcessMemory(GetCurrentProcess(), ca as *const c_void, chunk.as_mut_ptr() as *mut c_void, want, &mut got);
                    if ok != 0 && got >= 8 {
                        let buf = &chunk[..got];
                        let start = ((8 - (ca % 8) as usize) % 8) as usize;
                        let mut p = start;
                        while p + 8 <= buf.len() {
                            let v = u64::from_le_bytes([buf[p], buf[p + 1], buf[p + 2], buf[p + 3], buf[p + 4], buf[p + 5], buf[p + 6], buf[p + 7]]);
                            if v >= 0x10000 {
                                if let Ok(idx) = klass_keys.binary_search_by_key(&v, |x| x.0) {
                                    let ki = klass_keys[idx].1;
                                    if per_class_count[ki] < MAX_OBJ_PER_CLASS && objs.len() < objs.capacity() {
                                        objs.push((ki, ca + p as u64));
                                        per_class_count[ki] += 1;
                                    }
                                }
                            }
                            p += 8;
                        }
                        scanned += got as u64;
                    }
                    off += want as u64;
                }
                addr = next.max(addr + 0x1000);
            }
        }
        let _ = writeln!(log, "pass3 objects done: scanned={:.0}MB objs={}", scanned as f64 / 1048576.0, objs.len());
        let _ = log.flush();
    }

    // ---- 输出 ----
    let out_path = dir.join("klass_scan.txt");
    let mut out = String::with_capacity(4 * 1024 * 1024);
    out.push_str(&format!("# klass scan v9\n# pattern hits: {:?}\n# ptr refs: {}\n# klass cands: {}\n", per_pat, cands.len(), klasses.len()));
    for pi in 0..PATS.len() {
        out.push_str(&format!("# pattern {} hits: {}\n", pat_name(pi), per_pat[pi]));
        let addrs: Vec<String> = str_hits.iter().filter(|x| x.1 == pi).take(64).map(|x| format!("0x{:X}", x.0)).collect();
        out.push_str(&format!("#   str addrs(first 64): {}\n", addrs.join(", ")));
    }

    out.push_str("\n==== KLASSES ====\n");
    for k in klasses.iter() {
        if !k.valid {
            continue;
        }
        let qwords: Vec<String> = (0..0x80).step_by(8).map(|o| format!("+{:02X}=0x{:X}", o, u64::from_le_bytes([
            k.head[o], k.head[o + 1], k.head[o + 2], k.head[o + 3], k.head[o + 4], k.head[o + 5], k.head[o + 6], k.head[o + 7],
        ]))).collect();
        out.push_str(&format!("KLASS pat={} klass=0x{:X} name_ptr=0x{:X} image=0x{:X}\n", pat_name(k.pat), k.klass, k.name_ptr, k.image));
        out.push_str(&format!("  qwords: {}\n", qwords.join(" ")));
        hex_dump(&k.head, k.klass, "  ", &mut out);
    }

    out.push_str("\n==== INVALID REF SAMPLES ====\n");
    for &(klass, name_ptr, pat) in invalid_samples.iter() {
        out.push_str(&format!("INVALID pat={} klass_cand=0x{:X} name_ptr=0x{:X}\n", pat_name(pat), klass, name_ptr));
    }

    out.push_str("\n==== OBJECTS ====\n");
    let mut per_class_dumped: Vec<usize> = vec![0usize; klasses.len()];
    for &(ki, obj) in objs.iter() {
        let k = &klasses[ki];
        let mut buf = [0u8; 0x300];
        let got_ok = unsafe { read_at(obj, buf.as_mut_ptr(), buf.len()) };
        let avail = if got_ok { 0x300usize } else { 0 };
        let rid = u32::from_le_bytes([buf[0x08], buf[0x09], buf[0x0A], buf[0x0B]]);
        let etype = u32::from_le_bytes([buf[0x0C], buf[0x0D], buf[0x0E], buf[0x0F]]);
        let comp_ptr = u64::from_le_bytes([buf[0x38], buf[0x39], buf[0x3A], buf[0x3B], buf[0x3C], buf[0x3D], buf[0x3E], buf[0x3F]]);
        let comp_cnt = u32::from_le_bytes([buf[0x40], buf[0x41], buf[0x42], buf[0x43]]);
        let mut id_hits: Vec<String> = Vec::new();
        if avail == 0x300 {
            let mut off = 0usize;
            while off + 4 <= 0x300 {
                let v = u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]);
                if id_set.contains(&v) {
                    id_hits.push(format!("+0x{:X}:{}", off, v));
                }
                off += 4;
            }
        }
        out.push_str(&format!(
            "OBJ pat={} klass=0x{:X} obj=0x{:X} ok={} rid={} etype={} +38=0x{:X} +40={} ids=[{}]\n",
            pat_name(k.pat), k.klass, obj, got_ok, rid, etype, comp_ptr, comp_cnt, id_hits.join(",")
        ));
        if per_class_dumped[ki] < HEX_DUMP_OBJ_PER_CLASS && got_ok {
            per_class_dumped[ki] += 1;
            hex_dump(&buf[..HEX_DUMP_OBJ_LEN], obj, "  ", &mut out);
        }
    }

    let _ = fs::write(&out_path, out);
    let _ = fs::write(dir.join("klass_scan_done.txt"), format!("klasses={} objs={}\n", valid_count, objs.len()));
    let _ = writeln!(log, "done: written {}", out_path.display());
    let _ = log.flush();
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