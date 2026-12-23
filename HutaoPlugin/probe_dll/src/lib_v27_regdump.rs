//! v27：dump 几个含 avatarId 值的堆区域，离线看结构。
//! 输出：tmp\reg_v27_*.bin / reg_v27.log / _done.txt

use std::ffi::c_void;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

type Handle = *mut c_void;
type Bool = i32;

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> Handle;
    fn ReadProcessMemory(process: Handle, base: *const c_void, buf: *mut c_void, size: usize, read: *mut usize) -> Bool;
}

unsafe fn rd(addr: u64, buf: &mut [u8]) -> bool {
    let mut got: usize = 0;
    ReadProcessMemory(GetCurrentProcess(), addr as *const c_void, buf.as_mut_ptr() as *mut c_void, buf.len(), &mut got) != 0 && got == buf.len()
}

const REGS: &[(u64, usize)] = &[
    (0x70000A20000, 0x8000),
    (0x7001F000000, 0x10000),
    (0x7000625A000, 0x2000),
    (0x70006500000, 0x2000),
    (0x70006D24000, 0x2000),
];

fn main() {
    let dir = PathBuf::from(r"D:\GenshinElementLed\tmp");
    let _ = fs::create_dir_all(&dir);
    let mut log = match OpenOptions::new().create(true).write(true).truncate(true).open(dir.join("reg_v27.log")) {
        Ok(f) => f, Err(_) => return,
    };
    for (i, &(a, l)) in REGS.iter().enumerate() {
        let mut buf = vec![0u8; l];
        let ok = unsafe { rd(a, &mut buf) };
        let _ = writeln!(log, "reg {} 0x{:X} len 0x{:X} ok={}", i, a, l, ok);
        if ok {
            let _ = fs::write(dir.join(format!("reg_v27_{}.bin", i)), &buf);
        }
    }
    let _ = fs::write(dir.join("reg_v27_done.txt"), "ok\n");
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