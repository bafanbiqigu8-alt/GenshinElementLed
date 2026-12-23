//! 调试：导出 Rust 侧生成的头像画布（BGRA）以便与 Python detector._canvas 对比。
//! 用法: dump_canvas <字符名, 如 菲谢尔> <S> <out.raw> [--resized]
use genshin_element_led_hook::detector::{debug_make_canvas, debug_make_resized};
use genshin_element_led_hook::templates::templates;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let resized = args.iter().any(|a| a == "--resized");
    let args: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    if args.len() < 4 {
        eprintln!("usage: dump_canvas <id/name> <S> <out.raw> [--resized]");
        std::process::exit(2);
    }
    let key = &args[1];
    let s: usize = args[2].parse().unwrap();
    let chars = &templates().chars;
    let idx = chars
        .iter()
        .position(|c| &c.name == *key)
        .or_else(|| key.parse::<usize>().ok())
        .expect("char not found");
    let canvas = if resized { debug_make_resized(idx, s) } else { debug_make_canvas(idx, s) };
    std::fs::write(&args[3], &canvas).unwrap();
    println!("wrote {} bytes ({} S={} resized={})", canvas.len(), chars[idx].name, s, resized);
}