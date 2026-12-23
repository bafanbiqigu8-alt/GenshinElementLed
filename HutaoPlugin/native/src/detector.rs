//! 原神 HUD 队伍栏识别（detector.py 的 Rust 移植版，算法同源）。
//!
//! 输入：一帧 BGRA 图像（整帧，或只含右侧队伍栏的窄条 —— 用 x0/sw 描述可见范围）。
//! 输出：当前场上角色的元素 / 名字 / 置信度 / 布局 / 活跃行。
//!
//! 支持两套 HUD 布局（游戏随最后输入设备在键鼠/手柄界面间切换）：
//!   kbm：4 行，行距 0.0847H，头像中心距右缘 0.117H，编号牌白像素作证据；
//!   pad：4 行，行距 0.0710H，头像中心距右缘 0.181H，在场行有高亮横幅（对首行 y0 做相位扫描）。
//! 头像匹配：32x32 粗搜（3 尺寸 × 偏移网格）→ 前 6 名原分辨率带 alpha 掩码精修 → 校验。

use std::collections::HashMap;
use std::rc::Rc;

use crate::templates::{templates, CharTpl};

// ---------- 几何参数（按画面高度 H 归一化，同 detector.py） ----------
pub const ROW_COUNT: usize = 4;
const NAME_BOX: (f32, f32, f32, f32) = (-0.245, -0.155, -0.026, 0.012);
const BADGE_BOX: (f32, f32, f32) = (-0.0444, 0.014, 0.013);

const KBM_ROW_Y0: f32 = 0.3306;
const KBM_ROW_DY: f32 = 0.0847;
const KBM_AVATAR_X: f32 = 0.117;
const KBM_SCALES: [f32; 3] = [0.0790, 0.0852, 0.0910];

const PAD_ROW_Y0: f32 = 0.3313;
const PAD_ROW_DY: f32 = 0.0710;
const PAD_AVATAR_X: f32 = 0.181;
const PAD_SCALES: [f32; 3] = [0.0656, 0.0708, 0.0756];

const ACTIVE_MIN_SCORE: f32 = 100.0;
const ACTIVE_MIN_MARGIN: f32 = 40.0;
const BADGE_EVIDENCE: f32 = 60.0;
// 键鼠队伍栏整体位置会变化：对首行 y0 做相位扫描，用编号牌排布锁定行网格。
const KBM_Y0_SCAN: (f32, f32, f32) = (0.140, 0.400, 0.004);
const KBM_STRONG_BADGE: f32 = 200.0;
const KBM_ACTIVE_BADGE_MAX: f32 = 80.0;
// 手柄界面：用名字右侧的白色 ◀ 三角箭头定位在场行（不受亮背景横幅干扰）。
const PAD_ARROW_X: (f32, f32) = (-0.255, -0.175);
const PAD_ARROW_Y: (f32, f32) = (0.22, 0.57);
const PAD_ARROW_THRESHOLD: f32 = 0.78;
const PAD_ARROW_ROW_OFFSET: f32 = 0.0052;

const BANNER_X: (f32, f32) = (-0.27, -0.15);
const BANNER_A_DY: f32 = 0.014;
const BANNER_REF_DY: (f32, f32) = (0.032, 0.048);
const PAD_MIN_SCORE: f32 = 12.0;
const PAD_MIN_MARGIN: f32 = 8.0;
const PAD_NAME_MIN: f32 = 100.0;
const PAD_Y0_SCAN: (f32, f32) = (0.265, 0.004);

const COARSE_N: usize = 32;
const COARSE_TOPK: usize = 6;
const REFINE_DS: [i32; 4] = [-4, 0, 4, 8];
const REFINE_MARGIN: f32 = 12.0;
const VERIFY_TOLERANCE: f32 = 0.03;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    Kbm,
    Pad,
}

impl Layout {
    pub fn as_str(self) -> &'static str {
        match self {
            Layout::Kbm => "kbm",
            Layout::Pad => "pad",
        }
    }
    pub fn cn(self) -> &'static str {
        match self {
            Layout::Kbm => "键鼠界面",
            Layout::Pad => "手柄界面",
        }
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct RowMetric {
    pub y: f32,
    pub name_white: f32,
    pub badge_white: f32,
    pub banner_diff: f32,
    pub active_score: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Detection {
    pub element: Option<u8>,
    pub name: Option<String>,
    pub score: f32,
    pub row: Option<usize>,
    pub active_row: Option<usize>,
    pub rows: Vec<RowMetric>,
    pub layout: Option<Layout>,
    pub box_xywh: Option<(i32, i32, i32, i32)>, // x0,y0,x1,y1
    /// true = 来自内存直读 avatarId（非 HUD 图像识别）
    pub via_mem: bool,
    /// 武器类型索引（0=单手剑 1=双手剑 2=长柄 3=法器 4=弓；None=未知）。内存路径来自 avatar_table，HUD 路径由灯控按名字反查
    pub weapon: Option<u8>,
}

impl Detection {
    pub fn element_cn(&self) -> &'static str {
        match self.element {
            Some(e) if (e as usize) < crate::templates::ELEMENT_CN.len() => crate::templates::ELEMENT_CN[e as usize],
            _ => "",
        }
    }
}

/// BGRA 帧视图。x0 为可见条带最左列在整帧坐标系里的 x；整帧时 x0=0、sw=w、sh=h。
/// 像素字节序：B,G,R,A（GDI DIB / cv2 BGRA 一致）。
pub struct Frame<'a> {
    pub w: i32,
    pub h: i32,
    pub x0: i32,
    pub sw: i32,
    pub sh: i32,
    pub bgra: &'a [u8],
}

impl<'a> Frame<'a> {
    #[inline]
    fn stride(&self) -> usize {
        self.sw as usize * 4
    }
    #[inline]
    fn vis_x0(&self) -> i32 {
        self.x0.max(0)
    }
    #[inline]
    fn vis_x1(&self) -> i32 {
        (self.x0 + self.sw).min(self.w)
    }
    #[inline]
    fn vis_y1(&self) -> i32 {
        self.sh.min(self.h)
    }
    /// 请求的区块（整帧坐标）是否完全落在可见条带内
    #[inline]
    fn contains(&self, x: i32, y: i32, w: i32, h: i32) -> bool {
        w > 0
            && h > 0
            && x >= self.vis_x0()
            && x + w <= self.vis_x1()
            && y >= 0
            && y + h <= self.vis_y1()
    }
    /// 取 BGRA 像素（坐标必须已在可见范围内）
    #[inline(always)]
    fn px(&self, x: i32, y: i32) -> [u8; 4] {
        let i = (y as usize) * self.stride() + ((x - self.x0) as usize) * 4;
        [self.bgra[i], self.bgra[i + 1], self.bgra[i + 2], self.bgra[i + 3]]
    }
}

