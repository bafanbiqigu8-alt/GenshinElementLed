//! 调试工具：直接验证 Rust 端 DualSense HID 写入 / CRC / 配置读取。
//! 用法：
//!   led_probe crc              打印 CRC 测试值（与 Python zlib.crc32(buf, 0xEADA2D49) 对照）
//!   led_probe hold R G B [ms]  把灯条设为指定颜色并保持 ms 毫秒（默认 2000）
//!   led_probe seq [ms]         红→绿→蓝 依次各停 ms 毫秒（默认 1200）

use genshin_element_led_hook::hid::{brightness_code, bt_crc, build_report, Conn, DualsenseHid};
use genshin_element_led_hook::settings;
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(|s| s.as_str()).unwrap_or("seq");
    if mode == "crc" {
        println!("crc(123456789) = {:08X}", bt_crc(b"123456789"));
        let mut buf = vec![0u8; 78];
        buf[0] = 0x31;
        buf[1] = 0x02;
        buf[2] = 0xFF;
        buf[3] = 0x57;
        buf[40] = 0x03;
        buf[44] = 0x00;
        buf[45] = 0x04;
        buf[46] = 0xAA;
        buf[47] = 0xBB;
        buf[48] = 0xCC;
        println!("crc(sample74)  = {:08X}", bt_crc(&buf[..74]));
        return;
    }
    let st = settings::load();
    println!("config path = {}", st.path.display());
    println!("enabled={} fade={} min_score={} brightness={} colors={:?}", st.enabled, st.fade_ms, st.min_score, st.brightness, st.colors);
    let mut led = DualsenseHid::new(brightness_code(&st.brightness));
    let mut apply = |rgb: [u8; 3]| {
        match led.set_color(rgb, true) {
            Ok(w) => println!("set {:?} -> ok(wrote={}) conn={:?}", rgb, w, led.conn().map(|c| c.as_str())),
            Err(e) => println!("set {:?} -> ERR: {}", rgb, e),
        }
    };
    if mode == "hold" {
        let r = args.get(2).and_then(|s| s.parse::<u8>().ok()).unwrap_or(255);
        let g = args.get(3).and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
        let b = args.get(4).and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
        let ms = args.get(5).and_then(|s| s.parse::<u64>().ok()).unwrap_or(2000);
        apply([r, g, b]);
        std::thread::sleep(Duration::from_millis(ms));
        return;
    }
    // 顺便打印 USB 报告的 CRC 字段（仅调试）
    let _ = build_report(Conn::Usb, 0, [0, 0, 0]);
    let ms = args.get(2).and_then(|s| s.parse::<u64>().ok()).unwrap_or(1200);
    for rgb in [[255u8, 0, 0], [0, 255, 0], [0, 0, 255], [0, 0, 0]] {
        apply(rgb);
        std::thread::sleep(Duration::from_millis(ms));
    }
}