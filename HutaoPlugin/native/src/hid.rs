//! DualSense 灯条 HID 直写（复刻 genshin_led/dualsense.py）。
//!
//! 不依赖 hidapi：动态加载 hid.dll / setupapi.dll，SetupAPI 枚举 HID 接口，
//! 按 VID=0x054C / PID=0x0CE6 且 usage_page=1 / usage=5 选中游戏手柄接口，
//! USB 用 report 0x02（64 字节），蓝牙用 report 0x31（78 字节 + CRC32(seed=0xEADA2D49)）。
//!
//! 注意 valid_flag0 必须保持 0：它管「兼容震动 / 触觉 / 音频」等字段是否生效，
//! 设为 0xFF 会让我们这份只带灯条数据的报告把震动电机清零，表现为游戏偶尔「丢震动」。
//! 灯条只依赖 valid_flag1(灯条/玩家灯) 与 valid_flag2(灯条设置) 两组标志。

use std::ffi::c_void;
use std::ptr;
use std::sync::OnceLock;

type HANDLE = isize;
type BOOLEAN = u8;
type ULONG = u32;
type DWORD = u32;
type BOOL = i32;

const VENDOR_ID: u16 = 0x054C;
const PRODUCT_ID: u16 = 0x0CE6;

const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const FILE_SHARE_READ: u32 = 0x1;
const FILE_SHARE_WRITE: u32 = 0x2;
const OPEN_EXISTING: u32 = 3;
const INVALID_HANDLE_VALUE: isize = -1;

const DIGCF_PRESENT: u32 = 0x02;
const DIGCF_DEVICEINTERFACE: u32 = 0x10;
const ERROR_NO_MORE_ITEMS: u32 = 259;

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C)]
struct SpDeviceInterfaceData {
    cb_size: u32,
    interface_class_guid: Guid,
    flags: u32,
    reserved: usize,
}

#[repr(C)]
struct HiddAttributes {
    size: u32,
    vendor_id: u16,
    product_id: u16,
    version_number: u16,
}

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> isize;
    fn GetProcAddress(module: isize, name: *const u8) -> *const c_void;
    fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        sec: *mut c_void,
        disposition: u32,
        flags: u32,
        template: isize,
    ) -> isize;
    fn WriteFile(h: isize, buf: *const c_void, n: u32, written: *mut u32, overlapped: *mut c_void) -> BOOL;
    fn CloseHandle(h: isize) -> BOOL;
    fn GetLastError() -> u32;
}

struct HidApi {
    setup_get_class_devs: unsafe extern "system" fn(*const Guid, *const u16, isize, u32) -> isize,
    setup_enum_interfaces: unsafe extern "system" fn(isize, *mut c_void, *const Guid, u32, *mut SpDeviceInterfaceData) -> BOOL,
    setup_get_detail: unsafe extern "system" fn(isize, *mut SpDeviceInterfaceData, *mut c_void, u32, *mut u32, *mut c_void) -> BOOL,
    setup_destroy_list: unsafe extern "system" fn(isize) -> BOOL,
    hid_get_guid: unsafe extern "system" fn(*mut Guid),
    hid_get_attributes: unsafe extern "system" fn(isize, *mut HiddAttributes) -> BOOLEAN,
    hid_get_preparsed: unsafe extern "system" fn(isize, *mut *mut c_void) -> BOOLEAN,
    hid_free_preparsed: unsafe extern "system" fn(*mut c_void) -> BOOLEAN,
    hidp_get_caps: unsafe extern "system" fn(*mut c_void, *mut u8) -> i32,
    hid_set_output: unsafe extern "system" fn(isize, *const c_void, ULONG) -> BOOLEAN,
}

unsafe impl Send for HidApi {}
unsafe impl Sync for HidApi {}

fn load_proc(module: isize, name: &str) -> Option<*const c_void> {
    let mut cname: Vec<u8> = name.as_bytes().to_vec();
    cname.push(0);
    let p = unsafe { GetProcAddress(module, cname.as_ptr()) };
    if p.is_null() { None } else { Some(p) }
}