// ---------- 缩放（复刻 cv2.resize INTER_AREA：缩小=面积平均，放大=最近邻） ----------
fn axis_weights(src: usize, dst: usize) -> Vec<Vec<(u32, f32)>> {
    let mut out = Vec::with_capacity(dst);
    if dst >= src {
        for d in 0..dst {
            let s = (d * src / dst) as u32;
            out.push(vec![(s, 1.0)]);
        }
        return out;
    }
    let scale = src as f32 / dst as f32;
    for d in 0..dst {
        let start = d as f32 * scale;
        let end = (d + 1) as f32 * scale;
        let i0 = start.floor() as usize;
        let i1 = (end.ceil() as usize).min(src);
        let mut row = Vec::with_capacity(i1.saturating_sub(i0));
        for i in i0..i1 {
            let a = start.max(i as f32);
            let b = end.min(i as f32 + 1.0);
            let w = b - a;
            if w > 0.0 {
                row.push((i as u32, w / scale));
            }
        }
        out.push(row);
    }
    out
}

/// 通用多通道平面缩放（逐通道面积/最近邻）。
fn resize_planes(src: &[u8], sw: usize, sh: usize, ch: usize, dw: usize, dh: usize) -> Vec<u8> {
    let wx = axis_weights(sw, dw);
    let wy = axis_weights(sh, dh);
    // 横向：sh × dw × ch
    let mut tmp = vec![0f32; sh * dw * ch];
    for y in 0..sh {
        for dx in 0..dw {
            for &(sx, wt) in &wx[dx] {
                let si = (y * sw + sx as usize) * ch;
                let di = (y * dw + dx) * ch;
                for c in 0..ch {
                    tmp[di + c] += src[si + c] as f32 * wt;
                }
            }
        }
    }
    // 纵向：dh × dw × ch
    let mut out = vec![0u8; dh * dw * ch];
    for dy in 0..dh {
        for dx in 0..dw {
            let mut acc = [0f32; 4];
            for &(sy, wt) in &wy[dy] {
                let ti = (sy as usize * dw + dx) * ch;
                for c in 0..ch {
                    acc[c] += tmp[ti + c] * wt;
                }
            }
            let di = (dy * dw + dx) * ch;
            for c in 0..ch {
                // 用「四舍六入五成双」贴近 OpenCV 的 saturate_cast（cvtps 的 nearest-even）
                out[di + c] = acc[c].round_ties_even().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// 先把帧里的 S×S BGR 区块做 INTER_AREA 缩到 32×32，再转成 RGB f32（像素优先 r,g,b）。
fn crop_resize_to_rgb32(frame: &Frame, x0: i32, y0: i32, s: usize, out: &mut [f32; COARSE_N * COARSE_N * 3]) {
    let wx = axis_weights(s, COARSE_N);
    let wy = axis_weights(s, COARSE_N);
    // 横向：s 行 × 32 列 × 3 通道（f32）
    let mut tmp = vec![0f32; s * COARSE_N * 3];
    let stride = frame.stride();
    let data = frame.bgra;
    for y in 0..s {
        let row_base = (y0 as usize + y) * stride;
        for dx in 0..COARSE_N {
            let mut acc = [0f32; 3];
            for &(sx, wt) in &wx[dx] {
                let gx = x0 + sx as i32;
                let i = row_base + ((gx - frame.x0) as usize) * 4;
                // 存 BGR 顺序，后面转 RGB
                acc[0] += data[i] as f32 * wt;
                acc[1] += data[i + 1] as f32 * wt;
                acc[2] += data[i + 2] as f32 * wt;
            }
            let ti = (y * COARSE_N + dx) * 3;
            tmp[ti] = acc[0];
            tmp[ti + 1] = acc[1];
            tmp[ti + 2] = acc[2];
        }
    }
    // 纵向 → dst dx,dy；输出 RGB
    for dy in 0..COARSE_N {
        for dx in 0..COARSE_N {
            let mut acc = [0f32; 3];
            for &(sy, wt) in &wy[dy] {
                let ti = (sy as usize * COARSE_N + dx) * 3;
                acc[0] += tmp[ti] * wt;
                acc[1] += tmp[ti + 1] * wt;
                acc[2] += tmp[ti + 2] * wt;
            }
            let oi = (dy * COARSE_N + dx) * 3;
            // BGR -> RGB
            out[oi] = acc[2];
            out[oi + 1] = acc[1];
            out[oi + 2] = acc[0];
        }
    }
}

// ---------- 头像画布与匹配模板 ----------
struct NccTpl {
    s: usize,
    px: Vec<u16>,
    py: Vec<u16>,
    tp: Vec<[f32; 3]>, // 已去均值（B,G,R），加权 0/1
    norm_sq: f64,
    count: f64,
}

struct CanvasEntry {
    bgra: Vec<u8>,
    dense: NccTpl,
    sparse: NccTpl,
}

/// 复刻 detector._canvas：128x128 BGRA → 缩放到 S → 按 alpha>40 包围盒中心裁成居中 S×S（越界补透明）。
/// 裁剪中心优先用模板里 Python cv2 端预计算好的表（避免缩放边界 ±1 舍入导致 1px 错位），表外才现算。
fn make_canvas(tpl: &CharTpl, s: usize) -> Vec<u8> {
    let resized = resize_planes(tpl.bgra, 128, 128, 4, s, s);
    let (cx, cy) = match templates().center(tpl, s) {
        Some(c) => c,
        None => {
            let mut minx = i32::MAX;
            let mut miny = i32::MAX;
            let mut maxx = -1i32;
            let mut maxy = -1i32;
            for y in 0..s {
                for x in 0..s {
                    let a = resized[(y * s + x) * 4 + 3];
                    if a > 40 {
                        let (xi, yi) = (x as i32, y as i32);
                        if xi < minx { minx = xi; }
                        if xi > maxx { maxx = xi; }
                        if yi < miny { miny = yi; }
                        if yi > maxy { maxy = yi; }
                    }
                }
            }
            let cx = if maxx >= 0 { (minx + maxx) / 2 } else { s as i32 / 2 };
            let cy = if maxy >= 0 { (miny + maxy) / 2 } else { s as i32 / 2 };
            (cx, cy)
        }
    };
    let mut out = vec![0u8; s * s * 4];
    let half = (s / 2) as i32;
    for y in 0..s {
        let sy = cy - half + y as i32;
        if sy < 0 || sy >= s as i32 {
            continue;
        }
        for x in 0..s {
            let sx = cx - half + x as i32;
            if sx < 0 || sx >= s as i32 {
                continue;
            }
            let si = ((sy as usize) * s + sx as usize) * 4;
            let di = (y * s + x) * 4;
            out[di..di + 4].copy_from_slice(&resized[si..si + 4]);
        }
    }
    out
}

fn build_ncc(bgra: &[u8], s: usize, sample: usize) -> NccTpl {
    let mut px = Vec::new();
    let mut py = Vec::new();
    let mut sum = [0f64; 3];
    for y in (0..s).step_by(sample) {
        for x in (0..s).step_by(sample) {
            let i = (y * s + x) * 4;
            if bgra[i + 3] > 128 {
                px.push(x as u16);
                py.push(y as u16);
                sum[0] += bgra[i] as f64;
                sum[1] += bgra[i + 1] as f64;
                sum[2] += bgra[i + 2] as f64;
            }
        }
    }
    let count = px.len();
    if count == 0 {
        return NccTpl { s, px, py, tp: Vec::new(), norm_sq: 0.0, count: 0.0 };
    }
    let mean = [sum[0] / count as f64, sum[1] / count as f64, sum[2] / count as f64];
    let mut tp = Vec::with_capacity(count);
    let mut norm_sq = 0f64;
    for k in 0..count {
        let i = (py[k] as usize * s + px[k] as usize) * 4;
        let v = [
            bgra[i] as f64 - mean[0],
            bgra[i + 1] as f64 - mean[1],
            bgra[i + 2] as f64 - mean[2],
        ];
        norm_sq += v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
        tp.push([v[0] as f32, v[1] as f32, v[2] as f32]);
    }
    NccTpl { s, px, py, tp, norm_sq, count: count as f64 }
}

impl CanvasEntry {
    fn new(tpl: &CharTpl, s: usize) -> CanvasEntry {
        let bgra = make_canvas(tpl, s);
        let dense = build_ncc(&bgra, s, 1);
        let sparse = build_ncc(&bgra, s, 2);
        CanvasEntry { bgra, dense, sparse }
    }
}

/// 在帧的 (tx, ty) 处按掩码模板算加权皮尔逊相关系数（= cv2 TM_CCOEFF_NORMED + mask）。
/// 累加必须用 f64：纯色/近纯色区域（加载黑屏、转场白闪）方差是 ~1e7 量级相减的结果，
/// f32 累加的舍入误差会把方差打成 ~0 而协方差非 0，算出 >1 的假高分（实测出现过 2.658）。
#[inline]
fn ncc_at(frame: &Frame, tpl: &NccTpl, tx: i32, ty: i32) -> f32 {
    let stride = frame.stride() as isize;
    let base = unsafe {
        frame
            .bgra
            .as_ptr()
            .offset(((ty - 0) as isize) * stride + ((tx - frame.x0) as isize) * 4)
    };
    let mut s1 = [0f64; 3];
    let mut s2 = [0f64; 3];
    let mut dot = 0f64;
    let px = &tpl.px;
    let py = &tpl.py;
    let tp = &tpl.tp;
    for k in 0..px.len() {
        let p = unsafe { base.offset(py[k] as isize * stride + (px[k] as isize) * 4) };
        let (b, g, r) = unsafe { (*p, *p.offset(1), *p.offset(2)) };
        let bf = b as f64;
        let gf = g as f64;
        let rf = r as f64;
        let t = unsafe { tp.get_unchecked(k) };
        dot += t[0] as f64 * bf + t[1] as f64 * gf + t[2] as f64 * rf;
        s1[0] += bf;
        s1[1] += gf;
        s1[2] += rf;
        s2[0] += bf * bf;
        s2[1] += gf * gf;
        s2[2] += rf * rf;
    }
    let inv = 1.0 / tpl.count;
    let e = (s2[0] - s1[0] * s1[0] * inv)
        + (s2[1] - s1[1] * s1[1] * inv)
        + (s2[2] - s1[2] * s1[2] * inv);
    if e <= 1e-6 || tpl.norm_sq <= 1e-12 {
        return 0.0;
    }
    let sc = dot / (e * tpl.norm_sq).sqrt();
    sc.clamp(-1.0, 1.0) as f32
}

/// 在给定窗口内做掩码模板匹配：先稀疏（1/4 像素、步长 2 位置）找峰，再在峰附近 ±2 用全像素精算。
/// 返回 (score, 窗口内左上角偏移 ox, oy)。
fn match_window(frame: &Frame, dense: &NccTpl, sparse: &NccTpl, wx0: i32, wy0: i32, win_w: i32, win_h: i32) -> Option<(f32, i32, i32)> {
    let s = dense.s as i32;
    let nx = win_w - s + 1;
    let ny = win_h - s + 1;
    if nx <= 0 || ny <= 0 || !frame.contains(wx0, wy0, win_w, win_h) || dense.count <= 0.0 {
        return None;
    }
    // 阶段 A：稀疏扫峰（位置步长 2）
    let mut best_a = f32::NEG_INFINITY;
    let mut bx = 0i32;
    let mut by = 0i32;
    let mut oy = 0;
    while oy < ny {
        let mut ox = 0;
        while ox < nx {
            let sc = ncc_at(frame, sparse, wx0 + ox, wy0 + oy);
            if sc > best_a {
                best_a = sc;
                bx = ox;
                by = oy;
            }
            ox += 2;
        }
        oy += 2;
    }
    // 阶段 B：在 (bx,by) ±2 范围用全像素精确打分
    let mut best = f32::NEG_INFINITY;
    let mut rx = bx;
    let mut ry = by;
    for dy in -2..=2i32 {
        let yy = by + dy;
        if yy < 0 || yy >= ny {
            continue;
        }
        for dx in -2..=2i32 {
            let xx = bx + dx;
            if xx < 0 || xx >= nx {
                continue;
            }
            let sc = ncc_at(frame, dense, wx0 + xx, wy0 + yy);
            if sc > best {
                best = sc;
                rx = xx;
                ry = yy;
            }
        }
    }
    Some((best, rx, ry))
}

/// 调试用：导出某角色的 S×S BGRA 画布（与 Python detector._canvas 对应）。
pub fn debug_make_canvas(char_idx: usize, s: usize) -> Vec<u8> {
    make_canvas(&crate::templates::templates().chars[char_idx], s)
}

/// 调试用：只导出 128→S 缩放后的 BGRA（裁剪前）。
pub fn debug_make_resized(char_idx: usize, s: usize) -> Vec<u8> {
    resize_planes(crate::templates::templates().chars[char_idx].bgra, 128, 128, 4, s, s)
}

// ---------- 粗搜模板库（32x32） ----------
struct CoarseTpl {
    pix: Vec<u16>,       // 32x32 像素序号
    tw: Vec<[f32; 3]>,   // (rgb - mean)，已乘 w(=1)
    normt: f64,
    sw: f64,
}

struct Bank {
    tpls: Vec<Option<CoarseTpl>>,
}

fn build_bank(chars: &[CharTpl], canvases: &mut HashMap<(usize, usize), Rc<CanvasEntry>>, s: usize) -> Bank {
    const N: usize = COARSE_N;
    let mut tpls = Vec::with_capacity(chars.len());
    for (ci, c) in chars.iter().enumerate() {
        let key = (ci, s);
        let entry = canvases.entry(key).or_insert_with(|| Rc::new(CanvasEntry::new(c, s)));
        let bgra = &entry.bgra;
        // 颜色：BGR 平面 → 32x32 → RGB f32
        let mut bgr_plane = vec![0u8; s * s * 3];
        let mut a_plane = vec![0u8; s * s];
        for p in 0..s * s {
            bgr_plane[p * 3] = bgra[p * 4];
            bgr_plane[p * 3 + 1] = bgra[p * 4 + 1];
            bgr_plane[p * 3 + 2] = bgra[p * 4 + 2];
            a_plane[p] = bgra[p * 4 + 3];
        }
        let rgb32_bgr = resize_planes(&bgr_plane, s, s, 3, N, N);
        let a32 = resize_planes(&a_plane, s, s, 1, N, N);
        // 阈值 >235 并 3x3 腐蚀（边界按不腐蚀处理）
        let mut a = [0u8; N * N];
        for p in 0..N * N {
            a[p] = if a32[p] > 235 { 1 } else { 0 };
        }
        let mut er = [0u8; N * N];
        for y in 0..N {
            for x in 0..N {
                let mut ok = true;
                'nb: for dy in -1..=1i32 {
                    for dx in -1..=1i32 {
                        let yy = y as i32 + dy;
                        let xx = x as i32 + dx;
                        if yy < 0 || yy >= N as i32 || xx < 0 || xx >= N as i32 {
                            continue; // 边界视作不受腐蚀
                        }
                        if a[yy as usize * N + xx as usize] == 0 {
                            ok = false;
                            break 'nb;
                        }
                    }
                }
                er[y * N + x] = if ok { 1 } else { 0 };
            }
        }
        let sw: f64 = er.iter().map(|&v| v as u32).sum::<u32>() as f64;
        if sw < 30.0 {
            tpls.push(None);
            continue;
        }
        // RGB f32（来自 BGR 平面：idx 0=B,1=G,2=R）
        let mut rgb = vec![[0f32; 3]; N * N];
        let mut mean = [0f32; 3];
        for p in 0..N * N {
            rgb[p] = [
                rgb32_bgr[p * 3 + 2] as f32,
                rgb32_bgr[p * 3 + 1] as f32,
                rgb32_bgr[p * 3] as f32,
            ];
            if er[p] != 0 {
                mean[0] += rgb[p][0];
                mean[1] += rgb[p][1];
                mean[2] += rgb[p][2];
            }
        }
        mean[0] /= sw as f32;
        mean[1] /= sw as f32;
        mean[2] /= sw as f32;
        let mut pix = Vec::new();
        let mut tw = Vec::new();
        let mut norm2 = 0f64;
        for p in 0..N * N {
            if er[p] != 0 {
                let t = [rgb[p][0] - mean[0], rgb[p][1] - mean[1], rgb[p][2] - mean[2]];
                norm2 += (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]) as f64;
                pix.push(p as u16);
                tw.push(t);
            }
        }
        tpls.push(Some(CoarseTpl { pix, tw, normt: norm2.sqrt() + 1e-6, sw }));
    }
    Bank { tpls }
}

#[inline]
fn coarse_score(crop: &[f32; COARSE_N * COARSE_N * 3], t: &CoarseTpl) -> f32 {
    // 同样用 f64 累加，避免平坦/纯色缩略图上的方差抵消误差产生 >1 的假高分
    let mut dot = 0f64;
    let mut c1 = [0f64; 3];
    let mut c2 = [0f64; 3];
    for k in 0..t.pix.len() {
        let i = t.pix[k] as usize * 3;
        let r = crop[i] as f64;
        let g = crop[i + 1] as f64;
        let b = crop[i + 2] as f64;
        let w = t.tw[k];
        dot += w[0] as f64 * r + w[1] as f64 * g + w[2] as f64 * b;
        c1[0] += r;
        c1[1] += g;
        c1[2] += b;
        c2[0] += r * r;
        c2[1] += g * g;
        c2[2] += b * b;
    }
    let sw = t.sw;
    let e = (c2[0] - c1[0] * c1[0] / sw)
        + (c2[1] - c1[1] * c1[1] / sw)
        + (c2[2] - c1[2] * c1[2] / sw);
    if e <= 1e-6 || t.normt <= 1e-12 {
        return 0.0;
    }
    let sc = dot / (e.sqrt() * t.normt);
    sc.clamp(-1.0, 1.0) as f32
}

// ---------- 检测器 ----------
#[derive(Clone)]
struct Verified {
    row: usize,
    row_y: f32,
    char_idx: usize,
    s: usize,
    cx: i32,
    cy: i32,
    layout: Layout,
}

#[derive(Clone)]
struct ArrowKernel {
    h: i32,
    w: i32,
    pad: i32,
    kw: i32,
    kh: i32,
    nin: i32,
    nout: i32,
    row_xl: Vec<i32>,
}

impl ArrowKernel {
    fn for_frame(h_frame: i32) -> ArrowKernel {
        let s = h_frame as f32 / 1440.0;
        let h = (((13.0 * s).round() as i32).max(7)) | 1;
        let w = (((9.0 * s).round() as i32).max(5)) | 1;
        let pad = ((3.0 * s).round() as i32).max(2);
        let kw = w + 2 * pad;
        let kh = h + 2 * pad;
        let maxd = (h - 1) as f32 / 2.0;
        let mut row_xl = Vec::with_capacity(h as usize);
        let mut nin = 0i32;
        for i in 0..h {
            let d = (i as f32 - maxd).abs();
            let xl = if maxd > 0.0 {
                ((w - 1) as f32 * d / maxd).round() as i32
            } else {
                0
            };
            row_xl.push(xl);
            nin += w - xl;
        }
        let nbox = kw * kh;
        ArrowKernel { h, w, pad, kw, kh, nin, nout: nbox - nin, row_xl }
    }
}

pub struct Detector {
    pub min_score: f32,
    chars: &'static [CharTpl],
    canvases: HashMap<(usize, usize), Rc<CanvasEntry>>,
    banks: HashMap<usize, Rc<Bank>>,
    verified: Option<Verified>,
    arrow_kernel: Option<(i32, ArrowKernel)>,
    // 横幅亮度积分：对固定 x 范围按行求和的前缀和
    lum_prefix: Vec<f64>,
    lum_xa: i32,
    lum_xb: i32,
}

#[derive(Clone, Copy)]
struct Cand {
    score: f32,
    char_idx: usize,
    sf: f32,
    cx: i32,
    cy: i32,
}

struct Refined {
    score: f32,
    char_idx: usize,
    s: usize,
    cx: i32,
    cy: i32,
}

impl Detector {
    pub fn new(min_score: f32) -> Detector {
        Detector {
            min_score,
            chars: &templates().chars,
            canvases: HashMap::new(),
            banks: HashMap::new(),
            verified: None,
            arrow_kernel: None,
            lum_prefix: Vec::new(),
            lum_xa: 0,
            lum_xb: 0,
        }
    }

    /// 预建常用模板（可在启动线程里调用，避免第一次识别卡顿）。H：画面高度。
    pub fn warmup(&mut self, h: i32) {
        let hf = h as f32;
        for scales in [KBM_SCALES, PAD_SCALES] {
            for sf in scales {
                let s = (sf * hf).round() as usize;
                if s >= 40 {
                    self.bank(s);
                }
            }
        }
    }

    fn canvas(&mut self, ci: usize, s: usize) -> Rc<CanvasEntry> {
        let key = (ci, s);
        if let Some(c) = self.canvases.get(&key) {
            return c.clone();
        }
        let entry = Rc::new(CanvasEntry::new(&self.chars[ci], s));
        self.canvases.insert(key, entry.clone());
        entry
    }

    fn bank(&mut self, s: usize) -> Rc<Bank> {
        if let Some(b) = self.banks.get(&s) {
            return b.clone();
        }
        let bank = Rc::new(build_bank(self.chars, &mut self.canvases, s));
        // 防止缓存无限增长
        if self.banks.len() > 12 {
            self.banks.clear();
        }
        self.banks.insert(s, bank.clone());
        bank
    }

    // ---------- 亮度 / 活跃行 ----------
    fn build_banner_lum(&mut self, frame: &Frame, w: i32, h: i32) {
        let xa_f = w as f32 + BANNER_X.0 * h as f32;
        let xb_f = w as f32 + BANNER_X.1 * h as f32;
        let xa = (xa_f.round() as i32).max(0).min(w);
        let xb = (xb_f.round() as i32).max(0).min(w);
        self.lum_xa = xa;
        self.lum_xb = xb;
        let hh = (frame.sh.min(h)).max(0) as usize;
        self.lum_prefix.clear();
        self.lum_prefix.resize(hh + 1, 0.0);
        if xb <= xa || hh == 0 {
            return;
        }
        // 若条带未覆盖整个 x 范围就按可见部分算（正常 0.30H 窄条总是覆盖 0.27H 内）
        let vis_x0 = frame.vis_x0().max(xa);
        let vis_x1 = frame.vis_x1().min(xb);
        if vis_x1 <= vis_x0 {
            return;
        }
        let stride = frame.stride();
        let data = frame.bgra;
        let mut acc = 0f64;
        let span = (xb - xa) as f64; // 用理论宽度保持与 cv2.mean 一致
        for y in 0..hh {
            let row_base = y * stride;
            let mut s = 0f64;
            for x in vis_x0..vis_x1 {
                let i = row_base + ((x - frame.x0) as usize) * 4;
                let b = data[i] as f64;
                let g = data[i + 1] as f64;
                let r = data[i + 2] as f64;
                s += 0.114 * b + 0.587 * g + 0.299 * r;
            }
            // 平均到整个 x 范围（若可见范围==理论范围，即 s / span）
            acc += s / span;
            self.lum_prefix[y + 1] = acc;
        }
    }

    fn band_lum(&self, y0_f: f32, y1_f: f32, h: i32) -> f32 {
        let ya = (y0_f.round() as i32).max(0).min(h);
        let yb = (y1_f.round() as i32).max(0).min(h);
        if yb <= ya || self.lum_xb <= self.lum_xa {
            return 0.0;
        }
        let (ya_u, yb_u) = (ya as usize, yb as usize);
        if yb_u >= self.lum_prefix.len() {
            return 0.0;
        }
        let sum = self.lum_prefix[yb_u] - self.lum_prefix[ya_u];
        (sum / (yb - ya) as f64) as f32
    }

    fn banner_score(&self, h: i32, y: f32) -> f32 {
        let hf = h as f32;
        let a = self.band_lum(y - BANNER_A_DY * hf, y + BANNER_A_DY * hf, h);
        let u = self.band_lum(y - BANNER_REF_DY.1 * hf, y - BANNER_REF_DY.0 * hf, h);
        let d = self.band_lum(y + BANNER_REF_DY.0 * hf, y + BANNER_REF_DY.1 * hf, h);
        a - 0.5 * (u + d)
    }

    fn row_metrics(&self, frame: &Frame, h: i32, w: i32, layout: Layout, y0_px: Option<f32>) -> Vec<RowMetric> {
        let hf = h as f32;
        let wf = w as f32;
        let norm = (hf / 1080.0) * (hf / 1080.0);
        let (row_y0, row_dy) = match layout {
            Layout::Kbm => (KBM_ROW_Y0, KBM_ROW_DY),
            Layout::Pad => (PAD_ROW_Y0, PAD_ROW_DY),
        };
        let y0 = y0_px.unwrap_or(row_y0 * hf);
        let dy_px = row_dy * hf;
        let mut rows = Vec::with_capacity(ROW_COUNT);
        let nx0 = (wf + NAME_BOX.0 * hf).round() as i32;
        let nx1 = (wf + NAME_BOX.1 * hf).round() as i32;
        let bcx = wf + BADGE_BOX.0 * hf;
        let bh = BADGE_BOX.1 * hf;
        let bv = BADGE_BOX.2 * hf;
        let bx0_ = (bcx - bh).round() as i32;
        let bx1_ = (bcx + bh).round() as i32;

        for i in 0..ROW_COUNT {
            let y = y0 + dy_px * i as f32;
            // 名字区白像素
            let ny0 = (y + NAME_BOX.2 * hf).round() as i32;
            let ny1 = (y + NAME_BOX.3 * hf).round() as i32;
            let nw = white_count(frame, nx0, ny0, nx1, ny1, 190, 45);
            // 编号牌白像素
            let by0 = (y - bv).round() as i32;
            let by1 = (y + bv).round() as i32;
            let bw = white_count(frame, bx0_, by0, bx1_, by1, 190, 40);
            let m = RowMetric {
                y,
                name_white: nw as f32 / norm,
                badge_white: bw as f32 / norm,
                banner_diff: 0.0,
                active_score: 0.0,
            };
            rows.push(m);
        }
        rows
    }

    fn pick_active(rows: &mut [RowMetric], layout: Layout) -> Option<usize> {
        if layout == Layout::Pad {
            let mut best: i32 = -1;
            let mut second: i32 = -1;
            let mut bs = f32::NEG_INFINITY;
            let mut ss = f32::NEG_INFINITY;
            for (i, r) in rows.iter_mut().enumerate() {
                let s = r.banner_diff;
                r.active_score = s;
                if s > bs {
                    second = best;
                    ss = bs;
                    best = i as i32;
                    bs = s;
                } else if s > ss {
                    second = i as i32;
                    ss = s;
                }
            }
            let _ = second;
            if best >= 0 && bs >= PAD_MIN_SCORE && bs - ss >= PAD_MIN_MARGIN {
                return Some(best as usize);
            }
            return None;
        }
        let mut best: i32 = -1;
        let mut second: i32 = -1;
        let mut best_score = f32::NEG_INFINITY;
        let mut second_score = f32::NEG_INFINITY;
        for (i, r) in rows.iter_mut().enumerate() {
            let s = r.name_white - 2.0 * r.badge_white;
            r.active_score = s;
            if s > best_score {
                second = best;
                second_score = best_score;
                best = i as i32;
                best_score = s;
            } else if s > second_score {
                second = i as i32;
                second_score = s;
            }
        }
        let _ = second;
        if best >= 0 && best_score >= ACTIVE_MIN_SCORE && best_score - second_score >= ACTIVE_MIN_MARGIN {
            return Some(best as usize);
        }
        None
    }

    fn eval_kbm(&self, frame: &Frame, h: i32, w: i32) -> (Vec<RowMetric>, Option<usize>) {
        let hf = h as f32;
        let wf = w as f32;
        let norm = (hf / 1080.0) * (hf / 1080.0);
        let dy = KBM_ROW_DY * hf;
        let start = KBM_Y0_SCAN.0 * hf;
        let end = KBM_Y0_SCAN.1 * hf;
        let step = (KBM_Y0_SCAN.2 * hf).max(1.0);
        let nx0 = (wf + NAME_BOX.0 * hf).round() as i32;
        let nx1 = (wf + NAME_BOX.1 * hf).round() as i32;
        let bcx = wf + BADGE_BOX.0 * hf;
        let bh = BADGE_BOX.1 * hf;
        let bv = BADGE_BOX.2 * hf;
        let bx0_ = (bcx - bh).round() as i32;
        let bx1_ = (bcx + bh).round() as i32;

        let mut best_key = (0i32, f32::NEG_INFINITY);
        let mut best_y0 = 0f32;
        let mut best_active: Option<usize> = None;
        let phases = ((end - start) / step).floor() as i32;
        for k in 0..=phases {
            let y0 = start + k as f32 * step;
            let mut badges = [0f32; ROW_COUNT];
            let mut strong_count = 0i32;
            let mut low_count = 0i32;
            let mut low_idx = 0usize;
            let mut strong_min = f32::INFINITY;
            let mut strong_max = 0f32;
            for i in 0..ROW_COUNT {
                let y = y0 + dy * i as f32;
                let by0 = (y - bv).round() as i32;
                let by1 = (y + bv).round() as i32;
                let b = white_count(frame, bx0_, by0, bx1_, by1, 190, 40) as f32 / norm;
                badges[i] = b;
                if b >= KBM_STRONG_BADGE {
                    strong_count += 1;
                    strong_min = strong_min.min(b);
                    strong_max = strong_max.max(b);
                }
                if b < KBM_ACTIVE_BADGE_MAX {
                    low_count += 1;
                    low_idx = i;
                }
            }
            // 键鼠队伍栏：3 个亮白编号牌 + 1 个被压暗的在场编号牌
            if strong_count != 3 || low_count != 1 || strong_max > 2.0 * strong_min {
                continue;
            }
            let y = y0 + dy * low_idx as f32;
            let ny0 = (y + NAME_BOX.2 * hf).round() as i32;
            let ny1 = (y + NAME_BOX.3 * hf).round() as i32;
            let nw = white_count(frame, nx0, ny0, nx1, ny1, 190, 45) as f32 / norm;
            let active_score = nw - 2.0 * badges[low_idx];
            if active_score < ACTIVE_MIN_SCORE {
                continue;
            }
            let key = (3i32, active_score);
            if key > best_key {
                best_key = key;
                best_y0 = y0;
                best_active = Some(low_idx);
            }
        }
        let Some(active) = best_active else {
            return (self.row_metrics(frame, h, w, Layout::Kbm, None), None);
        };
        let mut rows = self.row_metrics(frame, h, w, Layout::Kbm, Some(best_y0));
        rows[active].active_score = best_key.1;
        (rows, Some(active))
    }

    fn arrow_kernel(&mut self, h: i32) -> ArrowKernel {
        if let Some((hh, k)) = &self.arrow_kernel {
            if *hh == h {
                return k.clone();
            }
        }
        let k = ArrowKernel::for_frame(h);
        self.arrow_kernel = Some((h, k.clone()));
        k
    }

    fn find_pad_arrow(&mut self, frame: &Frame, h: i32, w: i32) -> (f32, i32, i32) {
        let hf = h as f32;
        let wf = w as f32;
        let ak = self.arrow_kernel(h);
        let vx0 = frame.vis_x0().max(0);
        let vx1 = frame.vis_x1().min(w);
        let vy1 = frame.vis_y1().min(h);
        let xa = ((wf + PAD_ARROW_X.0 * hf).round() as i32).max(vx0).min(vx1);
        let xb = ((wf + PAD_ARROW_X.1 * hf).round() as i32).max(vx0).min(vx1);
        let ya = ((PAD_ARROW_Y.0 * hf).round() as i32).max(0).min(vy1);
        let yb = ((PAD_ARROW_Y.1 * hf).round() as i32).max(0).min(vy1);
        if xb - xa < ak.kw || yb - ya < ak.kh {
            return (-1.0, 0, 0);
        }
        let rw = (xb - xa) as usize;
        let rh = (yb - ya) as usize;
        // 白色 mask 的行前缀和（min(B,G,R)>185 且 max-min<55，与 detector.py 一致）
        let stride = frame.stride();
        let data = frame.bgra;
        let mut prefix = vec![0i32; rh * (rw + 1)];
        for yy in 0..rh {
            let y = ya + yy as i32;
            let row = y as usize * stride;
            let base = yy * (rw + 1);
            let mut acc = 0i32;
            for xx in 0..rw {
                let x = xa + xx as i32;
                let i = row + ((x - frame.x0) as usize) * 4;
                let b = data[i] as i32;
                let g = data[i + 1] as i32;
                let r = data[i + 2] as i32;
                let mn = b.min(g).min(r);
                let mx = b.max(g).max(r);
                if mn > 185 && (mx - mn) < 55 {
                    acc += 1;
                }
                prefix[base + xx + 1] = acc;
            }
        }
        let half_w = ak.kw / 2;
        let half_h = ak.kh / 2;
        let rx_min = half_w;
        let rx_max = rw as i32 - half_w - 1;
        let ry_min = half_h;
        let ry_max = rh as i32 - half_h - 1;
        let eval = |rx: i32, ry: i32| -> f32 {
            let x0 = rx - half_w;
            let y0 = ry - half_h;
            let mut total = 0i32;
            for rr in 0..ak.kh {
                let base = (y0 + rr) as usize * (rw + 1);
                total += prefix[base + (x0 + ak.kw) as usize] - prefix[base + x0 as usize];
            }
            let mut inside = 0i32;
            for ii in 0..ak.h {
                let base = (y0 + ak.pad + ii) as usize * (rw + 1);
                let xa_ = x0 + ak.pad + ak.row_xl[ii as usize];
                let xb_ = x0 + ak.pad + ak.w;
                inside += prefix[base + xb_ as usize] - prefix[base + xa_ as usize];
            }
            inside as f32 / ak.nin as f32 - (total - inside) as f32 / ak.nout as f32
        };
        // 粗扫步长 2，再在最优位置 ±2 精扫
        let mut best = (f32::NEG_INFINITY, rx_min, ry_min);
        let mut ry = ry_min;
        while ry <= ry_max {
            let mut rx = rx_min;
            while rx <= rx_max {
                let s = eval(rx, ry);
                if s > best.0 {
                    best = (s, rx, ry);
                }
                rx += 2;
            }
            ry += 2;
        }
        if !best.0.is_finite() {
            return (-1.0, 0, 0);
        }
        let bx = best.1;
        let by = best.2;
        let mut refined = (f32::NEG_INFINITY, bx, by);
        for dy in -2..=2 {
            for dx in -2..=2 {
                let rx = (bx + dx).clamp(rx_min, rx_max);
                let ry = (by + dy).clamp(ry_min, ry_max);
                let s = eval(rx, ry);
                if s > refined.0 {
                    refined = (s, rx, ry);
                }
            }
        }
        (refined.0, xa + refined.1, ya + refined.2)
    }

    fn eval_pad(&mut self, frame: &Frame, h: i32, w: i32) -> (Vec<RowMetric>, Option<usize>) {
        let hf = h as f32;
        let (score, _cx, cy) = self.find_pad_arrow(frame, h, w);
        if score < PAD_ARROW_THRESHOLD {
            return (self.row_metrics(frame, h, w, Layout::Pad, None), None);
        }
        let active_y = cy as f32 - PAD_ARROW_ROW_OFFSET * hf;
        let dy = PAD_ROW_DY * hf;
        let start = PAD_Y0_SCAN.0 * hf;
        let q = ((active_y - start) / dy).floor() as i32;
        let active = q.clamp(0, ROW_COUNT as i32 - 1) as usize;
        let y0 = active_y - active as f32 * dy;
        let mut rows = self.row_metrics(frame, h, w, Layout::Pad, Some(y0));
        rows[active].active_score = score * 100.0;
        (rows, Some(active))
    }

    fn select_layout(&mut self, frame: &Frame, h: i32, w: i32) -> (Option<Layout>, Vec<RowMetric>, Option<usize>) {
        let (rows_kb, active_kb) = self.eval_kbm(frame, h, w);
        if active_kb.is_some() {
            return (Some(Layout::Kbm), rows_kb, active_kb);
        }
        let (rows_pd, active_pd) = self.eval_pad(frame, h, w);
        if active_pd.is_some() {
            return (Some(Layout::Pad), rows_pd, active_pd);
        }
        (None, rows_kb, None)
    }

    // ---------- 匹配 ----------
    fn coarse(&mut self, frame: &Frame, row_y: f32, h: i32, w: i32, layout: Layout) -> Vec<Cand> {
        let hf = h as f32;
        let k = hf / 1080.0;
        let (avatar_x, scales) = match layout {
            Layout::Kbm => (KBM_AVATAR_X, KBM_SCALES),
            Layout::Pad => (PAD_AVATAR_X, PAD_SCALES),
        };
        // 偏移网格：与 detector.py 完全一致（1080p 像素偏移，步长 2）
        let (dxs, dys): (Vec<i32>, Vec<i32>) = match layout {
            Layout::Kbm => ((-12..=12).step_by(2).collect(), (-24..=6).step_by(2).collect()),
            Layout::Pad => ((-14..=16).step_by(2).collect(), (-18..=8).step_by(2).collect()),
        };
        let m = self.chars.len();
        let mut best_score = vec![f32::NEG_INFINITY; m];
        let mut best_geom = vec![(0f32, 0i32, 0i32); m];
        let mut crop = [0f32; COARSE_N * COARSE_N * 3];

        for &sf in scales.iter() {
            let s = (sf * hf).round() as i32;
            if s < 40 {
                continue;
            }
            let bank = self.bank(s as usize);
            for &dx in &dxs {
                for &dy in &dys {
                    let cx = (w as f32 - avatar_x * hf + dx as f32 * k).round() as i32;
                    let cy = (row_y + dy as f32 * k).round() as i32;
                    let x0 = cx - s / 2;
                    let y0 = cy - s / 2;
                    if !frame.contains(x0, y0, s, s) {
                        continue;
                    }
                    crop_resize_to_rgb32(frame, x0, y0, s as usize, &mut crop);
                    for (ci, tpl) in bank.tpls.iter().enumerate() {
                        let Some(t) = tpl else { continue };
                        let sc = coarse_score(&crop, t);
                        if sc > best_score[ci] {
                            best_score[ci] = sc;
                            best_geom[ci] = (sf, cx, cy);
                        }
                    }
                }
            }
        }
        let mut cands: Vec<Cand> = (0..m)
            .filter(|&i| best_score[i].is_finite())
            .map(|i| Cand {
                score: best_score[i],
                char_idx: i,
                sf: best_geom[i].0,
                cx: best_geom[i].1,
                cy: best_geom[i].2,
            })
            .collect();
        cands.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        cands.truncate(COARSE_TOPK);
        cands
    }

    fn refine(&mut self, frame: &Frame, cands: &[Cand], h: i32, w: i32) -> Vec<Refined> {
        let hf = h as f32;
        let k = hf / 1080.0;
        let margin = ((REFINE_MARGIN * k).round() as i32).max(6);
        let mut out = Vec::new();
        for cand in cands {
            let s0 = (cand.sf * hf).round() as i32;
            let mut best: Option<Refined> = None;
            for &ds in REFINE_DS.iter() {
                let s = s0 + (ds as f32 * k).round() as i32;
                if s < 40 || s >= h.min(w) {
                    continue;
                }
                let su = s as usize;
                let entry = self.canvas(cand.char_idx, su);
                let win_w = s + 2 * margin;
                let win_h = s + 2 * margin;
                let wx0 = cand.cx - s / 2 - margin;
                let wy0 = cand.cy - s / 2 - margin;
                if let Some((score, ox, oy)) = match_window(frame, &entry.dense, &entry.sparse, wx0, wy0, win_w, win_h) {
                    let first = best.as_ref().map_or(true, |b| score > b.score);
                    if first {
                        best = Some(Refined {
                            score,
                            char_idx: cand.char_idx,
                            s: su,
                            cx: wx0 + ox + s / 2,
                            cy: wy0 + oy + s / 2,
                        });
                    }
                }
            }
            if let Some(b) = best {
                out.push(b);
            }
        }
        out.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        out
    }

    fn verify_window(&mut self, frame: &Frame, char_idx: usize, s: usize, cx: i32, cy: i32, h: i32, w: i32) -> Option<(f32, i32, i32)> {
        let margin = ((REFINE_MARGIN * (h as f32 / 1080.0)).round() as i32).max(6);
        let si = s as i32;
        let win_w = si + 2 * margin;
        let win_h = si + 2 * margin;
        let wx0 = cx - si / 2 - margin;
        let wy0 = cy - si / 2 - margin;
        // 只要求窗口在帧宽高内，且落在可见条带内
        if wx0 < 0 || wy0 < 0 || wx0 + win_w > w || wy0 + win_h > h {
            return None;
        }
        if !frame.contains(wx0, wy0, win_w, win_h) {
            return None;
        }
        let entry = self.canvas(char_idx, s);
        let (score, ox, oy) = match_window(frame, &entry.dense, &entry.sparse, wx0, wy0, win_w, win_h)?;
        if score >= self.min_score - VERIFY_TOLERANCE {
            Some((score, wx0 + ox + si / 2, wy0 + oy + si / 2))
        } else {
            None
        }
    }

    // ---------- 对外 ----------
    pub fn detect(&mut self, frame: &Frame) -> Detection {
        let h = frame.h;
        let w = frame.w;
        if h < 360 || w < 640 {
            return Detection::default();
        }
        let (layout, rows, active) = self.select_layout(frame, h, w);
        let (Some(layout), Some(active)) = (layout, active) else {
            return Detection { rows, layout: None, ..Default::default() };
        };
        let row_y = rows[active].y;
        let slot = active;

        // 稳态校验
        if let Some(v) = self.verified.clone() {
            if v.layout == layout {
                let same_row = match layout {
                    Layout::Kbm => v.row == active,
                    Layout::Pad => (v.row_y - row_y).abs() <= 0.35 * PAD_ROW_DY * h as f32,
                };
                if same_row {
                    if let Some((score, ncx, ncy)) = self.verify_window(frame, v.char_idx, v.s, v.cx, v.cy, h, w) {
                        let mut nv = v.clone();
                        nv.cx = ncx;
                        nv.cy = ncy;
                        self.verified = Some(nv);
                        let c = &self.chars[v.char_idx];
                        let si = v.s as i32;
                        return Detection {
                            element: Some(c.element),
                            name: Some(c.name.clone()),
                            score,
                            row: Some(slot),
                            active_row: Some(slot),
                            rows,
                            layout: Some(layout),
                            box_xywh: Some((ncx - si / 2, ncy - si / 2, ncx + si / 2, ncy + si / 2)),
                            via_mem: false,
                            weapon: None,
                        };
                    }
                    self.verified = None;
                }
            }
        }

        // 切人 / 切布局 / 首次：完整搜索
        let cands = self.coarse(frame, row_y, h, w, layout);
        let refined = self.refine(frame, &cands, h, w);
        if let Some(top) = refined.first() {
            if top.score >= self.min_score {
                self.verified = Some(Verified {
                    row: active,
                    row_y,
                    char_idx: top.char_idx,
                    s: top.s,
                    cx: top.cx,
                    cy: top.cy,
                    layout,
                });
                let c = &self.chars[top.char_idx];
                let si = top.s as i32;
                return Detection {
                    element: Some(c.element),
                    name: Some(c.name.clone()),
                    score: top.score,
                    row: Some(slot),
                    active_row: Some(slot),
                    rows,
                    layout: Some(layout),
                    box_xywh: Some((top.cx - si / 2, top.cy - si / 2, top.cx + si / 2, top.cy + si / 2)),
                    via_mem: false,
                    weapon: None,
                };
            }
            return Detection {
                score: top.score,
                active_row: Some(slot),
                row: Some(slot),
                rows,
                layout: Some(layout),
                ..Default::default()
            };
        }
        Detection {
            active_row: Some(slot),
            row: Some(slot),
            rows,
            layout: Some(layout),
            ..Default::default()
        }
    }
}

/// 统计区块内「亮白」像素数：min(B,G,R) > 190 且 max-min < tol_max（编号牌 tol=40，名字 tol=45）。
fn white_count(frame: &Frame, x0: i32, y0: i32, x1: i32, y1: i32, min_thr: i32, tol: i32) -> i32 {
    let vx0 = frame.vis_x0().max(0);
    let vx1 = frame.vis_x1().min(frame.w);
    let vy0 = 0.max(0);
    let vy1 = frame.vis_y1().min(frame.h);
    let xa = x0.max(vx0).min(vx1);
    let xb = x1.max(vx0).min(vx1);
    let ya = y0.max(vy0).min(vy1);
    let yb = y1.max(vy0).min(vy1);
    if xb <= xa || yb <= ya {
        return 0;
    }
    let stride = frame.stride();
    let data = frame.bgra;
    let mut n = 0i32;
    for y in ya..yb {
        let row = (y as usize) * stride;
        for x in xa..xb {
            let i = row + ((x - frame.x0) as usize) * 4;
            let b = data[i] as i32;
            let g = data[i + 1] as i32;
            let r = data[i + 2] as i32;
            let mn = b.min(g).min(r);
            let mx = b.max(g).max(r);
            if mn > min_thr && (mx - mn) < tol {
                n += 1;
            }
        }
    }
    n
}