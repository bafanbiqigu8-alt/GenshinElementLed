//! v71：只读采样器 — 每 200ms 读一次 GetLocalAvatarConfigId 的数据源链，记录 [value+0x494] 的变化。
//! 不调用任何游戏代码。输出：tmp\lua_v71.txt（追加写）、lua_v71_done.txt

use std::ffi::c_void;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

type Handle = *mut c_void;
type Bool = i32;

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> Handle;
    fn ReadProcessMemory(process: Handle, base: *const c_void, buf: *mut c_void, size: usize, read: *mut usize) -> Bool;
}

fn rb(addr: u64, len: usize) -> Option<Vec<u8>> {
    if addr < 0x10000 { return None; }
    let mut buf = vec![0u8; len];
    let mut got: usize = 0;
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), addr as *const c_void, buf.as_mut_ptr() as *mut c_void, len, &mut got) } != 0 && got == len;
    if ok { Some(buf) } else { None }
}
fn r8(a: u64) -> Option<u64> { rb(a, 8).map(|b| u64::from_le_bytes(b.try_into().unwrap())) }
fn r4(a: u64) -> Option<u32> { rb(a, 4).map(|b| u32::from_le_bytes(b.try_into().unwrap())) }

struct Chain {
    value: u64,
    klass: u64,
    id: u32,
    key: u32,
    rdi: u64,
}

fn read_chain() -> Option<Chain> {
    let p1 = r8(0x7FF6BA7DD890)?;
    let obj = r8(p1.wrapping_add(0x5ad0))?;
    let key = r4(obj.wrapping_add(0x230))?;
    let r15 = r8(obj.wrapping_add(0x170))?;
    if r15 == 0 { return None; }
    let r14 = r8(r15.wrapping_add(0x18))?;
    let r12 = r8(r15.wrapping_add(0x20))?;
    let rdi = r8(r15.wrapping_add(0x28))?;
    if r14 == 0 || r12 == 0 { return None; }
    let bucket_cnt = r4(r14.wrapping_add(0x18))?;
    let ent_cnt = r4(r12.wrapping_add(0x18))?;
    if bucket_cnt == 0 || ent_cnt == 0 { return None; }
    let edi = key & 0x7fff_ffff;
    let idx = (edi % bucket_cnt) as u64;
    let first = r4(r14.wrapping_add(0x20 + idx * 4))?;
    let mut ebp: i64 = first as i32 as i64 - 1;
    let mut found: i64 = -1;
    let mut guard = 0;
    while ebp >= 0 && (ebp as u64) < ent_cnt as u64 && guard < 64 {
        guard += 1;
        let entry = r12 + 0x20 + (ebp as u64) * 24;
        let h = r4(entry)?;
        if h == edi {
            let k = r4(entry + 8)?;
            if k == key { found = ebp; break; }
        }
        ebp = r4(entry + 4)? as i32 as i64;
    }
    if found < 0 { return None; }
    let entry = r12 + 0x20 + (found as u64) * 24;
    let value = r8(entry + 0x10)?;
    if value == 0 { return None; }
    let klass = r8(value)?;
    let id = r4(value.wrapping_add(0x494))?;
    Some(Chain { value, klass, id, key, rdi })
}

fn log(f: &mut fs::File, s: &str) {
    let _ = writeln!(f, "{}", s);
    let _ = f.flush();
}

fn main() {
    let dir = PathBuf::from(r"D:\GenshinElementLed\tmp");
    let path = dir.join("lua_v71.txt");
    let mut f = OpenOptions::new().create(true).write(true).truncate(true).open(&path).unwrap();

    let expected_klass = r8(0x7FF6BA805090).unwrap_or(0);
    log(&mut f, &format!("# v71 sampler  expected_klass[0x7FF6BA805090]=0x{:X}", expected_klass));
    log(&mut f, &format!("t0 = {:?}", std::time::SystemTime::now()));

    let start = Instant::now();
    let dur = Duration::from_secs(240);
    let mut last_id: Option<u32> = None;
    let mut last_log = Instant::now() - Duration::from_secs(10);
    let mut samples = 0u32;
    let mut fails = 0u32;

    while start.elapsed() < dur {
        match read_chain() {
            Some(c) => {
                samples += 1;
                let changed = last_id != Some(c.id);
                if changed || last_log.elapsed() > Duration::from_secs(5) {
                    log(&mut f, &format!("t={:>6}ms id={} (0x{:X}) klass=0x{:X} value=0x{:X} key=0x{:X} rdi=0x{:X} samples={} fails={}{}",
                        start.elapsed().as_millis(), c.id, c.id, c.klass, c.value, c.key, c.rdi, samples, fails,
                        if changed { "  <<< CHANGED" } else { "" }));
                    last_log = Instant::now();
                }
                last_id = Some(c.id);
            }
            None => { fails += 1; }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    log(&mut f, &format!("END samples={} fails={} last_id={:?}", samples, fails, last_id));
    let _ = fs::write(dir.join("lua_v71_done.txt"), "done\n");
}

#[no_mangle]
pub extern "system" fn DllMain(_module: *mut c_void, reason: u32, _reserved: *mut c_void) -> i32 {
    if reason == 1 { std::thread::spawn(|| { main(); }); }
    1
}