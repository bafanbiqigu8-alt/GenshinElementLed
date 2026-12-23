//! 角色头像模板（由 tools/export_templates.py 从 data/ 目录导出后内嵌进 DLL）。
//!
//! templates.bin 格式 v2（小端）：
//!   magic "GLET" | u32 version=2 | u32 count | u32 s_min | u32 s_max | u32 table_offset
//!   每条：u8 element_id | u32 name_len + name(utf8) | u32 w | u32 h | w*h*4 BGRA
//!   表块：count * (s_max - s_min + 1) 个 (i16 cx, i16 cy)，Python cv2 端算好的裁剪中心。
use std::sync::OnceLock;

pub static TEMPLATES_BIN: &[u8] = include_bytes!("../assets/templates.bin");

pub const ELEMENT_KEYS: [&str; 7] = [
    "pyro", "hydro", "anemo", "electro", "dendro", "cryo", "geo",
];
pub const ELEMENT_CN: [&str; 7] = ["火", "水", "风", "雷", "草", "冰", "岩"];
/// 对应 Python 里 colors["unknown"] / colors["off"] 的索引约定
pub const ELEM_UNKNOWN: u8 = 7;
pub const ELEM_OFF: u8 = 8;
/// 旅行者（空/荧）身份模板：模板只说明"这是旅行者"，具体元素由 ini traveler_element 决定
pub const ELEM_TRAVELER: u8 = 9;

/// 武器类型索引（与 avatar_table.rs 第 4 列一致，生成自 characters.json 的 weapon 字段）
pub const WEAPON_SWORD: u8 = 0; // 单手剑
pub const WEAPON_CLAYMORE: u8 = 1; // 双手剑
pub const WEAPON_POLEARM: u8 = 2; // 长柄武器
pub const WEAPON_CATALYST: u8 = 3; // 法器
pub const WEAPON_BOW: u8 = 4; // 弓
pub const WEAPON_UNKNOWN: u8 = 255;
pub const WEAPON_CN: [&str; 5] = ["单手剑", "双手剑", "长柄武器", "法器", "弓"];

/// 武器索引 → 中文名；未知返回 "未知武器"
pub fn weapon_cn(w: u8) -> &'static str {
    WEAPON_CN.get(w as usize).copied().unwrap_or("未知武器")
}

pub struct CharTpl {
    pub element: u8, // 0..=6 对应 ELEMENT_KEYS；9 = 旅行者（见 ELEM_TRAVELER）
    pub name: String,
    /// 128x128 BGRA（与 cv2.imread(IMREAD_UNCHANGED) 字节序一致）
    pub bgra: &'static [u8],
    /// 对应 S 的裁剪中心（来自 Python cv2 计算结果），索引 = s - S_MIN
    pub centers: Vec<(i16, i16)>,
}

pub struct TemplateSet {
    pub chars: Vec<CharTpl>,
    pub s_min: usize,
    pub s_max: usize,
}

fn read_u32(b: &[u8], p: &mut usize) -> u32 {
    let v = u32::from_le_bytes([b[*p], b[*p + 1], b[*p + 2], b[*p + 3]]);
    *p += 4;
    v
}

fn parse() -> TemplateSet {
    let b = TEMPLATES_BIN;
    assert_eq!(&b[0..4], b"GLET", "templates.bin magic mismatch");
    let mut p = 4usize;
    let version = read_u32(b, &mut p);
    assert_eq!(version, 2, "templates.bin version mismatch");
    let count = read_u32(b, &mut p) as usize;
    let s_min = read_u32(b, &mut p) as usize;
    let s_max = read_u32(b, &mut p) as usize;
    let table_offset = read_u32(b, &mut p) as usize;
    let mut raw_chars = Vec::with_capacity(count);
    for _ in 0..count {
        let element = b[p];
        p += 1;
        let name_len = read_u32(b, &mut p) as usize;
        let name = String::from_utf8_lossy(&b[p..p + name_len]).to_string();
        p += name_len;
        let w = read_u32(b, &mut p) as usize;
        let h = read_u32(b, &mut p) as usize;
        assert_eq!((w, h), (128, 128), "template must be 128x128");
        let n = w * h * 4;
        let bgra = &b[p..p + n];
        p += n;
        raw_chars.push((element, name, bgra));
    }
    let span = s_max - s_min + 1;
    let mut q = table_offset;
    let mut chars = Vec::with_capacity(count);
    for (element, name, bgra) in raw_chars {
        let mut centers = Vec::with_capacity(span);
        for _ in 0..span {
            let cx = i16::from_le_bytes([b[q], b[q + 1]]);
            let cy = i16::from_le_bytes([b[q + 2], b[q + 3]]);
            q += 4;
            centers.push((cx, cy));
        }
        chars.push(CharTpl { element, name, bgra, centers });
    }
    TemplateSet { chars, s_min, s_max }
}

pub fn templates() -> &'static TemplateSet {
    static SET: OnceLock<TemplateSet> = OnceLock::new();
    SET.get_or_init(parse)
}

impl TemplateSet {
    /// 取某角色在尺寸 s 下的裁剪中心（Python cv2 端算好的）；超出表范围返回 None。
    pub fn center(&self, tpl: &CharTpl, s: usize) -> Option<(i32, i32)> {
        if s < self.s_min || s > self.s_max {
            return None;
        }
        let (cx, cy) = tpl.centers[s - self.s_min];
        Some((cx as i32, cy as i32))
    }
}