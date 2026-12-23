//! DLL 内灯控配置：`%LOCALAPPDATA%\SnapHutaoRemastered\GenshinElementLed.ini`
//! 首次运行自动写出默认文件（默认值与 Python 版 config.json 一致）。
//!
//! 键名（扁平 key=value，`#`/`;` 开头为注释，改完重启游戏生效）：
//!   enabled=1
//!   fade_ms=250
//!   min_score=0.80
//!   unknown_hold_s=1.5
//!   no_game_grace_s=4.0
//!   led_brightness=high            # high / medium / low
//!   traveler_element=anemo         # 旅行者当前元素：pyro/hydro/anemo/electro/dendro/cryo/geo（仅 traveler_color=element 时生效）
//!   traveler_color=gradient       # 旅行者灯色：gradient=七元素色循环混合渐变 / white=纯白 / element=按 traveler_element
//!   detect_interval_ms=8           # 两次识别之间的最小间隔（抓帧循环里顺带限速）
//!   mem_read=1                     # 1=优先内存直读 avatarId（失败回退 HUD）；0=只用 HUD
//!   trigger_effect=1               # 自适应扳机：弓箭角色给 DualSense R2/L2 写扳机效果（1=开 0=关；其他武器下个版本再做）
//!   trigger_strength=100           # 扳机力度百分比 0~150（100=默认，0 等价关闭效果）
//!   color_pyro=255,60,20
//!   color_hydro=30,110,255
//!   color_anemo=0,220,170
//!   color_electro=160,70,255
//!   color_dendro=110,205,40
//!   color_cryo=130,220,255
//!   color_geo=255,175,30
//!   color_unknown=190,190,200
//!   color_off=0,0,0
//!   restore_color=0,0,255          # 保留键（进程退出时无法可靠执行，仅作记录）
use std::path::PathBuf;

pub const ELEM_KEYS_CN: [&str; 7] = ["pyro", "hydro", "anemo", "electro", "dendro", "cryo", "geo"];

/// 旅行者灯色模式（ini `traveler_color`）
pub const TRAVELER_COLOR_ELEMENT: u8 = 0; // 按 traveler_element 的单一元素色（旧行为）
pub const TRAVELER_COLOR_WHITE: u8 = 1; // 纯白
pub const TRAVELER_COLOR_GRADIENT: u8 = 2; // 七元素色循环混合渐变

#[derive(Clone)]
pub struct Settings {
    pub enabled: bool,
    pub fade_ms: f32,
    pub min_score: f32,
    pub unknown_hold_s: f32,
    pub no_game_grace_s: f32,
    pub brightness: String,
    /// 旅行者（空/荧）当前元素索引 0..=6；仅 traveler_color=element 时生效
    pub traveler_element: u8,
    /// 旅行者灯色模式：0=按元素 1=白 2=七色渐变
    pub traveler_color: u8,
    pub detect_interval_ms: u64,
    /// 1 = 优先用内存直读 avatarId（失败自动回退 HUD 图像识别）；0 = 只用 HUD
    pub mem_read: bool,
    /// 自适应扳机：弓箭角色按武器给 R2/L2 写扳机效果（v1.2.0 仅弓）；false = 报告里完全不碰扳机字段
    pub trigger_effect: bool,
    /// 扳机力度百分比 0..=150（100=默认；0 等价全 OFF）
    pub trigger_strength: u8,
    pub colors: [[u8; 3]; 9], // 0..6 元素，7 unknown，8 off
    pub restore: [u8; 3],
    pub path: PathBuf,
}

pub const DEFAULT_COLORS: [[u8; 3]; 9] = [
    [255, 60, 20],    // pyro
    [30, 110, 255],   // hydro
    [0, 220, 170],    // anemo
    [160, 70, 255],   // electro
    [110, 205, 40],   // dendro
    [130, 220, 255],  // cryo
    [255, 175, 30],   // geo
    [190, 190, 200],  // unknown
    [0, 0, 0],        // off
];

const DEFAULT_INI: &str = "# 原神元素灯效（DLL 内嵌灯控）配置，改完保存后重启游戏生效\n\
enabled=1\n\
fade_ms=250\n\
min_score=0.80\n\
unknown_hold_s=1.5\n\
no_game_grace_s=4.0\n\
led_brightness=high\n\
traveler_element=anemo\n\
traveler_color=gradient\n\
detect_interval_ms=8\n\
mem_read=1\n\
trigger_effect=1\n\
trigger_strength=100\n\
color_pyro=255,60,20\n\
color_hydro=30,110,255\n\
color_anemo=0,220,170\n\
color_electro=160,70,255\n\
color_dendro=110,205,40\n\
color_cryo=130,220,255\n\
color_geo=255,175,30\n\
color_unknown=190,190,200\n\
color_off=0,0,0\n\
restore_color=0,0,255\n";