fn api() -> Option<&'static HidApi> {
    static API: OnceLock<Option<HidApi>> = OnceLock::new();
    API.get_or_init(|| unsafe {
        let mut m_hid: Vec<u16> = "hid.dll".encode_utf16().collect();
        m_hid.push(0);
        let mut m_setup: Vec<u16> = "setupapi.dll".encode_utf16().collect();
        m_setup.push(0);
        let hid = LoadLibraryW(m_hid.as_ptr());
        let setup = LoadLibraryW(m_setup.as_ptr());
        if hid == 0 || setup == 0 {
            return None;
        }
        macro_rules! proc {
            ($m:expr, $name:literal, $ty:ty) => {{
                let p = load_proc($m, $name)?;
                Some(std::mem::transmute::<*const c_void, $ty>(p))
            }};
        }
        Some(HidApi {
            setup_get_class_devs: proc!(setup, "SetupDiGetClassDevsW", unsafe extern "system" fn(*const Guid, *const u16, isize, u32) -> isize)?,
            setup_enum_interfaces: proc!(setup, "SetupDiEnumDeviceInterfaces", unsafe extern "system" fn(isize, *mut c_void, *const Guid, u32, *mut SpDeviceInterfaceData) -> BOOL)?,
            setup_get_detail: proc!(setup, "SetupDiGetDeviceInterfaceDetailW", unsafe extern "system" fn(isize, *mut SpDeviceInterfaceData, *mut c_void, u32, *mut u32, *mut c_void) -> BOOL)?,
            setup_destroy_list: proc!(setup, "SetupDiDestroyDeviceInfoList", unsafe extern "system" fn(isize) -> BOOL)?,
            hid_get_guid: proc!(hid, "HidD_GetHidGuid", unsafe extern "system" fn(*mut Guid))?,
            hid_get_attributes: proc!(hid, "HidD_GetAttributes", unsafe extern "system" fn(isize, *mut HiddAttributes) -> BOOLEAN)?,
            hid_get_preparsed: proc!(hid, "HidD_GetPreparsedData", unsafe extern "system" fn(isize, *mut *mut c_void) -> BOOLEAN)?,
            hid_free_preparsed: proc!(hid, "HidD_FreePreparsedData", unsafe extern "system" fn(*mut c_void) -> BOOLEAN)?,
            hidp_get_caps: proc!(hid, "HidP_GetCaps", unsafe extern "system" fn(*mut c_void, *mut u8) -> i32)?,
            hid_set_output: proc!(hid, "HidD_SetOutputReport", unsafe extern "system" fn(isize, *const c_void, ULONG) -> BOOLEAN)?,
        })
    }).as_ref()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Conn {
    Usb,
    Bt,
}

impl Conn {
    pub fn as_str(self) -> &'static str {
        match self {
            Conn::Usb => "USB",
            Conn::Bt => "BT",
        }
    }
}

