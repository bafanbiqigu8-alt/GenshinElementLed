//! GenshinElementLedHook.dll
//!
//! 由胡桃工具箱插件（inject\GenshinElementLedHook.dll）或插件监督线程注入到原神进程。
//! 作用：
//!   1) 在进程内周期性 BitBlt 抓取游戏窗口右侧队伍栏窄条（BGRA），写入命名共享内存
//!      `Local\GenshinElementLed_Frame`（供调试/兼容旧版 Python 读取）；
//!   2) 直接在 DLL 内完成「识别当前在场角色 → 元素颜色 → 写 DualSense 灯条（渐变/保持/熄灯）」，
//!      不再需要独立 Python 灯控程序。配置见 `%LOCALAPPDATA%\SnapHutaoRemastered\GenshinElementLed.ini`。
//!
//! 共享内存布局（全部小端）：
//!   0x00 u32 magic       = 0x31454C47 ("GLE1")
//!   0x04 u32 version     = 1
//!   0x08 u32 seq         每写完一帧 +1（Release 语义；seqlock）
//!   0x0C u32 status      0=初始化 1=正常 2=未找到窗口 3=抓取失败
//!   0x10 i32 full_w      游戏客户区宽（像素）
//!   0x14 i32 full_h      游戏客户区高
//!   0x18 i32 x0          窄条左边界在客户区内的 x
//!   0x1C i32 strip_w     窄条宽
//!   0x20 i32 strip_h     窄条高
//!   0x24 i32 format      1 = BGRA 32bpp 顶-down（DIB 原生字节序）
//!   0x28 u64 timestamp   抓取完成时的 GetTickCount64()
//!   0x30 i32 target_pid  被注入进程 PID
//!   0x34 i32 writer_pid  写端 PID（同 target_pid）
//!   0x38 u32 flags       bit0=1 表示 DLL 自己控灯（Python 灯控程序读到后不再写 HID）
//!   0x3C u32 reserved
//!   0x40 u8  pixels[strip_w * strip_h * 4]
//!
//! 构建：cargo build --release（见 build.ps1）

#![allow(non_snake_case)]
#![allow(dead_code)]

pub mod avatar_mem;
pub mod avatar_table;
pub mod detector;
pub mod hid;
pub mod led;
pub mod settings;
pub mod templates;

use std::ffi::c_void;
use std::fs::OpenOptions;
use std::io::Write;
use std::ptr;
use std::sync::atomic::{fence, AtomicU32, AtomicU64, Ordering};

type HWND = isize;
type HDC = isize;
type HANDLE = isize;
type BOOL = i32;

const SHM_NAME: &str = "Local\\GenshinElementLed_Frame";
const SHM_CAPACITY: usize = 8 * 1024 * 1024; // 8 MiB（2160p 窄条约 5.7 MiB）
const HEADER_SIZE: usize = 64;
const MAGIC: u32 = 0x3145_4C47; // "GLE1"
const VERSION: u32 = 1;
const STATUS_INIT: u32 = 0;
const STATUS_OK: u32 = 1;
const STATUS_NO_WINDOW: u32 = 2;
const STATUS_CAPTURE_FAIL: u32 = 3;
const TARGET_FRAME_MS: u64 = 8; // ~125 Hz 上限
const WINDOW_SCAN_MS: u64 = 200;

const OFF_MAGIC: usize = 0x00;
const OFF_VERSION: usize = 0x04;
const OFF_SEQ: usize = 0x08;
const OFF_STATUS: usize = 0x0C;
const OFF_FULL_W: usize = 0x10;
const OFF_FULL_H: usize = 0x14;
const OFF_X0: usize = 0x18;
const OFF_STRIP_W: usize = 0x1C;
const OFF_STRIP_H: usize = 0x20;
const OFF_FORMAT: usize = 0x24;
const OFF_TIMESTAMP: usize = 0x28;
const OFF_TARGET_PID: usize = 0x30;
const OFF_WRITER_PID: usize = 0x34;
const OFF_FLAGS: usize = 0x38;
const OFF_RESERVED: usize = 0x3C;

const SRCCOPY: u32 = 0x00CC_0020;
const DIB_RGB_COLORS: u32 = 0;

#[repr(C)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
struct BITMAPINFOHEADER {
    biSize: u32,
    biWidth: i32,
    biHeight: i32,
    biPlanes: u16,
    biBitCount: u16,
    biCompression: u32,
    biSizeImage: u32,
    biXPelsPerMeter: i32,
    biYPelsPerMeter: i32,
    biClrUsed: u32,
    biClrImportant: u32,
}

