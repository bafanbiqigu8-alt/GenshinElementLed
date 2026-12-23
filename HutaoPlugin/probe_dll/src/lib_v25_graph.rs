//! v25：从各 klass 的“真实对象”种子出发做指针 BFS（≤3 层、≤4000 节点），
//! 在访问到的内存里找 10000000..10000150 的 u32，并输出命中地址+链路。
//! 输出：tmp\graph_v25.txt / .log / _done.txt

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

unsafe fn rd(addr: u64, buf: &mut [u8]) -> bool {
    let mut got: usize = 0;
    ReadProcessMemory(GetCurrentProcess(), addr as *const c_void, buf.as_mut_ptr() as *mut c_void, buf.len(), &mut got) != 0 && got == buf.len()
}

const TARGETS: &[(&str, u64)] = &[
    ("ActorManager", 0x50005D6B7F0),
    ("Player", 0x50001A49730),
    ("AvatarActor", 0x50007EF1670),
    ("EntityActor", 0x50001768A48),
    ("BaseActor", 0x50001768F30),
    ("AvatarInfo", 0x500068B6030),
    ("Avatar", 0x50006A26EF8),
    ("AvatarState", 0x50006B16570),
    ("AvatarStateData", 0x50006B16F90),
    ("Entity", 0x5000405B1C8),
    ("ActorManagerData", 0x50005013220),
    ("Team", 0x500072832D8),
    ("SelfTeam", 0x50007283500),
];

fn valid_ptr(p: u64) -> bool {
    if p < 0x10000 || p >= 0x7FF000000000 { return false; }
    if (0x50000000000..0x50020000000).contains(&p) { return false; }   // 元数据/klass 区
    if (0x7FF600000000..0x7FF700000000).contains(&p) { return false; } // 模块代码
    true
}

struct Node { addr: u64, depth: u8, parent: usize, klass: u64 }

