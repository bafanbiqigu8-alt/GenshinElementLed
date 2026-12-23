//! 7.3 内存直读当前操控角色 avatarId（**纯读取**，不调用任何游戏代码，不写游戏内存）。
//!
//! 链路来自对 xLua 桥接函数 `GetLocalAvatarConfigId`（方法 id 0xfff0b9d7）的静态反查，
//! 见 docs/avatarid_memory_probe_notes.md 的 v65–v71 小节。全部用 ReadProcessMemory 做
//! 带边界的安全读，失败一律返回 None（调用方回退 HUD 识别）。
//!
//! ```text
//!  base = GetModuleHandleW(NULL)                  （exe 模块基址，重启后可能变）
//!  p1   = [base + 0x56ED890]                      → 0x5FE0090（il2cpp 全局数据区）
//!  obj  = [p1 + 0x5AD0]                           → IGCKGGHDHKB 实例
//!  key  = u32 [obj + 0x230]                       当前操控角色在字典里的 key
//!  dict = [obj + 0x170]                           { buckets@+0x18, entries@+0x20, comparer@+0x28 }
//!  bucket_idx = (key & 0x7FFFFFFF) % u32[buckets + 0x18]
//!  entry 24 字节：hash@0, next@4, key@8, value@0x10（数组从 entries+0x20 起，下标 = bucket-1 起步链式）
//!  value.klass == [base + 0x5715090]              （ABNINHDJNFG 实例）
//!  avatarId = u32 [value + 0x494]
//! ```

use std::ffi::c_void;

use crate::avatar_table::AVATAR_TABLE;
use crate::detector::Detection;

type HANDLE = isize;

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> HANDLE;
    fn ReadProcessMemory(
        process: HANDLE,
        base: *const c_void,
        buf: *mut c_void,
        size: usize,
        read: *mut usize,
    ) -> i32;
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
}

/// exe 静态槽位（RVA，相对模块基址）
const RVA_ROOT_SLOT: u64 = 0x56ED890; // [slot] → p1 = 0x5FE0090
const RVA_KLASS_SLOT: u64 = 0x5715090; // [slot] → ABNINHDJNFG 的 klass 指针

const OBJ_DICT_OFF: u64 = 0x170;
const OBJ_KEY_OFF: u64 = 0x230;
const DICT_BUCKETS_OFF: u64 = 0x18;
const DICT_ENTRIES_OFF: u64 = 0x20;
const DICT_COMPARER_OFF: u64 = 0x28;
const VALUE_ID_OFF: u64 = 0x494;

const AVATAR_ID_MIN: u32 = 10_000_000;
/// 上限放到 10000999：剧情/活动里临时加入队伍的「试玩角色」用的是 100009xx 段的 id
/// （如 10000903 = 伊涅芙试玩版，见 data/trial_avatars.json）。
const AVATAR_ID_MAX: u32 = 10_000_999;

#[inline]
fn rpm(addr: u64, buf: &mut [u8]) -> bool {
    if addr < 0x1_0000 {
        return false;
    }
    let mut got: usize = 0;
    unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            addr as *const c_void,
            buf.as_mut_ptr() as *mut c_void,
            buf.len(),
            &mut got,
        ) != 0
            && got == buf.len()
    }
}

#[inline]
fn r64(addr: u64) -> Option<u64> {
    let mut b = [0u8; 8];
    if rpm(addr, &mut b) {
        Some(u64::from_le_bytes(b))
    } else {
        None
    }
}

#[inline]
fn r32(addr: u64) -> Option<u32> {
    let mut b = [0u8; 4];
    if rpm(addr, &mut b) {
        Some(u32::from_le_bytes(b))
    } else {
        None
    }
}

fn module_base() -> Option<u64> {
    let h = unsafe { GetModuleHandleW(std::ptr::null()) };
    if h.is_null() {
        None
    } else {
        Some(h as u64)
    }
}

/// 复刻 `GetLocalAvatarConfigId` 的字典查找，返回 [value+0x494]（= avatarId）。
/// 任何一环校验失败（指针为空、klass 不符、值域不符）都返回 None。
pub fn read_current_avatar_id() -> Option<u32> {
    let base = module_base()?;
    let p1 = r64(base.wrapping_add(RVA_ROOT_SLOT))?;
    if p1 == 0 {
        return None;
    }
    let obj = r64(p1.wrapping_add(0x5AD0))?;
    if obj == 0 {
        return None;
    }
    let key = r32(obj.wrapping_add(OBJ_KEY_OFF))?;
    let dict = r64(obj.wrapping_add(OBJ_DICT_OFF))?;
    if dict == 0 {
        return None;
    }
    let buckets = r64(dict.wrapping_add(DICT_BUCKETS_OFF))?;
    let entries = r64(dict.wrapping_add(DICT_ENTRIES_OFF))?;
    let comparer = r64(dict.wrapping_add(DICT_COMPARER_OFF))?;
    // comparer 非空走的是虚函数比较分支（非 int 默认比较器），不模拟，直接放弃
    if buckets == 0 || entries == 0 || comparer != 0 {
        return None;
    }
    let bucket_cnt = r32(buckets.wrapping_add(0x18))?;
    let ent_cnt = r32(entries.wrapping_add(0x18))?;
    if bucket_cnt == 0 || ent_cnt == 0 {
        return None;
    }
    let hash = key & 0x7FFF_FFFF;
    let bi = (hash % bucket_cnt) as u64;
    let first = r32(buckets.wrapping_add(0x20 + bi * 4))?;
    let mut idx: i64 = first as i32 as i64 - 1;
    let mut found: i64 = -1;
    let mut guard = 0;
    while idx >= 0 && (idx as u64) < ent_cnt as u64 && guard < 64 {
        guard += 1;
        let e = entries.wrapping_add(0x20 + (idx as u64) * 24);
        let h = r32(e)?;
        if h == hash && r32(e.wrapping_add(8))? == key {
            found = idx;
            break;
        }
        idx = r32(e.wrapping_add(4))? as i32 as i64;
    }
    if found < 0 {
        return None;
    }
    let e = entries.wrapping_add(0x20 + (found as u64) * 24);
    let value = r64(e.wrapping_add(0x10))?;
    if value == 0 {
        return None;
    }
    let klass = r64(value)?;
    let expected = r64(base.wrapping_add(RVA_KLASS_SLOT))?;
    if expected == 0 || klass != expected {
        return None;
    }
    let id = r32(value.wrapping_add(VALUE_ID_OFF))?;
    if (AVATAR_ID_MIN..=AVATAR_ID_MAX).contains(&id) {
        Some(id)
    } else {
        None
    }
}

