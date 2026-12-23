//! 灯控状态机（移植自 main.py 的 App._compute_target / write_led / 渐变逻辑）。
//! 时间单位统一为毫秒（GetTickCount64）。

use crate::detector::Detection;
use crate::hid::DualsenseHid;
use crate::settings::Settings;

pub struct LedController {
    pub settings: Settings,
    led: DualsenseHid,
    last_element: Option<u8>,
    last_seen_ms: u64,
    no_game_since: Option<u64>,
    target: [u8; 3],
    current: [u8; 3],
    trans: Option<([u8; 3], [u8; 3], u64)>, // from, to, start_ms
    need_force: bool,
    led_retry_at: u64,
    led_ok: bool,
    warn_at: u64,
    warned_once: bool,
}

fn lerp(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    let mut out = [0u8; 3];
    for i in 0..3 {
        let v = a[i] as f32 + (b[i] as f32 - a[i] as f32) * t;
        out[i] = v.round().clamp(0.0, 255.0) as u8;
    }
    out
}

/// 旅行者七色渐变：按 火→水→风→雷→草→冰→岩 的顺序，在 7 个元素色之间循环平滑过渡。
/// 周期 6 秒；颜色每 30ms 量化一次（约 33 次/秒写 HID，足够顺滑又不刷爆手柄）。
pub fn traveler_gradient_color(colors: &[[u8; 3]; 9], now: u64) -> [u8; 3] {
    const PERIOD_MS: u64 = 6000;
    const STEP_MS: u64 = 30;
    let n = 7usize;
    let t_ms = (now / STEP_MS) * STEP_MS;
    let phase = (t_ms % PERIOD_MS) as f32 / PERIOD_MS as f32;
    let pos = phase * n as f32;
    let i = (pos.floor() as usize) % n;
    let frac = pos - pos.floor();
    let t = frac * frac * (3.0 - 2.0 * frac); // smoothstep：纯色处稍作停留、过渡更柔和
    lerp(colors[i], colors[(i + 1) % n], t)
}

impl LedController {
    pub fn new(settings: Settings) -> LedController {
        let off = settings.colors[8];
        let brightness = crate::hid::brightness_code(&settings.brightness);
        LedController {
            settings,
            led: DualsenseHid::new(brightness),
            last_element: None,
            last_seen_ms: 0,
            no_game_since: None,
            target: off,
            current: off,
            trans: None,
            need_force: true,
            led_retry_at: 0,
            led_ok: false,
            warn_at: 0,
            warned_once: false,
        }
    }

    fn color_of(&self, elem: u8, now: u64) -> [u8; 3] {
        if elem == crate::templates::ELEM_TRAVELER {
            match self.settings.traveler_color {
                crate::settings::TRAVELER_COLOR_WHITE => [255, 255, 255],
                crate::settings::TRAVELER_COLOR_GRADIENT => traveler_gradient_color(&self.settings.colors, now),
                _ => self.settings.colors[self.settings.traveler_element.min(6) as usize],
            }
        } else {
            self.settings.colors[(elem as usize).min(8)]
        }
    }

    fn traveler_animated(&self, elem: u8) -> bool {
        elem == crate::templates::ELEM_TRAVELER
            && self.settings.traveler_color == crate::settings::TRAVELER_COLOR_GRADIENT
    }

    /// 返回 (目标颜色, 是否动态色)。动态色（旅行者七色渐变）每帧自己变，不走 fade 过渡。
    fn compute_target(&mut self, now: u64, det: Option<&Detection>, in_game: bool) -> ([u8; 3], bool) {
        let hold_ms = (self.settings.unknown_hold_s * 1000.0) as u64;
        let grace_ms = (self.settings.no_game_grace_s * 1000.0) as u64;
        if in_game {
            if let Some(d) = det {
                if let Some(e) = d.element {
                    return (self.color_of(e, now), self.traveler_animated(e));
                }
                if d.active_row.is_some() {
                    // 人在场、但认不出角色（旅行者/新角色/头像被遮挡）
                    if let Some(le) = self.last_element {
                        if now.saturating_sub(self.last_seen_ms) <= hold_ms {
                            return (self.color_of(le, now), self.traveler_animated(le));
                        }
                    }
                    return (self.settings.colors[7], false); // unknown
                }
            }
            // 看不到队伍栏（菜单/对话/过场/加载）：保持上次元素色
            if let Some(le) = self.last_element {
                return (self.color_of(le, now), self.traveler_animated(le));
            }
            return (self.settings.colors[8], false);
        }
        // 没有游戏帧：宽限期后熄灯
        if let Some(since) = self.no_game_since {
            if now.saturating_sub(since) > grace_ms {
                self.last_element = None;
                return (self.settings.colors[8], false);
            }
        }
        if let Some(le) = self.last_element {
            return (self.color_of(le, now), self.traveler_animated(le));
        }
        (self.settings.colors[8], false)
    }