fn default_path() -> PathBuf {
    match std::env::var("LOCALAPPDATA") {
        Ok(v) => PathBuf::from(v).join("SnapHutaoRemastered").join("GenshinElementLed.ini"),
        Err(_) => PathBuf::from("GenshinElementLed.ini"),
    }
}

fn parse_rgb(s: &str) -> Option<[u8; 3]> {
    let parts: Vec<&str> = s.split(',').map(|p| p.trim()).collect();
    if parts.len() != 3 {
        return None;
    }
    let mut out = [0u8; 3];
    for i in 0..3 {
        out[i] = parts[i].parse::<i32>().ok()?.clamp(0, 255) as u8;
    }
    Some(out)
}

pub fn load() -> Settings {
    let path = default_path();
    let mut st = Settings {
        enabled: true,
        fade_ms: 250.0,
        min_score: 0.80,
        unknown_hold_s: 1.5,
        no_game_grace_s: 4.0,
        brightness: "high".to_string(),
        traveler_element: 2, // anemo
        traveler_color: TRAVELER_COLOR_GRADIENT,
        detect_interval_ms: 8,
        mem_read: true,
        trigger_effect: true,
        trigger_strength: 100,
        colors: DEFAULT_COLORS,
        restore: [0, 0, 255],
        path: path.clone(),
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&path, DEFAULT_INI);
            return st;
        }
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') || line.starts_with('[') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let k = k.trim().to_ascii_lowercase();
        let v = v.trim();
        match k.as_str() {
            "enabled" => st.enabled = !(v == "0" || v.eq_ignore_ascii_case("false") || v.eq_ignore_ascii_case("off")),
            "fade_ms" => {
                if let Ok(x) = v.parse::<f32>() { st.fade_ms = x.max(0.0); }
            }
            "min_score" => {
                if let Ok(x) = v.parse::<f32>() { st.min_score = x.clamp(0.1, 0.999); }
            }
            "unknown_hold_s" => {
                if let Ok(x) = v.parse::<f32>() { st.unknown_hold_s = x.max(0.0); }
            }
            "no_game_grace_s" => {
                if let Ok(x) = v.parse::<f32>() { st.no_game_grace_s = x.max(0.0); }
            }
            "led_brightness" => st.brightness = v.to_string(),
            "traveler_element" => {
                let vl = v.trim().to_ascii_lowercase();
                if let Some(i) = ELEM_KEYS_CN.iter().position(|k| *k == vl) {
                    st.traveler_element = i as u8;
                } else if let Some(i) = ["火", "水", "风", "雷", "草", "冰", "岩"].iter().position(|k| *k == v.trim()) {
                    st.traveler_element = i as u8;
                }
            }
            "traveler_color" => {
                let vl = v.trim().to_ascii_lowercase();
                st.traveler_color = match vl.as_str() {
                    "white" | "白" | "白色" => TRAVELER_COLOR_WHITE,
                    "gradient" | "grad" | "rainbow" | "mixed" | "渐变" | "七色" | "七色渐变" => TRAVELER_COLOR_GRADIENT,
                    "element" | "elem" | "元素" => TRAVELER_COLOR_ELEMENT,
                    _ => st.traveler_color,
                };
            }
            "detect_interval_ms" => {
                if let Ok(x) = v.parse::<u64>() { st.detect_interval_ms = x.min(1000); }
            }
            "mem_read" => st.mem_read = !(v == "0" || v.eq_ignore_ascii_case("false") || v.eq_ignore_ascii_case("off")),
            "trigger_effect" => st.trigger_effect = !(v == "0" || v.eq_ignore_ascii_case("false") || v.eq_ignore_ascii_case("off")),
            "trigger_strength" => {
                if let Ok(x) = v.parse::<u32>() { st.trigger_strength = x.min(150) as u8; }
            }
            "color_pyro" => if let Some(c) = parse_rgb(v) { st.colors[0] = c },
            "color_hydro" => if let Some(c) = parse_rgb(v) { st.colors[1] = c },
            "color_anemo" => if let Some(c) = parse_rgb(v) { st.colors[2] = c },
            "color_electro" => if let Some(c) = parse_rgb(v) { st.colors[3] = c },
            "color_dendro" => if let Some(c) = parse_rgb(v) { st.colors[4] = c },
            "color_cryo" => if let Some(c) = parse_rgb(v) { st.colors[5] = c },
            "color_geo" => if let Some(c) = parse_rgb(v) { st.colors[6] = c },
            "color_unknown" => if let Some(c) = parse_rgb(v) { st.colors[7] = c },
            "color_off" => if let Some(c) = parse_rgb(v) { st.colors[8] = c },
            "restore_color" => if let Some(c) = parse_rgb(v) { st.restore = c },
            _ => {}
        }
    }
    st
}