/// avatarId → (名字, 元素索引)：0..6 = 火水风雷草冰岩，9 = 旅行者（灯色按 ini 的 traveler_element）。
pub fn lookup_avatar(id: u32) -> Option<(&'static str, u8)> {
    AVATAR_TABLE
        .binary_search_by_key(&id, |x| x.0)
        .ok()
        .map(|i| (AVATAR_TABLE[i].1, AVATAR_TABLE[i].2))
}

/// avatarId → 武器索引（0=单手剑 1=双手剑 2=长柄武器 3=法器 4=弓 255=未知）
pub fn lookup_weapon(id: u32) -> Option<u8> {
    AVATAR_TABLE
        .binary_search_by_key(&id, |x| x.0)
        .ok()
        .map(|i| AVATAR_TABLE[i].3)
}

/// HUD 回退路径：按角色名反查武器类型（名字带「·试用」后缀时先剥掉）
pub fn lookup_weapon_by_name(name: &str) -> Option<u8> {
    let base = name.strip_suffix("·试用").unwrap_or(name);
    AVATAR_TABLE.iter().find(|r| r.1 == base).map(|r| r.3)
}

/// 供灯控用的 Detection：内存路径成功 → 直接给元素；表里没这个 id → 只给 active_row（按"在场但认不出"处理）。
pub fn current_detection() -> Option<Detection> {
    let id = read_current_avatar_id()?;
    match lookup_avatar(id) {
        Some((name, elem)) => Some(Detection {
            element: Some(elem),
            weapon: lookup_weapon(id),
            name: Some(name.to_string()),
            score: 1.0,
            via_mem: true,
            ..Default::default()
        }),
        None => Some(Detection {
            name: Some(format!("avatarId {}", id)),
            score: 1.0,
            active_row: Some(0),
            via_mem: true,
            ..Default::default()
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trial_avatar_maps_to_base_element() {
        // 10000903 = 伊涅芙试玩版（剧情临时第五人），元素雷 = 3
        assert_eq!(lookup_avatar(10000903), Some(("伊涅芙·试用", 3)));
        assert_eq!(lookup_avatar(10000030), Some(("钟离", 6)));
        assert!(lookup_avatar(10000001).is_none());
        assert!((AVATAR_ID_MIN..=AVATAR_ID_MAX).contains(&10000903));
    }

    #[test]
    fn weapon_lookup_by_id_and_name() {
        use crate::templates::*;
        // 夜兰 10000060 弓、钟离 10000030 长柄、那维莱特 10000087 法器、迪卢克 10000016 双手剑、琴 10000003 单手剑
        assert_eq!(lookup_weapon(10000060), Some(WEAPON_BOW));
        assert_eq!(lookup_weapon(10000030), Some(WEAPON_POLEARM));
        assert_eq!(lookup_weapon(10000087), Some(WEAPON_CATALYST));
        assert_eq!(lookup_weapon(10000016), Some(WEAPON_CLAYMORE));
        assert_eq!(lookup_weapon(10000003), Some(WEAPON_SWORD));
        // 试玩角色继承本体武器（伊涅芙·试用 = 长柄）
        assert_eq!(lookup_weapon(10000903), Some(WEAPON_POLEARM));
        // 旅行者（空/荧及试玩段）都是单手剑
        assert_eq!(lookup_weapon(10000005), Some(WEAPON_SWORD));
        assert_eq!(lookup_weapon(10000007), Some(WEAPON_SWORD));
        assert_eq!(lookup_weapon(10000998), Some(WEAPON_SWORD));
        assert_eq!(lookup_weapon(10000001), None);
        // HUD 名字反查（带/不带「·试用」后缀）
        assert_eq!(lookup_weapon_by_name("甘雨"), Some(WEAPON_BOW));
        assert_eq!(lookup_weapon_by_name("胡桃·试用"), Some(WEAPON_POLEARM));
        assert_eq!(lookup_weapon_by_name("avatarId 10000099"), None);
    }
}