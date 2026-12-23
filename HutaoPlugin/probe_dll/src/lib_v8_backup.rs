//! 进程内监视 DLL v8：轮询 0x3B6A3878 这个指针槽，若指向变化或指向内容变化则记录
//! 目标指针疑似指向当前在场角色的 modifier/asset 数组（元素 stride 0x218，avatarId 在 +8）。

use std::ffi::c_void;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

type Handle = *mut c_void;
type Bool = i32;

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> Handle;
    fn ReadProcessMemory(process: Handle, base: *const c_void, buf: *mut c_void, size: usize, read: *mut usize) -> Bool;
}

unsafe fn rpm<T: Copy>(addr: u64, out: &mut T) -> bool {
    let mut got: usize = 0;
    let ok = ReadProcessMemory(GetCurrentProcess(), addr as *const c_void, out as *mut T as *mut c_void, std::mem::size_of::<T>(), &mut got);
    ok != 0 && got == std::mem::size_of::<T>()
}

fn slot_from_file(dir: &PathBuf) -> u64 {
    if let Ok(text) = fs::read_to_string(dir.join("watch_ptr.txt")) {
        for tok in text.split_whitespace() {
            let t = tok.trim_start_matches("0x").trim_start_matches("0X");
            if let Ok(v) = u64::from_str_radix(t, 16) {
                if v > 0x10000 {
                    return v;
                }
            }
        }
    }
    0x3B6A3878
}

fn watch_main() {
    let dir = PathBuf::from(r"D:\GenshinElementLed\tmp");
    let slot = slot_from_file(&dir);
    let log_path = dir.join("watch_ptr.log");
    let mut logf = match OpenOptions::new().create(true).write(true).truncate(true).open(&log_path) {
        Ok(f) => f,
        Err(_) => return,
    };
    let _ = writeln!(logf, "watch slot=0x{:X}", slot);
    let mut last_ptr: u64 = 0;
    let mut last_sig: String = String::new();
    loop {
        let mut p: u64 = 0;
        let ok = unsafe { rpm(slot, &mut p) };
        if ok && p >= 0x10000 && p < 0x7FFF_FFFF_FFFF {
            let mut found: Vec<String> = Vec::new();
            for k in 0..64u64 {
                let mut id: u32 = 0;
                if unsafe { rpm(p + k * 0x218 + 8, &mut id) } {
                    if id >= 10_000_000 && id < 10_100_000 {
                        found.push(format!("{}:{}", k, id));
                    }
                }
            }
            let sig = found.join(",");
            if p != last_ptr || sig != last_sig {
                let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
                let _ = writeln!(logf, "ts={} ptr=0x{:X} entries=[{}]", ts, p, sig);
                let _ = logf.flush();
                last_ptr = p;
                last_sig = sig;
            }
        } else if !ok && last_ptr != 0 {
            let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
            let _ = writeln!(logf, "ts={} slot unreadable", ts);
            let _ = logf.flush();
            last_ptr = 0;
            last_sig.clear();
        }
        std::thread::sleep(Duration::from_millis(400));
    }
}

#[no_mangle]
pub extern "system" fn DllMain(_module: *mut c_void, reason: u32, _reserved: *mut c_void) -> i32 {
    if reason == 1 {
        std::thread::spawn(|| {
            watch_main();
        });
    }
    1
}