fn main() {
    let dir = PathBuf::from(r"D:\GenshinElementLed\tmp");
    let _ = fs::create_dir_all(&dir);
    let mut log = match OpenOptions::new().create(true).write(true).truncate(true).open(dir.join("graph_v25.log")) {
        Ok(f) => f, Err(_) => return,
    };
    let _ = writeln!(log, "v25 graph bfs start");
    let _ = log.flush();

    // ---- 1) 找种子（带 +8<0x1000 过滤） ----
    let mut seeds: Vec<(u64, u64, &str)> = Vec::new();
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
                            for (nm, ta) in TARGETS.iter() {
                                if v == *ta {
                                    let ha = ca + p as u64;
                                    let mut h = [0u8; 8];
                                    if rd(ha + 8, &mut h) {
                                        let q8 = u64::from_le_bytes(h);
                                        if q8 < 0x1000 && seeds.len() < 300 { seeds.push((ha, *ta, nm)); }
                                    }
                                }
                            }
                        }
                        p += 8;
                    }
                }
                off += want as u64;
            }
            addr = next;
        }
    }
    let _ = writeln!(log, "seeds: {}", seeds.len());
    for (a, _k, nm) in &seeds { let _ = writeln!(log, "  seed {} @0x{:X}", nm, a); }

    // ---- 2) BFS ----
    let mut nodes: Vec<Node> = Vec::new();
    let mut index: HashMap<u64, usize> = HashMap::new();
    let mut hits: Vec<(u64, u64, u32, usize)> = Vec::new(); // (addr, val, off, nodeidx)
    let max_nodes = 4000usize;
    let max_depth = 3u8;
    let node_len = 0x100usize;
    for &(sa, k, _nm) in &seeds {
        if !index.contains_key(&sa) && nodes.len() < max_nodes {
            index.insert(sa, nodes.len());
            nodes.push(Node { addr: sa, depth: 0, parent: usize::MAX, klass: k });
        }
    }
    let mut i = 0usize;
    let mut buf = [0u8; 0x100];
    while i < nodes.len() {
        let na = nodes[i].addr;
        let nd = nodes[i].depth;
        let nk = nodes[i].klass;
        if unsafe { rd(na, &mut buf) } {
            // 扫描 u32 候选值
            for k in (0..node_len - 4).step_by(4) {
                let v = u32::from_le_bytes([buf[k], buf[k + 1], buf[k + 2], buf[k + 3]]);
                if (10_000_000..=10_000_150).contains(&v) && hits.len() < 2000 {
                    hits.push((na + k as u64, 0, v, i));
                }
            }
            if nd < max_depth {
                for k in 0..(node_len / 8) {
                    let p = u64::from_le_bytes([buf[k * 8], buf[k * 8 + 1], buf[k * 8 + 2], buf[k * 8 + 3], buf[k * 8 + 4], buf[k * 8 + 5], buf[k * 8 + 6], buf[k * 8 + 7]]);
                    if valid_ptr(p) && !index.contains_key(&p) && nodes.len() < max_nodes {
                        let mut hdr = [0u8; 0x18];
                        if unsafe { rd(p, &mut hdr) } {
                            let kl = u64::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3], hdr[4], hdr[5], hdr[6], hdr[7]]);
                            let q8 = u64::from_le_bytes([hdr[8], hdr[9], hdr[10], hdr[11], hdr[12], hdr[13], hdr[14], hdr[15]]);
                            // 只把“像对象”（+8 很小）或 metadata/指针表 收进来
                            if (0x50000000000..0x50010000000).contains(&kl) || q8 < 0x1000 {
                                index.insert(p, nodes.len());
                                nodes.push(Node { addr: p, depth: nd + 1, parent: i, klass: if (0x50000000000..0x50010000000).contains(&kl) { kl } else { 0 } });
                            }
                        }
                    }
                }
            }
        }
        i += 1;
        if i % 500 == 0 { let _ = writeln!(log, "  bfs {} nodes, {} hits", i, hits.len()); let _ = log.flush(); }
    }
    let _ = writeln!(log, "bfs done nodes={} hits={}", nodes.len(), hits.len());

    // ---- 3) klasses 名解析表（部分已知） ----
    let names: HashMap<u64, &str> = TARGETS.iter().map(|(n, k)| (*k, *n)).collect();
    let mut out = String::new();
    out.push_str("# v25 BFS 命中 10000000..10000150 u32\n");
    for (ha, _z, v, ni) in &hits {
        // 链路
        let mut chain = Vec::new();
        let mut cur = *ni;
        let mut guard = 0;
        while cur != usize::MAX && guard < 10 {
            chain.push(cur);
            cur = nodes[cur].parent;
            guard += 1;
        }
        chain.reverse();
        let mut s = String::new();
        for (ci, &c) in chain.iter().enumerate() {
            let kn = names.get(&nodes[c].klass).cloned().unwrap_or("?");
            if ci > 0 { s.push('>'); }
            s.push_str(&format!("0x{:X}({})", nodes[c].addr, kn));
        }
        out.push_str(&format!("HIT @0x{:X} val={} off=+0x{:X}\n   chain: {}\n", ha, v, ha - nodes[*ni].addr, s));
    }
    // 附带：各 seed 的深度/子节点统计
    out.push_str("\n# nodes overview (depth<=1)\n");
    for (idx, n) in nodes.iter().enumerate() {
        if n.depth <= 1 {
            let kn = names.get(&n.klass).cloned().unwrap_or("?");
            out.push_str(&format!("node[{}] @0x{:X} d={} klass={}\n", idx, n.addr, n.depth, kn));
        }
    }
    let _ = fs::write(dir.join("graph_v25.txt"), out);
    let _ = fs::write(dir.join("graph_v25_done.txt"), format!("nodes={} hits={}\n", nodes.len(), hits.len()));
    let _ = writeln!(log, "written graph_v25.txt");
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