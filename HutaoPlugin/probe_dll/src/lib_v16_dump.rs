//! v16：IL2CPP 元数据区定位与整区转储。
//! 目标：把 7.3 运行时解密后的元数据（0x50000000000 一带）整块 dump 到磁盘，供离线解析
//!   （查找 Il2CppGlobalMetadataHeader / sanity 0xFAB11BAF / 类型定义 / 方法表等）。
//! 步骤：
//!  1) 记录主模块基址 GetModuleHandleW(null)
//!  2) VirtualQuery 遍历 0x4_0000_0000_0 ~ 0x6_0000_0000_0，记录所有已提交区域 (base/size/protect/type)
//!  3) 对大小 >= 1MB 的区域整块转储为 tmp\meta_<BASE>.bin（4MB 缓冲，失败退化为 4KB 补零）
//!  4) 把首个大区域头部 0x200 字节写到日志（看 magic / 版本号）
//! 输出：tmp\meta_dump.log、tmp\meta_dump_done.txt、tmp\meta_<BASE>.bin

use std::ffi::c_void;
use std::fs::{self, File, OpenOptions};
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
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn VirtualQuery(addr: *const c_void, mbi: *mut MemoryBasicInformation64, len: usize) -> usize;
    fn ReadProcessMemory(process: Handle, base: *const c_void, buf: *mut c_void, size: usize, read: *mut usize) -> Bool;
}

unsafe fn read_at(addr: u64, out: *mut u8, len: usize) -> bool {
    let mut got: usize = 0;
    ReadProcessMemory(GetCurrentProcess(), addr as *const c_void, out as *mut c_void, len, &mut got) != 0 && got == len
}

fn hex_head(buf: &[u8], n: usize) -> String {
    let mut s = String::new();
    let m = buf.len().min(n);
    let mut o = 0usize;
    while o < m {
        let e = (o + 16).min(m);
        for b in &buf[o..e] {
            s.push_str(&format!("{:02X} ", b));
        }
        s.push('\n');
        o = e;
    }
    s
}

fn main() {
    let dir = PathBuf::from(r"D:\GenshinElementLed\tmp");
    let _ = fs::create_dir_all(&dir);
    let mut log = match OpenOptions::new().create(true).write(true).truncate(true).open(dir.join("meta_dump.log")) {
        Ok(f) => f,
        Err(_) => return,
    };
    let _ = writeln!(log, "meta dump v16 started");
    let _ = log.flush();

    // 1) 主模块基址
    let hmod = unsafe { GetModuleHandleW(std::ptr::null()) };
    let _ = writeln!(log, "main module base = 0x{:X}", hmod as u64);
    let _ = log.flush();

    // 2) 遍历高地址区
    let mut regions: Vec<(u64, u64, u32, u32, u64)> = Vec::new(); // base, size, protect, typ, alloc_base
    let lo: u64 = 0x4_0000_0000_0;
    let hi: u64 = 0x6_0000_0000_0;
    let mut addr = lo;
    let mut mbi: MemoryBasicInformation64 = unsafe { std::mem::zeroed() };
    unsafe {
        while addr < hi {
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
            let next = base.saturating_add(size).max(addr + 0x1000);
            if mbi.state == MEM_COMMIT && (mbi.protect & (PAGE_NOACCESS | PAGE_GUARD)) == 0 {
                regions.push((base, size, mbi.protect, mbi.typ, mbi.allocation_base));
            }
            addr = next;
        }
    }
    let _ = writeln!(log, "regions in high range: {}", regions.len());
    for (base, size, prot, typ, abase) in regions.iter().take(400) {
        let _ = writeln!(log, "  region base=0x{:X} size=0x{:X} ({:.1}MB) prot=0x{:X} type=0x{:X} alloc_base=0x{:X}", base, size, *size as f64 / 1048576.0, prot, typ, abase);
    }
    let _ = log.flush();

    // 3) 转储 >= 1MB 的区域
    let mut done: Vec<(u64, u64, u64, u64)> = Vec::new(); // base, size, written, fail
    let mut buf = vec![0u8; 4 * 1024 * 1024];
    let mut page = vec![0u8; 4096];
    let mut total_written = 0u64;
    for (base, size, _prot, _typ, _abase) in regions.iter() {
        if *size < 0x100000 || *size > 0x6000_0000 {
            // > 1.5GB 的区域不转储，只记录
            if *size > 0x6000_0000 {
                let _ = writeln!(log, "  SKIP big region 0x{:X} size={:.1}MB", base, *size as f64 / 1048576.0);
            }
            continue;
        }
        let path = dir.join(format!("meta_{:X}.bin", base));
        let mut f = match File::create(&path) {
            Ok(f) => f,
            Err(e) => {
                let _ = writeln!(log, "  create {} failed: {}", path.display(), e);
                continue;
            }
        };
        let mut off: u64 = 0;
        let mut fails = 0u64;
        let mut wrote = 0u64;
        while off < *size {
            let want = ((*size - off) as usize).min(buf.len());
            let mut ok = false;
            unsafe {
                let mut got: usize = 0;
                if ReadProcessMemory(GetCurrentProcess(), (*base + off) as *const c_void, buf.as_mut_ptr() as *mut c_void, want, &mut got) != 0 && got == want {
                    ok = true;
                }
            }
            if ok {
                let _ = f.write_all(&buf[..want]);
                wrote += want as u64;
            } else {
                // 逐页退化
                let mut po: usize = 0;
                while po < want {
                    let plen = (want - po).min(4096);
                    let mut pok = false;
                    unsafe {
                        let mut got: usize = 0;
                        if ReadProcessMemory(GetCurrentProcess(), (*base + off + po as u64) as *const c_void, page.as_mut_ptr() as *mut c_void, plen, &mut got) != 0 && got == plen {
                            pok = true;
                        }
                    }
                    if pok {
                        let _ = f.write_all(&page[..plen]);
                    } else {
                        fails += plen as u64;
                        let _ = f.write_all(&vec![0u8; plen]);
                    }
                    po += plen;
                    wrote += plen as u64;
                }
            }
            off += want as u64;
        }
        let _ = f.flush();
        total_written += wrote;
        let _ = writeln!(log, "  dumped 0x{:X} size={:.1}MB -> {} fails={}", base, *size as f64 / 1048576.0, path.display(), fails);
        let _ = log.flush();
        done.push((*base, *size, wrote, fails));
        // 首区域头部
        if done.len() == 1 {
            let mut hb = [0u8; 0x200];
            unsafe {
                read_at(*base, hb.as_mut_ptr(), 0x200);
            }
            let _ = writeln!(log, "first region head 0x{:X}:\n{}", base, hex_head(&hb, 0x200));
            let _ = log.flush();
        }
    }
    let _ = writeln!(log, "dumps done: {} regions total {:.1}MB", done.len(), total_written as f64 / 1048576.0);
    let _ = log.flush();

    let mut summary = String::new();
    for (base, size, wrote, fails) in done.iter() {
        summary.push_str(&format!("0x{:X} size=0x{:X} wrote={} fails={}\n", base, size, wrote, fails));
    }
    let _ = fs::write(dir.join("meta_dump_done.txt"), summary);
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