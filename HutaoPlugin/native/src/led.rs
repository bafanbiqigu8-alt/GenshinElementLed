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

    fn color_of(&self, elem: u8) -> [u8; 3] {
        if elem == crate::templates::ELEM_TRAVELER {
            self.settings.colors[self.settings.traveler_element.min(6) as usize]
        } else {
            self.settings.colors[(elem as usize).min(8)]
        }
    }

    fn compute_target(&mut self, now: u64, det: Option<&Detection>, in_game: bool) -> [u8; 3] {
        let hold_ms = (self.settings.unknown_hold_s * 1000.0) as u64;
        let grace_ms = (self.settings.no_game_grace_s * 1000.0) as u64;
        if in_game {
            if let Some(d) = det {
                if let Some(e) = d.element {
                    return self.color_of(e);
                }
                if d.active_row.is_some() {
                    // 人在场、但认不出角色（旅行者/新角色/头像被遮挡）
                    if let Some(le) = self.last_element {
                        if now.saturating_sub(self.last_seen_ms) <= hold_ms {
                            return self.color_of(le);
                        }
                    }
                    return self.settings.colors[7]; // unknown
                }
            }
            // 看不到队伍栏（菜单/对话/过场/加载）：保持上次元素色
            if let Some(le) = self.last_element {
                return self.color_of(le);
            }
            return self.settings.colors[8];
        }
        // 没有游戏帧：宽限期后熄灯
        if let Some(since) = self.no_game_since {
            if now.saturating_sub(since) > grace_ms {
                self.last_element = None;
                return self.settings.colors[8];
            }
        }
        if let Some(le) = self.last_element {
            return self.color_of(le);
        }
        self.settings.colors[8]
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
                        format!(
                            "{}·按ini",
                            crate::templates::ELEMENT_CN[self.settings.traveler_element.min(6) as usize]
                        )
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
        let target = self.compute_target(now, det, in_game);
        if target != self.target {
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