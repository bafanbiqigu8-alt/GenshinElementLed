//! v18：确认 7.3 的“运行时类/metadata usage”结构
//! 依据：对元数据类记录里方法指针（0x7ff6… 代码）做反汇编，
//! 几乎所有方法都会做：mov rax,[rip-0x7a7a4e5] → 全局 G；mov rax,[rax+0x24ed0] → A；
//! 再从 A+0x19xxxx 取一个 qword（判空后跳 il2cpp_codegen 初始化）。
//! 这里直接读 G → A → A+0x197000 一带的 qword，看看它们是不是指向运行时 Il2CppClass
//! （+0x20 处有 ASCII 类名），从而拿到“真运行时类”的地址。

use std::ffi::c_void;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

type Handle = *mut c_void;
type Bool = i32;
const MEM_COMMIT: u32 = 0x1000;
const PAGE_NOACCESS: u32 = 0x01;
const PAGE_GUARD: u32 = 0x100;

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

fn rb(addr: u64) -> Option<u8> {
    let mut b = [0u8; 1];
    if read_mem(addr, &mut b) {
        Some(b[0])
    } else {
        None
    }
}

fn rstr(addr: u64, max: usize) -> Option<String> {
    let mut buf = vec![0u8; max];
    if !read_mem(addr, &mut buf) {
        return None;
    }
    let mut n = 0usize;
    while n < buf.len() && buf[n] != 0 {
        if !(0x20..0x7f).contains(&buf[n]) {
            return None;
        }
        n += 1;
    }
    if n < 2 {
        return None;
    }
    Some(String::from_utf8_lossy(&buf[..n]).to_string())
}

/// 尝试把 p 当作“类对象”，读 p+0x20 处的名字指针
fn name_of(p: u64) -> Option<String> {
    let np = rq(p.checked_add(0x20)?)?;
    rstr(np, 64)
}

fn dump_qwords(out: &mut String, start: u64, cnt: usize) {
    for i in 0..cnt {
        let a = start + (i * 8) as u64;
        match rq(a) {
            Some(v) => {
                let mut extra = String::new();
                if v >= 0x10000 {
                    if let Some(nm) = name_of(v) {
                        extra = format!("  <- name@+0x20 = {}", nm);
                    } else if let Some(s) = rstr(v, 40) {
                        extra = format!("  <- ascii \"{}\"", s);
                    }
                }
                out.push_str(&format!("  +0x{:04X} @0x{:X}: {:016X}{}\n", i * 8, a, v, extra));
            }
            None => out.push_str(&format!("  +0x{:04X} @0x{:X}: <unreadable>\n", i * 8, a)),
        }
    }
}

fn main() {
    let dir = PathBuf::from(r"D:\GenshinElementLed\tmp");
    let _ = fs::create_dir_all(&dir);
    let mut log = match OpenOptions::new().create(true).write(true).truncate(true).open(dir.join("metause_v18.log")) {
        Ok(f) => f,
        Err(_) => return,
    };
    let _ = writeln!(log, "v18 start");
    let _ = log.flush();

    let hmod = unsafe { GetModuleHandleW(std::ptr::null()) } as u64;
    let _ = writeln!(log, "hModule(base) = 0x{:X}", hmod);

    let mut out = String::new();
    out.push_str(&format!("# v18 metadata usage probe\nmodule base=0x{:X}\n", hmod));

    // 1) 全局 G：几乎每个方法都读它
    let g_addr = hmod + 0x56ED890;
    let g = rq(g_addr);
    out.push_str(&format!("G @0x{:X} = {:?}\n", g_addr, g.map(|v| format!("0x{:X}", v))));
    if let Some(g) = g {
        if let Some((rb, rs, _)) = region_of(g) {
            out.push_str(&format!("  G region base=0x{:X} size=0x{:X}\n", rb, rs));
        }
        let mut head = [0u8; 0x40];
        if read_mem(g, &mut head) {
            out.push_str(&format!("  G[0..0x40] = {}\n", hex(&head)));
        }
        // 2) A = [G + 0x24ED0]
        if let Some(a) = rq(g + 0x24ED0) {
            out.push_str(&format!("A = [G+0x24ED0] = 0x{:X}\n", a));
            if let Some((rb, rs, _)) = region_of(a) {
                out.push_str(&format!("  A region base=0x{:X} size=0x{:X}\n", rb, rs));
            }
            let mut h2 = [0u8; 0x40];
            if read_mem(a, &mut h2) {
                out.push_str(&format!("  A[0..0x40] = {}\n", hex(&h2)));
            }
            // 3) 来自各方法的单点槽位
            for off in [0x1971A8u64, 0x197520, 0x1973D0, 0x1974E0] {
                match rq(a.wrapping_add(off)) {
                    Some(v) => {
                        let mut extra = String::new();
                        if v >= 0x10000 {
                            if let Some(nm) = name_of(v) {
                                extra = format!("  name@+0x20={}", nm);
                            }
                        }
                        out.push_str(&format!("slot A+0x{:X} = 0x{:X}{}\n", off, v, extra));
                    }
                    None => out.push_str(&format!("slot A+0x{:X} unreadable\n", off)),
                }
            }
            // 4) 扫 A+0x197000 一带 0x800 字节
            out.push_str("\n== dump A+0x197000 (0x600 bytes) ==\n");
            dump_qwords(&mut out, a.wrapping_add(0x197000), 0xC0);
            out.push_str("\n== dump A+0x24ED0 (0x80 bytes) ==\n");
            dump_qwords(&mut out, g.wrapping_add(0x24ED0), 16);
        } else {
            out.push_str("A unreadable\n");
        }
    }

    // 5) 顺带看看几个“初始化标志”字节（方法里 cmp byte [rip-X],1）
    out.push_str("\n== init flag bytes ==\n");
    for rva in [0x5649153u64, 0x5649154, 0x5649155, 0x5649156, 0x5649157, 0x5649158, 0x5649159, 0x564915A, 0x5668271, 0x56682CD] {
        let v = rb(hmod.wrapping_add(rva));
        out.push_str(&format!("  rva 0x{:X}: {:?}\n", rva, v));
    }

    out.push_str("\n== A region dump 0x800 bytes from A ==\n");
    // (A 内容开头，了解它是啥)
    out.push_str("");
    let _ = fs::write(dir.join("metause_v18.txt"), &out);
    let _ = writeln!(log, "written metause_v18.txt");
}

fn hex(b: &[u8]) -> String {
    let mut s = String::new();
    for x in b {
        s.push_str(&format!("{:02x}", x));
    }
    s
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