    fn write_led(&mut self, now: u64, color: [u8; 3]) {
        if color == self.current && !self.need_force && self.led.connected() {
            return;
        }
        if !self.led.connected() && now < self.led_retry_at {
            self.current = color;
            return;
        }
        let force = self.need_force || color != self.current;
        match self.led.set_color(color, force) {
            Ok(_wrote) => {
                self.need_force = false;
                self.current = color;
                if !self.led_ok {
                    self.led_ok = true;
                    self.warned_once = false;
                    let conn = self.led.conn().map(|c| c.as_str()).unwrap_or("?");
                    crate::log_line(&format!("DualSense 灯条已连接（{}）", conn));
                }
            }
            Err(e) => {
                self.current = color;
                self.need_force = true;
                self.led_ok = false;
                self.led_retry_at = now.saturating_add(3000);
                if now.saturating_sub(self.warn_at) > 20_000 || !self.warned_once {
                    self.warn_at = now;
                    self.warned_once = true;
                    crate::log_line(&format!("DualSense 不可用：{}（每 3 秒自动重试）", e));
                }
            }
        }
    }

    /// 每次识别（或抓帧失败）后调用。det 为 None 表示这一轮没有可用帧（in_game 应为 false）。
    pub fn update(&mut self, now: u64, det: Option<&Detection>, in_game: bool) {
        if in_game {
            self.no_game_since = None;
        } else if self.no_game_since.is_none() {
            self.no_game_since = Some(now);
        }
        if let Some(d) = det {
            if let Some(e) = d.element {
                if self.last_element != Some(e) {
                    let name = d.name.as_deref().unwrap_or("?");
                    let cn: String = if e == crate::templates::ELEM_TRAVELER {
                        match self.settings.traveler_color {
                            crate::settings::TRAVELER_COLOR_WHITE => "白".to_string(),
                            crate::settings::TRAVELER_COLOR_GRADIENT => "七色渐变".to_string(),
                            _ => format!(
                                "{}·按ini",
                                crate::templates::ELEMENT_CN[self.settings.traveler_element.min(6) as usize]
                            ),
                        }
                    } else {
                        d.element_cn().to_string()
                    };
                    crate::log_line(&format!(
                        "当前角色: {}（{}） 置信度 {:.3} {}",
                        name,
                        cn,
                        d.score,
                        if d.via_mem {
                            "内存直读".to_string()
                        } else {
                            format!(
                                "第{}行 [{}]",
                                d.active_row.map(|r| r + 1).unwrap_or(0),
                                d.layout.map(|l| l.cn()).unwrap_or("-")
                            )
                        }
                    ));
                }
                self.last_element = Some(e);
                self.last_seen_ms = now;
            }
        }
        let (target, animated) = self.compute_target(now, det, in_game);
        if animated {
            // 动态色（旅行者七色渐变）：每帧由时间直接算出，不经过 fade 过渡
            self.target = target;
            self.trans = None;
        } else if target != self.target {
            self.target = target;
            if self.settings.fade_ms > 0.0 && self.current != target {
                self.trans = Some((self.current, target, now));
            } else {
                self.trans = None;
            }
        }
        let mut color = self.target;
        if let Some((from, to, start)) = self.trans {
            let t = (now.saturating_sub(start)) as f32 / self.settings.fade_ms.max(1.0);
            if t >= 1.0 {
                self.trans = None;
                color = self.target;
            } else {
                color = lerp(from, to, t);
            }
        }
        self.write_led(now, color);
    }

    pub fn current(&self) -> [u8; 3] {
        self.current
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::DEFAULT_COLORS;

    #[test]
    fn traveler_gradient_cycles_through_element_colors() {
        // t=0 从火色开始；一个周期（6000ms）后回到火色
        assert_eq!(traveler_gradient_color(&DEFAULT_COLORS, 0), DEFAULT_COLORS[0]);
        assert_eq!(traveler_gradient_color(&DEFAULT_COLORS, 6000), DEFAULT_COLORS[0]);
        // 采样整个周期：颜色连续变化（不是单一静态色），且都不是 7 个纯色本身（说明确实在混合过渡）
        let mut samples = std::collections::BTreeSet::new();
        let mut pure = 0usize;
        for t in (0..6000u64).step_by(30) {
            let c = traveler_gradient_color(&DEFAULT_COLORS, t);
            samples.insert(c);
            if DEFAULT_COLORS[..7].contains(&c) {
                pure += 1;
            }
        }
        assert!(samples.len() > 60, "gradient should change over time, got {} colors", samples.len());
        assert!(pure <= 20, "most samples should be blends, pure={}", pure);
    }

    #[test]
    fn traveler_color_of_modes() {
        // color_of 不依赖 HID 设备，可直接构造一个临时 LedController 验证三分支
        use crate::settings::*;
        let mut st = Settings {
            enabled: true,
            fade_ms: 250.0,
            min_score: 0.8,
            unknown_hold_s: 1.5,
            no_game_grace_s: 4.0,
            brightness: "high".to_string(),
            traveler_element: 2,
            traveler_color: TRAVELER_COLOR_WHITE,
            detect_interval_ms: 8,
            mem_read: true,
            colors: DEFAULT_COLORS,
            restore: [0, 0, 255],
            path: std::path::PathBuf::from("nonexistent_test.ini"),
        };
        let led = LedController::new(st.clone());
        assert_eq!(led.color_of(crate::templates::ELEM_TRAVELER, 0), [255, 255, 255]);

        st.traveler_color = TRAVELER_COLOR_ELEMENT;
        let led = LedController::new(st.clone());
        assert_eq!(led.color_of(crate::templates::ELEM_TRAVELER, 0), DEFAULT_COLORS[2]);

        st.traveler_color = TRAVELER_COLOR_GRADIENT;
        let led = LedController::new(st);
        assert_eq!(
            led.color_of(crate::templates::ELEM_TRAVELER, 0),
            traveler_gradient_color(&DEFAULT_COLORS, 0)
        );
    }
}