/// CRC32（IEEE，反射），初值语义与 Python `zlib.crc32(data, 0xEADA2D49)` 等价。
pub fn bt_crc(buf: &[u8]) -> u32 {
    let mut crc: u32 = 0xEADA_2D49 ^ 0xFFFF_FFFF;
    for &b in buf {
        crc ^= b as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    crc ^ 0xFFFF_FFFF
}

pub fn brightness_code(s: &str) -> u8 {
    match s.trim().to_ascii_lowercase().as_str() {
        "medium" | "中" => 0x01,
        "low" | "低" => 0x02,
        _ => 0x00,
    }
}

pub fn build_report(conn: Conn, brightness: u8, rgb: [u8; 3]) -> Vec<u8> {
    match conn {
        Conn::Usb => {
            let mut buf = vec![0u8; 64];
            buf[0] = 0x02;
            // valid_flag0 = 0：不声明震动/触觉/音频字段，避免把游戏正在输出的震动清零
            buf[1] = 0x00;
            buf[2] = 0x57;
            buf[39] = 0x03;
            buf[43] = brightness;
            buf[44] = 0x04;
            buf[45] = rgb[0];
            buf[46] = rgb[1];
            buf[47] = rgb[2];
            buf
        }
        Conn::Bt => {
            let mut buf = vec![0u8; 78];
            buf[0] = 0x31;
            buf[1] = 0x02;
            // valid_flag0 = 0（BT 公共区从 buf[2] 开始）：不动震动
            buf[2] = 0x00;
            buf[3] = 0x57;
            buf[40] = 0x03;
            buf[43] = 0x00;
            buf[44] = brightness;
            buf[45] = 0x04;
            buf[46] = rgb[0];
            buf[47] = rgb[1];
            buf[48] = rgb[2];
            let crc = bt_crc(&buf[..74]);
            buf[74..78].copy_from_slice(&crc.to_le_bytes());
            buf
        }
    }
}

fn write_report(api: &HidApi, h: HANDLE, buf: &[u8]) -> bool {
    let mut written: u32 = 0;
    let ok = unsafe { WriteFile(h, buf.as_ptr() as *const c_void, buf.len() as u32, &mut written, ptr::null_mut()) };
    if ok != 0 {
        dbg(&format!("WriteFile ok id={:#x} len={} written={}", buf[0], buf.len(), written));
        return true;
    }
    dbg(&format!("WriteFile fail id={:#x} len={} err={}", buf[0], buf.len(), unsafe { GetLastError() }));
    // WriteFile 不行时退回 HidD_SetOutputReport
    let ok2 = unsafe { (api.hid_set_output)(h, buf.as_ptr() as *const c_void, buf.len() as u32) };
    dbg(&format!("HidD_SetOutputReport -> {} err={}", ok2, unsafe { GetLastError() }));
    ok2 != 0
}

fn dbg(msg: &str) {
    if std::env::var_os("GLED_HID_DEBUG").is_some() {
        eprintln!("[hid] {}", msg);
    }
}

fn device_usage(api: &HidApi, h: HANDLE) -> Option<(u16, u16)> {
    unsafe {
        let mut attrs = HiddAttributes { size: std::mem::size_of::<HiddAttributes>() as u32, vendor_id: 0, product_id: 0, version_number: 0 };
        if (api.hid_get_attributes)(h, &mut attrs) == 0 {
            dbg("GetAttributes failed");
            return None;
        }
        dbg(&format!("attrs vid={:04X} pid={:04X}", attrs.vendor_id, attrs.product_id));
        if attrs.vendor_id != VENDOR_ID || attrs.product_id != PRODUCT_ID {
            return None;
        }
        let mut prep: *mut c_void = ptr::null_mut();
        if (api.hid_get_preparsed)(h, &mut prep) == 0 || prep.is_null() {
            dbg("GetPreparsedData failed");
            return None;
        }
        let mut caps = [0u8; 256];
        let rc = (api.hidp_get_caps)(prep, caps.as_mut_ptr());
        (api.hid_free_preparsed)(prep);
        if rc != 0x0011_0000 {
            // HIDP_STATUS_SUCCESS = 0x00110000（NTSTATUS 成功码不是 0）
            dbg(&format!("HidP_GetCaps rc={:#x}", rc));
            return None;
        }
        let usage = u16::from_le_bytes([caps[0], caps[1]]);
        let usage_page = u16::from_le_bytes([caps[2], caps[3]]);
        dbg(&format!("caps usage_page={} usage={}", usage_page, usage));
        Some((usage_page, usage))
    }
}

pub struct DualsenseHid {
    handle: HANDLE,
    conn: Conn,
    brightness: u8,
    last: Option<[u8; 3]>,
}

unsafe impl Send for DualsenseHid {}

impl DualsenseHid {
    pub fn connected(&self) -> bool {
        self.handle != 0 && self.handle != INVALID_HANDLE_VALUE
    }

    pub fn conn(&self) -> Option<Conn> {
        if self.connected() { Some(self.conn) } else { None }
    }

    pub fn new(brightness: u8) -> DualsenseHid {
        DualsenseHid { handle: 0, conn: Conn::Usb, brightness, last: None }
    }

    fn close_dev(&mut self) {
        if self.connected() {
            unsafe { CloseHandle(self.handle) };
        }
        self.handle = 0;
        self.last = None;
    }

    pub fn close(&mut self) {
        self.close_dev();
    }

    /// 枚举设备并尝试写一次目标颜色（成功即连接）。返回连接方式。
    fn open_and_probe(&mut self, rgb: [u8; 3]) -> Result<Conn, String> {
        let api = api().ok_or_else(|| "加载 hid.dll / setupapi.dll 失败".to_string())?;
        let mut guid = Guid { data1: 0, data2: 0, data3: 0, data4: [0; 8] };
        unsafe { (api.hid_get_guid)(&mut guid) };
        let devs = unsafe { (api.setup_get_class_devs)(&guid, ptr::null(), 0, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE) };
        dbg(&format!("SetupDiGetClassDevs -> {:x}", devs));
        if devs == 0 || devs == INVALID_HANDLE_VALUE {
            return Err("SetupDiGetClassDevs 失败".to_string());
        }
        let mut last_err = String::from("未找到 DualSense（请确认手柄已用 USB 或蓝牙连上电脑）");
        let mut idx = 0u32;
        let mut found_device = false;
        let mut result: Option<(HANDLE, Conn)> = None;
        loop {
            let mut iface = SpDeviceInterfaceData {
                cb_size: std::mem::size_of::<SpDeviceInterfaceData>() as u32,
                interface_class_guid: Guid { data1: 0, data2: 0, data3: 0, data4: [0; 8] },
                flags: 0,
                reserved: 0,
            };
            let ok = unsafe { (api.setup_enum_interfaces)(devs, ptr::null_mut(), &guid, idx, &mut iface) };
            if ok == 0 {
                // 枚举结束（ERROR_NO_MORE_ITEMS）
                let _ = ERROR_NO_MORE_ITEMS;
                break;
            }
            idx += 1;
            // 取接口路径：cbSize 在 x64 下是 8，路径 UTF-16 从偏移 4 开始
            let mut detail = [0u8; 1024];
            let cb: u32 = if cfg!(target_pointer_width = "64") { 8 } else { 6 };
            detail[0..4].copy_from_slice(&cb.to_le_bytes());
            let mut required = 0u32;
            let ok = unsafe {
                (api.setup_get_detail)(
                    devs,
                    &mut iface,
                    detail.as_mut_ptr() as *mut c_void,
                    detail.len() as u32,
                    &mut required,
                    ptr::null_mut(),
                )
            };
            if ok == 0 {
                dbg(&format!("GetDetail fail idx={} required={}", idx, required));
                continue;
            }
            let path_off = 4usize;
            let mut path_len = 0usize;
            while path_off + path_len * 2 + 1 < detail.len() {
                let w = u16::from_le_bytes([detail[path_off + path_len * 2], detail[path_off + path_len * 2 + 1]]);
                if w == 0 {
                    break;
                }
                path_len += 1;
            }
            let mut wide: Vec<u16> = Vec::with_capacity(path_len + 1);
            for i in 0..path_len {
                wide.push(u16::from_le_bytes([detail[path_off + i * 2], detail[path_off + i * 2 + 1]]));
            }
            wide.push(0);
            dbg(&format!("iface idx={} path={}", idx, String::from_utf16_lossy(&wide[..path_len])));

            let h = unsafe {
                CreateFileW(
                    wide.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    ptr::null_mut(),
                    OPEN_EXISTING,
                    0,
                    0,
                )
            };
            if h == 0 || h == INVALID_HANDLE_VALUE {
                dbg(&format!("CreateFileW fail h={:x} err={}", h, unsafe { GetLastError() }));
                continue;
            }
            match device_usage(api, h) {
                Some((1, 5)) => {
                    found_device = true;
                    // 试 USB 报告
                    let usb = build_report(Conn::Usb, self.brightness, rgb);
                    if write_report(api, h, &usb) {
                        result = Some((h, Conn::Usb));
                        break;
                    }
                    // 试蓝牙报告
                    let bt = build_report(Conn::Bt, self.brightness, rgb);
                    if write_report(api, h, &bt) {
                        result = Some((h, Conn::Bt));
                        break;
                    }
                    last_err = "无法向 DualSense 写入灯条数据（USB/蓝牙报告均失败）".to_string();
                }
                Some((up, us)) => {
                    // 不是游戏手柄接口（例如触摸板/传感器集合），跳过
                    let _ = (up, us);
                }
                None => {}
            }
            unsafe { CloseHandle(h) };
        }
        unsafe { (api.setup_destroy_list)(devs) };
        match result {
            Some((h, conn)) => {
                self.handle = h;
                self.conn = conn;
                self.last = Some(rgb);
                let _ = found_device;
                Ok(conn)
            }
            None => Err(last_err),
        }
    }

    /// 设置灯条颜色；返回 Ok(true) 表示真的写了报告，Ok(false) 表示颜色没变跳过。
    pub fn set_color(&mut self, rgb: [u8; 3], force: bool) -> Result<bool, String> {
        if !force && self.connected() && self.last == Some(rgb) {
            return Ok(false);
        }
        if !self.connected() {
            self.open_and_probe(rgb)?;
            return Ok(true);
        }
        let api = api().ok_or_else(|| "加载 hid.dll / setupapi.dll 失败".to_string())?;
        let buf = build_report(self.conn, self.brightness, rgb);
        if write_report(api, self.handle, &buf) {
            self.last = Some(rgb);
            Ok(true)
        } else {
            self.close_dev();
            Err("写入 DualSense 失败".to_string())
        }
    }
}

impl Drop for DualsenseHid {
    fn drop(&mut self) {
        self.close_dev();
    }
}