#[repr(C)]
struct BITMAPINFO {
    bmiHeader: BITMAPINFOHEADER,
    bmiColors: [u32; 1],
}

#[link(name = "user32")]
extern "system" {
    fn EnumWindows(cb: extern "system" fn(HWND, isize) -> BOOL, lparam: isize) -> BOOL;
    fn GetWindowThreadProcessId(hwnd: HWND, pid: *mut u32) -> u32;
    fn IsWindowVisible(hwnd: HWND) -> BOOL;
    fn IsIconic(hwnd: HWND) -> BOOL;
    fn GetClientRect(hwnd: HWND, rect: *mut RECT) -> BOOL;
    fn ClientToScreen(hwnd: HWND, pt: *mut POINT) -> BOOL;
    fn GetClassNameW(hwnd: HWND, buf: *mut u16, max_count: i32) -> i32;
    fn GetWindowTextW(hwnd: HWND, buf: *mut u16, max_count: i32) -> i32;
    fn GetDC(hwnd: HWND) -> HDC;
    fn ReleaseDC(hwnd: HWND, hdc: HDC) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(hdc: HDC) -> HDC;
    fn CreateDIBSection(
        hdc: HDC,
        bmi: *const BITMAPINFO,
        usage: u32,
        bits: *mut *mut c_void,
        section: HANDLE,
        offset: u32,
    ) -> isize;
    fn SelectObject(hdc: HDC, obj: isize) -> isize;
    fn DeleteObject(obj: isize) -> BOOL;
    fn DeleteDC(hdc: HDC) -> BOOL;
    fn BitBlt(
        dst: HDC,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        src: HDC,
        sx: i32,
        sy: i32,
        rop: u32,
    ) -> BOOL;
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateFileMappingW(
        hfile: HANDLE,
        attrs: *mut c_void,
        protect: u32,
        max_hi: u32,
        max_lo: u32,
        name: *const u16,
    ) -> HANDLE;
    fn MapViewOfFile(
        mapping: HANDLE,
        access: u32,
        off_hi: u32,
        off_lo: u32,
        bytes: usize,
    ) -> *mut c_void;
    fn UnmapViewOfFile(addr: *const c_void) -> BOOL;
    fn CloseHandle(h: HANDLE) -> BOOL;
    fn CreateThread(
        attrs: *mut c_void,
        stack: usize,
        start: extern "system" fn(*mut c_void) -> u32,
        param: *mut c_void,
        flags: u32,
        tid: *mut u32,
    ) -> HANDLE;
    fn GetCurrentProcessId() -> u32;
    fn Sleep(ms: u32);
    fn GetTickCount64() -> u64;
}

#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(period: u32) -> u32;
}

// ---------------------------------------------------------------------------
// 日志
// ---------------------------------------------------------------------------
pub(crate) fn log_line(msg: &str) {
    let base = match std::env::var("LOCALAPPDATA") {
        Ok(v) => v,
        Err(_) => return,
    };
    let dir = format!("{}\\SnapHutaoRemastered", base);
    let _ = std::fs::create_dir_all(&dir);
    let path = format!("{}\\GenshinElementLed.native.log", dir);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let now = unsafe { GetTickCount64() };
        let _ = writeln!(
            f,
            "[tick {}ms] [pid {}] {}",
            now,
            unsafe { GetCurrentProcessId() },
            msg
        );
    }
}

// ---------------------------------------------------------------------------
// 共享内存
// ---------------------------------------------------------------------------
struct Shm {
    mapping: HANDLE,
    ptr: *mut u8,
}

unsafe impl Send for Shm {}

impl Shm {
    fn create(name: &str) -> Option<Shm> {
        let mut wide: Vec<u16> = name.encode_utf16().collect();
        wide.push(0);
        // PAGE_READWRITE = 0x04, INVALID_HANDLE_VALUE = -1
        let mapping = unsafe {
            CreateFileMappingW(
                -1isize,
                ptr::null_mut(),
                0x04,
                0,
                SHM_CAPACITY as u32,
                wide.as_ptr(),
            )
        };
        if mapping == 0 || mapping == -1isize {
            return None;
        }
        let view = unsafe { MapViewOfFile(mapping, 0x0002 | 0x0004, 0, 0, SHM_CAPACITY) };
        if view.is_null() {
            unsafe {
                CloseHandle(mapping);
            }
            return None;
        }
        Some(Shm {
            mapping,
            ptr: view as *mut u8,
        })
    }

    #[inline]
    fn write_u32(&self, off: usize, v: u32) {
        unsafe { ptr::write_volatile(self.ptr.add(off) as *mut u32, v) }
    }

