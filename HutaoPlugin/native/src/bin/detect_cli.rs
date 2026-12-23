//! 调试/一致性对比工具：用 Rust 检测器识别一张 PNG 截图。
//! 用法: detect_cli <image.png> [--repeat N] [--rows]
use std::fs::File;
use std::time::Instant;

use genshin_element_led_hook::detector::{Detector, Frame};
use genshin_element_led_hook::templates::ELEMENT_KEYS;

fn load_png_bgra(path: &str) -> (i32, i32, Vec<u8>) {
    let mut dec = png::Decoder::new(std::io::BufReader::new(File::open(path).expect("open png")));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().expect("read png info");
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).expect("decode png");
    let (w, h) = (info.width as i32, info.height as i32);
    let n = (w * h) as usize;
    let mut bgra = vec![0u8; n * 4];
    match info.color_type {
        png::ColorType::Rgb => {
            let d = &buf[..n * 3];
            for i in 0..n {
                bgra[i * 4] = d[i * 3 + 2];
                bgra[i * 4 + 1] = d[i * 3 + 1];
                bgra[i * 4 + 2] = d[i * 3];
                bgra[i * 4 + 3] = 255;
            }
        }
        png::ColorType::Rgba => {
            let d = &buf[..n * 4];
            for i in 0..n {
                bgra[i * 4] = d[i * 4 + 2];
                bgra[i * 4 + 1] = d[i * 4 + 1];
                bgra[i * 4 + 2] = d[i * 4];
                bgra[i * 4 + 3] = d[i * 4 + 3];
            }
        }
        png::ColorType::Grayscale => {
            let d = &buf[..n];
            for i in 0..n {
                bgra[i * 4] = d[i];
                bgra[i * 4 + 1] = d[i];
                bgra[i * 4 + 2] = d[i];
                bgra[i * 4 + 3] = 255;
            }
        }
        png::ColorType::GrayscaleAlpha => {
            let d = &buf[..n * 2];
            for i in 0..n {
                bgra[i * 4] = d[i * 2];
                bgra[i * 4 + 1] = d[i * 2];
                bgra[i * 4 + 2] = d[i * 2];
                bgra[i * 4 + 3] = d[i * 2 + 1];
            }
        }
        other => panic!("unsupported png color type: {other:?}"),
    }
    (w, h, bgra)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: detect_cli <image.png> [--repeat N] [--rows]");
        std::process::exit(2);
    }
    let mut repeat = 1usize;
    let mut show_rows = false;
    let mut strip = false;
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--repeat" => {
                i += 1;
                repeat = args[i].parse().unwrap_or(1);
            }
            "--rows" => show_rows = true,
            "--strip" => strip = true,
            _ => {}
        }
        i += 1;
    }
    let (w, h, bgra) = load_png_bgra(&args[1]);
    // --strip: 模拟 DLL 运行时只抓右侧队伍栏窄条（Frame.x0 != 0）
    let (x0, sw, bgra) = if strip {
        let sw = ((0.30 * h as f32 + 8.0).round() as i32).clamp(1, w);
        let x0 = w - sw;
        let mut out = vec![0u8; (sw as usize) * (h as usize) * 4];
        for y in 0..h as usize {
            let src = (y * w as usize + x0 as usize) * 4;
            let dst = y * sw as usize * 4;
            let n = sw as usize * 4;
            out[dst..dst + n].copy_from_slice(&bgra[src..src + n]);
        }
        (x0, sw, out)
    } else {
        (0, w, bgra)
    };
    let frame = Frame { w, h, x0, sw, sh: h, bgra: &bgra };
    let mut det = Detector::new(0.80);
    let t0 = Instant::now();
    det.warmup(h);
    let warm_ms = t0.elapsed().as_secs_f32() * 1000.0;

    let mut total_ms = 0f64;
    let mut last = None;
    for _ in 0..repeat.max(1) {
        let t = Instant::now();
        last = Some(det.detect(&frame));
        total_ms += t.elapsed().as_secs_f64() * 1000.0;
    }
    let d = last.unwrap();
    let elem = d.element.map(|e| if e == 9 { "traveler" } else { ELEMENT_KEYS.get(e as usize).copied().unwrap_or("?") }).unwrap_or("-");
    let name = d.name.clone().unwrap_or_else(|| "-".to_string());
    let layout = d.layout.map(|l| l.as_str()).unwrap_or("-");
    println!(
        "layout={} element={} name={} score={:.4} active_row={} slot={} box={:?} warmup_ms={:.1} avg_ms={:.2}",
        layout,
        elem,
        name,
        d.score,
        d.active_row.map(|v| v as i32).unwrap_or(-1),
        d.row.map(|v| v as i32).unwrap_or(-1),
        d.box_xywh,
        warm_ms,
        total_ms / repeat.max(1) as f64
    );
    if show_rows {
        for (i, r) in d.rows.iter().enumerate() {
            println!(
                "  row{} y={:.1} name_white={:.0} badge_white={:.0} banner_diff={:.1} active_score={:.1}",
                i + 1,
                r.y,
                r.name_white,
                r.badge_white,
                r.banner_diff,
                r.active_score
            );
        }
    }
}