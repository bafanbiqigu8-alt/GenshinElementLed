//! v24：dump 13 个 klass 的 0x800 字节，并跟随其中每个 qword 指针打印目标前 0x40 字节摘要。
//! 目的：找 Il2CppClass.fields 指针（指向 FieldInfo* 数组，数组元素再指向 FieldInfo 名字）。
//! 输出：tmp\klass_v24.txt / .log / _done.txt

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

const KL: &[(&str, u64)] = &[
    ("EntityActor", 0x50001768A48),
    ("BaseActor", 0x50001768F30),
    ("Player", 0x50001A49730),
    ("Entity", 0x5000405B1C8),
    ("ActorManagerData", 0x50005013220),
    ("ActorManager", 0x50005D6B7F0),
    ("AvatarInfo", 0x500068B6030),
    ("Avatar", 0x50006A26EF8),
    ("AvatarState", 0x50006B16570),
    ("AvatarStateData", 0x50006B16F90),
    ("Team", 0x500072832D8),
    ("SelfTeam", 0x50007283500),
    ("AvatarActor", 0x50007EF1670),
];

const Klen: usize = 0x800;

fn main() {
    let dir = PathBuf::from(r"D:\GenshinElementLed\tmp");
    let _ = fs::create_dir_all(&dir);
    let mut log = match OpenOptions::new().create(true).write(true).truncate(true).open(dir.join("klass_v24.log")) {
        Ok(f) => f, Err(_) => return,
    };
    let _ = writeln!(log, "v24 klass dump start");
    let _ = log.flush();
    let mut out = String::new();
    out.push_str("# v24 klass 0x800 + 指针目标摘要\n");
    for (nm, ka) in KL {
        let mut buf = vec![0u8; Klen];
        if unsafe { !rd(*ka, &mut buf) } {
            out.push_str(&format!("\n==== {} 0x{:X} <read failed>\n", nm, ka));
            continue;
        }
        out.push_str(&format!("\n==== {} klass=0x{:X}\n", nm, ka));
        for k in 0..(Klen / 16) {
            let o = k * 16;
            let a = u64::from_le_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3], buf[o + 4], buf[o + 5], buf[o + 6], buf[o + 7]]);
            let b = u64::from_le_bytes([buf[o + 8], buf[o + 9], buf[o + 10], buf[o + 11], buf[o + 12], buf[o + 13], buf[o + 14], buf[o + 15]]);
            out.push_str(&format!("   +{:03X}: {:016X} {:016X}\n", o, a, b));
        }
        // 跟随指针
        for k in 0..(Klen / 8) {
            let o = k * 8;
            let v = u64::from_le_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3], buf[o + 4], buf[o + 5], buf[o + 6], buf[o + 7]]);
            let ok = v >= 0x10000 && v < 0x7FF000000000 && !(0x7FF600000000..0x7FF700000000).contains(&v);
            if !ok { continue; }
            let mut d = [0u8; 0x40];
            if unsafe { rd(v, &mut d) } {
                let q: Vec<u64> = (0..8).map(|i| u64::from_le_bytes([d[i * 8], d[i * 8 + 1], d[i * 8 + 2], d[i * 8 + 3], d[i * 8 + 4], d[i * 8 + 5], d[i * 8 + 6], d[i * 8 + 7]])).collect();
                out.push_str(&format!("   [klass+{:03X}] -> 0x{:X}: {:016X} {:016X} {:016X} {:016X} | {:016X} {:016X} {:016X} {:016X}\n",
                    o, v, q[0], q[1], q[2], q[3], q[4], q[5], q[6], q[7]));
            }
        }
    }
    let _ = fs::write(dir.join("klass_v24.txt"), out);
    let _ = fs::write(dir.join("klass_v24_done.txt"), "ok\n");
    let _ = writeln!(log, "written klass_v24.txt");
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