    #[inline]
    fn write_i32(&self, off: usize, v: i32) {
        unsafe { ptr::write_volatile(self.ptr.add(off) as *mut i32, v) }
    }

    #[inline]
    fn write_u64(&self, off: usize, v: u64) {
        unsafe { ptr::write_volatile(self.ptr.add(off) as *mut u64, v) }
    }

    #[inline]
    fn bump_seq(&self) {
        unsafe {
            let a = AtomicU32::from_ptr(self.ptr.add(OFF_SEQ) as *mut u32);
            fence(Ordering::Release);
            let seq = a.load(Ordering::Relaxed);
            a.store(seq.wrapping_add(1), Ordering::Release);
        }
    }
}

impl Drop for Shm {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(self.ptr as *const c_void);
            CloseHandle(self.mapping);
        }
    }
}

// ---------------------------------------------------------------------------
// 窗口查找
// ---------------------------------------------------------------------------
#[derive(Clone, Copy)]
struct Geo {
    hwnd: HWND,
    screen_x: i32,
    screen_y: i32,
    client_w: i32,
    client_h: i32,
    own: bool,
    is_unity: bool,
    is_game_title: bool,
}

struct FindCtx {
    my_pid: u32,
    best: Option<Geo>,
}

fn classify(class: &str, title: &str) -> (bool, bool) {
    let is_unity = class.eq_ignore_ascii_case("UnityWndClass");
    let t = title.to_lowercase();
    let is_title = title.contains("原神") || t.contains("genshin") || title.contains("GenshinImpact");
    (is_unity, is_title)
}

fn score(g: &Geo) -> i64 {
    let area = (g.client_w as i64) * (g.client_h as i64);
    let mut s = area;
    if g.own {
        s += 1_000_000_000_000; // 自己的窗口优先
    } else if g.is_unity {
        s += 500_000_000_000;
    } else if g.is_game_title {
        s += 100_000_000_000;
    }
    s
}

extern "system" fn enum_cb(hwnd: HWND, lparam: isize) -> BOOL {
    unsafe {
        let ctx = &mut *(lparam as *mut FindCtx);
        if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
            return 1;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let mut cls_buf = [0u16; 128];
        let n = GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32).max(0) as usize;
        let class = String::from_utf16_lossy(&cls_buf[..n.min(cls_buf.len())]);
        let mut title_buf = [0u16; 256];
        let tn = GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32).max(0) as usize;
        let title = String::from_utf16_lossy(&title_buf[..tn.min(title_buf.len())]);
        let (is_unity, is_title) = classify(&class, &title);

        let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if GetClientRect(hwnd, &mut rc) == 0 {
            return 1;
        }
        let cw = rc.right - rc.left;
        let ch = rc.bottom - rc.top;
        if cw < 320 || ch < 180 {
            return 1;
        }
        let own = pid == ctx.my_pid;
        // 只接受本进程的窗口，或「UnityWndClass 且标题含原神」的窗口。
        // 不能只凭标题匹配别的进程：曾把标题里带“原神”的豆包聊天窗口当成游戏窗口去抓。
        if !own && !(is_unity && is_title) {
            return 1;
        }
        let mut pt = POINT { x: 0, y: 0 };
        ClientToScreen(hwnd, &mut pt);
        let g = Geo {
            hwnd,
            screen_x: pt.x,
            screen_y: pt.y,
            client_w: cw,
            client_h: ch,
            own,
            is_unity,
            is_game_title: is_title,
        };
        let better = match &ctx.best {
            None => true,
            Some(b) => score(&g) > score(b),
        };
        if better {
            ctx.best = Some(g);
        }
        1
    }
}

fn find_window(my_pid: u32) -> Option<Geo> {
    let mut ctx = FindCtx { my_pid, best: None };
    unsafe {
        EnumWindows(enum_cb, &mut ctx as *mut FindCtx as isize);
    }
    ctx.best
}

// ---------------------------------------------------------------------------
// 抓取线程
// ---------------------------------------------------------------------------
struct Dib {
    dc: HDC,
    bmp: isize,
    old: isize,
    bits: *mut u8,
    w: i32,
    h: i32,
}

impl Dib {
    fn new(screen_dc: HDC, w: i32, h: i32) -> Option<Dib> {
        unsafe {
            let dc = CreateCompatibleDC(screen_dc);
            if dc == 0 {
                return None;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: 0, // BI_RGB
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [0],
            };
            let mut bits: *mut c_void = ptr::null_mut();
            let bmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, 0, 0);
            if bmp == 0 || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bmp);
            Some(Dib {
                dc,
                bmp,
                old,
                bits: bits as *mut u8,
                w,
                h,
            })
        }
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

fn worker_main() {
    unsafe {
        timeBeginPeriod(1);
    }
    let pid = unsafe { GetCurrentProcessId() };
    log_line("hook loaded: worker started");

    let settings = settings::load();
    let mut detector = detector::Detector::new(settings.min_score);
    let mut detector_warm = false;
    let mut led_ctrl = if settings.enabled {
        Some(led::LedController::new(settings.clone()))
    } else {
        None
    };
    log_line(&format!(
        "config: {} (enabled={}, fade_ms={}, min_score={}, brightness={}, trigger_effect={}, trigger_strength={}%)",
        settings.path.display(),
        settings.enabled,
        settings.fade_ms,
        settings.min_score,
        settings.brightness,
        settings.trigger_effect,
        settings.trigger_strength
    ));

    let shm = match Shm::create(SHM_NAME) {
        Some(s) => s,
        None => {
            log_line("CreateFileMapping/MapViewOfFile failed; worker exit");
            return;
        }
    };
    shm.write_u32(OFF_MAGIC, MAGIC);
    shm.write_u32(OFF_VERSION, VERSION);
    shm.write_u32(OFF_SEQ, 0);
    shm.write_u32(OFF_STATUS, STATUS_INIT);
    // bit0 = 1：DLL 自己控灯，Python 灯控程序读到后不再写 HID（避免双写冲突）
    shm.write_u32(OFF_FLAGS, if settings.enabled { 1 } else { 0 });
    shm.write_u32(OFF_RESERVED, 0);
    shm.write_i32(OFF_WRITER_PID, pid as i32);
    shm.write_i32(OFF_TARGET_PID, pid as i32);
    log_line("shared memory created: Local\\GenshinElementLed_Frame (8 MiB)");

    let screen_dc = unsafe { GetDC(0) };
    if screen_dc == 0 {
        log_line("GetDC(NULL) failed; worker exit");
        return;
    }

    let mut dib: Option<Dib> = None;
    let mut last_geo: Option<Geo> = None;
    let mut last_scan = 0u64;
    let mut last_log_window: isize = 0;
    let mut logged_capture_ok = false;
    let mut logged_mem_ok = false;
    let mut fail_count: u32 = 0;
    let mut last_detect_at: u64 = 0;

    loop {
        let now = unsafe { GetTickCount64() };
        if last_geo.is_none() || now.wrapping_sub(last_scan) >= WINDOW_SCAN_MS {
            last_scan = now;
            let geo = find_window(pid);
            match geo {
                Some(g) => {
                    if g.hwnd != last_log_window {
                        last_log_window = g.hwnd;
                        log_line(&format!(
                            "target window hwnd=0x{:X} own={} unity={} title={} client={}x{} at ({},{})",
                            g.hwnd, g.own, g.is_unity, g.is_game_title, g.client_w, g.client_h, g.screen_x, g.screen_y
                        ));
                    }
                }
                None => {
                    if last_log_window != 0 {
                        last_log_window = 0;
                        log_line("target window lost");
                    }
                }
            }
            last_geo = geo;
        }

        let geo = match last_geo {
            Some(g) => g,
            None => {
                shm.write_u32(OFF_STATUS, STATUS_NO_WINDOW);
                if let Some(led) = led_ctrl.as_mut() {
                    led.update(unsafe { GetTickCount64() }, None, false);
                }
                unsafe { Sleep(50) };
                continue;
            }
        };

        // 首次拿到窗口尺寸后预建 6 个尺寸的模板库（约 0.5~0.8 秒，只做一次）
        if !detector_warm {
            detector_warm = true;
            let t0 = unsafe { GetTickCount64() };
            detector.warmup(geo.client_h);
            log_line(&format!(
                "detector warmup done in {}ms (H={}, templates={})",
                unsafe { GetTickCount64() }.wrapping_sub(t0),
                geo.client_h,
                templates::templates().chars.len()
            ));
        }

        // 窄条：右侧 0.30H + 8px 余量（覆盖队伍栏名字/编号牌/横幅/头像）
        let full_h = geo.client_h;
        let full_w = geo.client_w;
        let mut strip_w = (((full_h as f64) * 0.30).ceil() as i32) + 8;
        if strip_w > full_w {
            strip_w = full_w;
        }
        let strip_h = full_h;
        let max_pixels = ((SHM_CAPACITY - HEADER_SIZE) / 4) as i32;
        if strip_w * strip_h > max_pixels {
            strip_w = (max_pixels / strip_h).max(1);
        }
        let x0 = full_w - strip_w;

        let need_new = match &dib {
            Some(d) => d.w != strip_w || d.h != strip_h,
            None => true,
        };
        if need_new {
            dib = Dib::new(screen_dc, strip_w, strip_h);
            if dib.is_none() {
                shm.write_u32(OFF_STATUS, STATUS_CAPTURE_FAIL);
                unsafe { Sleep(50) };
                continue;
            }
        }
        let d = dib.as_ref().unwrap();

        let ok = unsafe {
            BitBlt(
                d.dc,
                0,
                0,
                strip_w,
                strip_h,
                screen_dc,
                geo.screen_x + x0,
                geo.screen_y,
                SRCCOPY,
            )
        };
        if ok == 0 {
            fail_count = fail_count.wrapping_add(1);
            shm.write_u32(OFF_STATUS, STATUS_CAPTURE_FAIL);
            if let Some(led) = led_ctrl.as_mut() {
                led.update(unsafe { GetTickCount64() }, None, false);
            }
            if fail_count <= 3 || fail_count % 500 == 0 {
                log_line(&format!("BitBlt failed (count {})", fail_count));
            }
            unsafe { Sleep(16) };
            continue;
        }

        // 写像素 + 头，最后 seq+1 发布
        let pixels = (strip_w as usize) * (strip_h as usize) * 4;
        unsafe {
            ptr::copy_nonoverlapping(d.bits, shm.ptr.add(HEADER_SIZE), pixels);
        }
        shm.write_i32(OFF_FULL_W, full_w);
        shm.write_i32(OFF_FULL_H, full_h);
        shm.write_i32(OFF_X0, x0);
        shm.write_i32(OFF_STRIP_W, strip_w);
        shm.write_i32(OFF_STRIP_H, strip_h);
        shm.write_i32(OFF_FORMAT, 1);
        shm.write_u64(OFF_TIMESTAMP, unsafe { GetTickCount64() });
        shm.write_u32(OFF_STATUS, STATUS_OK);
        shm.bump_seq();

        if !logged_capture_ok {
            logged_capture_ok = true;
            log_line(&format!(
                "first frame captured: strip {}x{} at x0={} full={}x{}",
                strip_w, strip_h, x0, full_w, full_h
            ));
        }

        // ---- 进程内识别 + 直接控灯（不再依赖 Python 灯控程序） ----
        let t_now = unsafe { GetTickCount64() };
        if t_now.wrapping_sub(last_detect_at) >= settings.detect_interval_ms {
            last_detect_at = t_now;

            // 混合方案：优先内存直读 avatarId（快、准）；读不到 → 回退 HUD 图像识别。
            let mem_det = if settings.mem_read {
                avatar_mem::current_detection()
            } else {
                None
            };
            let det = match mem_det {
                Some(d) => {
                    if !logged_mem_ok {
                        logged_mem_ok = true;
                        log_line("内存直读 avatarId 生效（内存快速路径）");
                    }
                    d
                }
                None => {
                    let frame = detector::Frame {
                        w: full_w,
                        h: full_h,
                        x0,
                        sw: strip_w,
                        sh: strip_h,
                        bgra: unsafe { std::slice::from_raw_parts(d.bits, pixels) },
                    };
                    detector.detect(&frame)
                }
            };
            let t_done = unsafe { GetTickCount64() };
            if let Some(led) = led_ctrl.as_mut() {
                led.update(t_done, Some(&det), true);
            }
        }

        // 帧率控制：目标 8ms 一帧
        let elapsed = unsafe { GetTickCount64() }.wrapping_sub(now);
        if elapsed < TARGET_FRAME_MS {
            let wait = (TARGET_FRAME_MS - elapsed) as u32;
            if wait > 0 {
                unsafe { Sleep(wait) };
            }
        }
    }
}

extern "system" fn thread_entry(_param: *mut c_void) -> u32 {
    worker_main();
    0
}

#[no_mangle]
pub extern "system" fn DllMain(_hinst: isize, reason: u32, _reserved: *mut c_void) -> BOOL {
    if reason == 1 {
        // DLL_PROCESS_ATTACH：只创建线程，不做其他事（loader lock 安全）
        unsafe {
            let h = CreateThread(ptr::null_mut(), 0, thread_entry, ptr::null_mut(), 0, ptr::null_mut());
            if h != 0 {
                CloseHandle(h);
            }
        }
    }
    1
}

/// 供 rundll32 或测试工具手动触发（DllMain 已自动触发，这里只是空的兼容出口）。
#[no_mangle]
pub extern "system" fn GenshinElementLed_Ping() -> u32 {
    0x474C_4531
}

// 避免 unused 警告
#[allow(dead_code)]
fn _keep(_: Option<AtomicU64>) {}