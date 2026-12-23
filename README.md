# GenshinElementLed · 原神 DualSense 元素灯效

让 DualSense 手柄灯条跟随《原神》**当前出战角色**的元素变色——切人即换色，认不出时保持上一个颜色、不乱跳；v1.2.0 起弓箭角色还会按武器类型写入**自适应扳机**效果（R2 拉弓蓄力、L2 切瞄准）。

- **当前版本**：v1.2.0（2026-12-23）
- **平台**：Windows 10 / 11 x64
- **已验证游戏版本**：原神 7.3.0（国服 `YuanShen.exe`；国际服 `GenshinImpact.exe` 同理）

> ⚠️ **风险提示**：本工具通过向游戏进程注入一个原生 DLL 工作（在进程内只读内存、抓取自己的游戏窗口画面，不修改任何游戏文件）。这仍属于第三方注入，存在被反作弊判定 / 封号的风险，请自行权衡、风险自担。
> 完全不想注入的话，仓库保留了纯屏幕识别的 Python 旧版（`main.py` / `run.bat`），不碰游戏进程，但功能较少（见下文）。

## 元素色表

| 元素 | 颜色 (RGB) | 元素 | 颜色 (RGB) |
|---|---|---|---|
| 火 pyro | 255, 60, 20 | 草 dendro | 110, 205, 40 |
| 水 hydro | 30, 110, 255 | 冰 cryo | 130, 220, 255 |
| 风 anemo | 0, 220, 170 | 岩 geo | 255, 175, 30 |
| 雷 electro | 160, 70, 255 | 认不出角色（1.5 秒后） | 190, 190, 200 |

没进游戏 / 游戏窗口最小化超过 4 秒：灯灭。

## 两种用法（二选一）

| 方式 | 适用场景 | 入口文件 |
|---|---|---|
| **胡桃插件版** | 已经在用胡桃工具箱（Snap Hutao） | `正式版\胡桃插件版\GenshinElementLed.hutao` |
| **独立版** | 不想装胡桃 | `正式版\独立版\GenshinElementLedLoader.exe`（同目录需带上 `GenshinElementLedHook.dll`） |

两个入口注入的是**同一份** `GenshinElementLedHook.dll`：识别和灯控全部在 DLL 里完成，**不需要再启动任何 Python 程序**。两边都装也不会重复注入（检测到进程里已有同名模块会跳过）。

### 胡桃插件版

1. 以管理员身份打开胡桃工具箱 → 插件页 → 安装本地插件（或把 `.hutao` 拖进插件页）
2. 启动原神（用胡桃的「启动游戏」或自己启动都可以）
3. 进游戏后灯条即随角色变色

### 独立版

1. 双击 `GenshinElementLedLoader.exe`，UAC 点「是」
2. 保持黑窗口开着，正常启动原神
3. 看到 `已向 YuanShen.exe (pid xxxx) 注入 GenshinElementLedHook.dll ...` 即注入成功
   - 注入成功后关掉加载器也不影响本次游戏（DLL 会一直留在进程里直到游戏退出）
   - 重启游戏后需要再次运行加载器；一直挂着加载器则会自动重新注入

命令行：

| 命令 | 作用 |
|---|---|
| `GenshinElementLedLoader.exe` | 常驻监视，原神启动 / 重启后自动注入 |
| `GenshinElementLedLoader.exe --once` | 只检查并注入当前已运行的游戏，然后退出 |
| `GenshinElementLedLoader.exe --help` | 帮助 |

### 纯屏幕识别旧版（不注入，调试 / 回退用）

```
.venv\Scripts\python.exe main.py      （或双击 run.bat）
```

不依赖胡桃、不往游戏里注入任何东西，纯靠截屏 + HUD 头像匹配 + Python 写 HID。没有内存直读、没有试玩角色支持。检测到 DLL 已内置灯控时会自动退让（只读帧、不写手柄），不会打架。

## 工作原理

### 1. 主路径：内存直读当前角色 avatarId（v1.1.0 起）

DLL 在游戏进程内复刻游戏自身的 `GetLocalAvatarConfigId` 字典查找，只读拿到**当前出战角色**的 `avatarId`：

```
base + 0x56ED890  → 根指针
      + 0x5AD0    → 当前玩家对象
      + 0x170     → 字典 (Dictionary)
      + 0x230     → 查找 key
      + 0x5715090 → 期望的 value 类型槽（klass 校验）
 value + 0x494    → avatarId (u32)
```

- 读的是「当前出战角色」的 id，**与队伍位置无关**：第 5 人、剧情里临时加入的试玩角色一样读得到
- avatarId 落在 `10_000_000..=10_000_999` 才采信，任何一环校验失败都返回 `None` 并自动回退 HUD
- `avatarId → (名字, 元素, 武器)` 查 `HutaoPlugin/native/src/avatar_table.rs`（每名角色 + 2 位旅行者 + 6 个试玩 id，二分查找；武器列供自适应扳机用）
- **试玩角色**（剧情 / 活动临时第 5 人）：内存里是 `100009xx` 段的 id，不是本体 id。`data/trial_avatars.json` 记录了这些 id 及其与本体一致的 `sideIconName`，`tools/gen_avatar_table.py` 用它与 `data/characters.json` 的 icon 匹配，自动继承本体的名字和元素：

  | 试玩 id | 映射 |
  |---|---|
  | 10000901 | 玛薇卡·试用（火） |
  | 10000902 | 胡桃·试用（火） |
  | 10000903 | 伊涅芙·试用（雷） |
  | 10000904 | 哥伦比娅·试用（水） |
  | 10000998 / 10000999 | 旅行者（元素跟 ini 的 `traveler_element` 走） |
- **旅行者**：模板 / 表里只能认到「这是旅行者」（元素索引 9），元素本身分不出。灯色由 ini 的 `traveler_color` 决定：
  - `gradient`（默认）：**七元素色循环混合渐变**——灯条在 7 个元素色之间平滑过渡（火→水→风→雷→草→冰→岩，周期 6 秒，颜色取 ini 里的 `color_*`）
  - `white`：纯白 `255,255,255`
  - `element`：旧行为，按 `traveler_element`（默认 `anemo`）的单一元素色；切换共鸣后需改 ini 并重启游戏
- **版本相关性**：上面的 RVA 是原神 7.3.0 的，游戏更新后如果链条失配会自动回退 HUD（不会崩）。重新定位的方法与历次探针记录在 `docs/avatarid_memory_probe_notes.md`，探针工具是 `tools/live_avatar_probe.py` 与 `HutaoPlugin/native/src/bin/avatar_probe.rs`

### 2. 兜底：HUD 图像识别

内存读不到（`mem_read=0`、版本更新失配、未进游戏等）时使用；DLL 内完成「抓窄条 → 判界面 → 找在场行 → 模板匹配 → 置信度」：

- **键鼠界面**：靠「3 个亮白编号牌 + 1 个压暗编号牌」的排布定位队伍栏（兼容剧情对话时队伍栏整体上移 50~70px）
- **手柄界面**：靠在场名字右侧的白色 ◀ 三角箭头定位活跃行（不受白墙 / 楼梯 / 天空等亮背景干扰）
- **认角色**：在场行侧脸头像与 124 个内嵌模板（122 角色 + 旅行者空 / 荧）比对，最高分 ≥ `min_score`（0.80）才采信；否则先保持原色 `unknown_hold_s` 秒再变灰白
- 内存直读成功时完全不依赖 HUD

### 3. 灯控

- 直接写 DualSense HID 输出报告：USB 64 字节 / 蓝牙 78 字节（带 CRC32），不依赖 DSX / DS4Windows / Steam Input
- 换色 250ms 线性渐变；默认 `valid_flag0=0x00`，只写灯条字段；开启 `trigger_effect` 后只额外置 `0x04|0x08`（R2/L2 扳机字段），震动 / 触觉位始终为 0（不会打断游戏震动）
- 游戏窗口消失 / 最小化超过 `no_game_grace_s` 秒 → 熄灭（同时把手柄上的扳机效果清回 OFF 释放）
- 手柄断开会每 3 秒自动重连（重连后自动补写当前颜色与扳机效果）

### 4. 自适应扳机（v1.2.0 起，先只适配弓箭角色）

原神手柄默认键位：弓箭角色瞄准中按住 **R2** 蓄力射击，**L2** 切换瞄准模式。DualSense 的扳机效果与灯条在**同一份输出报告**里：

| 字段 | USB 偏移 | 蓝牙偏移 | 说明 |
|---|---|---|---|
| `valid_flag0` 的 bit2 / bit3 | `buf[1]` | `buf[2]` | `0x04` = 写 R2 效果，`0x08` = 写 L2 效果（合起来 `0x0C`；震动位 `0x01` 保持 0） |
| R2 模式 / 10 字节参数 | `buf[11]` / `buf[12..22]` | `buf[12]` / `buf[13..23]` | 按下表 |
| L2 模式 / 10 字节参数 | `buf[22]` / `buf[23..33]` | `buf[23]` / `buf[24..34]` | 按下表 |

扳机行程分 0–9 共 10 个区，力度 1–8：

| 当前角色武器 | R2 效果 | L2 效果 |
|---|---|---|
| **弓**（夜兰、甘雨、宵宫、提纳里、温迪……，含试玩版） | **Bow** `0x22`：start 2 → end 8，力度 5，回弹 5 —— 蓄力越深阻力越大，拉满附近有回弹感 | **Feedback** `0x21`：从第 3 区起，力度 3 —— 切换瞄准时的一小段轻阻力 |
| 其他武器 / 未知角色 | OFF `0x05` | OFF `0x05`（切到非弓角色时清掉弓留下的效果；双手剑 / 长柄 / 单手剑 / 法器的专属手感留到下个版本） |

- 武器类型来自 `avatar_table.rs` 第 4 列（`data/characters.json` 的 `weapon` 字段，源自 yatta `weaponType`）；试玩角色继承本体武器；旅行者是单手剑（本期不触发）；HUD 回退路径按识别出的角色名反查
- `trigger_effect=0` 时完全不写扳机字段（字节级等同 v1.1.2）
- 离场熄灯、手柄断开、DLL 卸载前都会发一帧全 OFF，避免扳机一直发硬

## 配置

路径：`%LOCALAPPDATA%\SnapHutaoRemastered\GenshinElementLed.ini`（首次运行自动生成，改完保存后**重启游戏**生效）

| 键 | 默认 | 说明 |
|---|---|---|
| `enabled` | 1 | 0 = 关闭 DLL 内灯控（可退回 Python 版） |
| `mem_read` | 1 | 1 = 优先内存直读 avatarId，失败回退 HUD；0 = 只用 HUD |
| `detect_interval_ms` | 8 | 两次识别之间的最小间隔（毫秒） |
| `fade_ms` | 250 | 换色渐变毫秒，0 = 立即切换 |
| `min_score` | 0.80 | HUD 头像匹配最低置信度，误识别可调到 0.85 |
| `unknown_hold_s` | 1.5 | 认不出角色时保持原色多久再变灰白 |
| `no_game_grace_s` | 4.0 | 游戏窗口消失 / 最小化后延迟多久熄灯 |
| `led_brightness` | high | high / medium / low |
| `traveler_color` | gradient | 旅行者灯色：`gradient` 七元素色循环混合渐变 / `white` 纯白 / `element` 按 `traveler_element` 单色 |
| `traveler_element` | anemo | 旅行者当前元素（仅 `traveler_color=element` 时生效）：pyro / hydro / anemo / electro / dendro / cryo / geo（也可写 火/水/风/雷/草/冰/岩） |
| `trigger_effect` | 1 | 自适应扳机：1 = 弓箭角色写 R2 拉弓 / L2 切瞄准效果（其他武器全 OFF）；0 = 完全不碰扳机字段（等同 v1.1.2 行为） |
| `trigger_strength` | 100 | 扳机力度百分比 0~150（100 = 默认；0 等价关闭效果） |
| `color_pyro` … `color_geo` | 见上表 | 7 种元素颜色，`r,g,b` |
| `color_unknown` | 190,190,200 | 认不出角色的颜色 |
| `color_off` | 0,0,0 | 熄灯颜色 |
| `restore_color` | 0,0,255 | 恢复默认蓝（Python 版退出时用） |

## 日志与排错

| 文件 | 位置（`%LOCALAPPDATA%\SnapHutaoRemastered\`） |
|---|---|
| 原生 DLL 日志 | `GenshinElementLed.native.log` |
| 胡桃插件日志 | `GenshinElementLed.plugin.log` |
| 独立加载器日志 | `GenshinElementLed.loader.log` |
| 配置 | `GenshinElementLed.ini` |

原生日志只在**角色变化时**打印一行，两种来源的样子：

```
[tick 34404843ms] [pid 10896] 内存直读 avatarId 生效（内存快速路径）
[tick 34404843ms] [pid 10896] 当前角色: 伊涅芙·试用（雷·长柄武器） 置信度 1.000 内存直读
[tick 34108187ms] [pid 10896] 当前角色: 伊涅芙（雷·长柄武器） 置信度 0.931 第4行 [手柄界面]
[tick 34296437ms] [pid 10896] 当前角色: 夜兰（水·弓·扳机弓） 置信度 1.000 内存直读
```

括号里第二段是武器类型；`扳机弓` 表示这一角色正在写自适应扳机效果（非弓角色不显示这一段）。

常见问题：

- **灯条不亮**：先跑 `.venv\Scripts\python.exe tools\test_led.py` 刷一遍 7 色 + 白 + 灭 + 蓝。没反应就排查手柄连接 / 被 DSX、DS4Windows、Steam Input 等抢占 HID。
- **识别成灰白（unknown）**：当前角色是版本新增、素材库没收录的角色，或头像被特效完全遮挡；或遇到不在表里的新试玩 id（内存读到了但表里查不到，会按「在场但认不出」保持上一个颜色 1.5 秒）。更新素材 / 重生成表见下文「构建」。
- **找不到游戏窗口**：默认认 `YuanShen.exe` / `GenshinImpact.exe`；云·原神没有本地窗口，不适用。
- **显示模式**：无边框窗口 / 独占全屏都可以（抓的是游戏窗口客户区）。程序已声明 DPI 感知，不要中途改显示器缩放。
- **胡桃里「禁用」后再「启用」报 Access denied**：胡桃 2.0.2.0 自身卸载插件的时机问题（DLL 还锁着临时目录就重新解压）。恢复：退出胡桃 → 删 `%TEMP%\SnapHutaoRemastered\plugins\` 旧目录 → 把 `.hutaodisabled` 改回 `.hutao`（或重新复制一份）→ 重启胡桃。平时别点禁用；要停用先重启胡桃再启用，或删 `.hutao` 后重启胡桃。
- **同进程出现两个 hook**（热更新 / 重复注入时）：功能正常，但共享内存 seq 会互相干扰；重启游戏即恢复单实例。

## 目录结构

```
D:\GenshinElementLed\
├─ 正式版\                       打包好的成品（发给别人用这个目录）
│  ├─ 胡桃插件版\                GenshinElementLed.hutao + 安装说明.txt
│  └─ 独立版\                    GenshinElementLedLoader.exe + GenshinElementLedHook.dll + 使用说明.txt
├─ HutaoPlugin\                  胡桃插件工程（C# 插件 + Rust 原生 DLL 源码 + 打包）
│  ├─ manifest.json              插件清单
│  ├─ GenshinElementLed.Plugin\  C# 插件（OnLoad/OnEnable、定时检查进程并注入）
│  ├─ native\                    Rust 原生 DLL（cargo 工程）
│  │  └─ src\
│  │     ├─ lib.rs               worker 主循环（抓帧 / 内存直读 / 回退 HUD / 灯控 / 共享内存）
│  │     ├─ avatar_mem.rs        内存直读 avatarId（RVA 常量、字典查找、校验、按 id/名字查武器）
│  │     ├─ avatar_table.rs      avatarId → (名字, 元素, 武器) 查找表（由脚本生成，勿手改）
│  │     ├─ detector.rs          头像模板匹配 + 队伍栏行定位（键鼠 / 手柄）
│  │     ├─ templates.rs         内嵌模板加载 + 武器类型常量
│  │     ├─ hid.rs               DualSense HID 写入（USB / 蓝牙，灯条 + 自适应扳机）
│  │     ├─ led.rs               灯控状态机（渐变 / 保持 / 熄灯 / 按武器写扳机）
│  │     ├─ settings.rs          ini 读写
│  │     └─ bin\                 avatar_probe / detect_cli / inject_dll / standalone_loader / led_probe ...
│  ├─ tools\                     export_templates.py（导出 templates.bin）、dotnet-install.ps1 等
│  ├─ build.ps1                  一键构建并打包 .hutao（-Install 安装到胡桃）
│  └─ dist\GenshinElementLed.hutao  成品插件包
├─ Standalone\                   独立版输出目录（Loader exe + Hook dll + 使用说明）
├─ data\                         characters.json（138 条含元素 / 武器 + icon）、trial_avatars.json（试玩 id）
├─ tools\                        gen_avatar_table.py / fetch_assets.py / live_avatar_probe.py / calibrate.py / test_led.py
├─ genshin_led\                  Python 纯屏幕识别旧版（main.py 的库）
├─ main.py / run.bat             Python 旧版入口（不注入，调试 / 回退）
├─ docs\avatarid_memory_probe_notes.md   内存链探针记录（历次版本 RVA / 试玩 id 调查）
├─ release\                      各版本发布 zip（git archive 源包、独立版 zip）
└─ captures\ / tmp\              校准截图、临时文件（gitignore）
```

## 构建

工具链：Rust（`rustup run 1.98.1-x86_64-pc-windows-gnu`，GNU 工具链）、.NET SDK（本地 `.dotnet\`，可用 `HutaoPlugin\tools\dotnet-install.ps1` 重装）、Python 3.12（`.venv`）。

```powershell
# 只编原生 DLL（release）
cd D:\GenshinElementLed\HutaoPlugin\native
rustup run 1.98.1-x86_64-pc-windows-gnu cargo build --release --lib

# 一键：编 C# 插件 + 原生 DLL + 打包 .hutao（-Install 顺便装进胡桃）
cd D:\GenshinElementLed\HutaoPlugin
.\build.ps1

# 单元测试
rustup run 1.98.1-x86_64-pc-windows-gnu cargo test
```

数据更新：

```powershell
# 重新导出内嵌头像模板 templates.bin（data\ 或裁剪表变动后）
.venv\Scripts\python.exe HutaoPlugin\tools\export_templates.py

# 更新角色表 / 侧脸头像（新角色）
.venv\Scripts\python.exe tools\fetch_assets.py --force

# 新增试玩 id 后：编辑 data\trial_avatars.json，再重新生成 avatar_table.rs
.venv\Scripts\python.exe tools\gen_avatar_table.py
```

`avatar_table.rs` 由 `gen_avatar_table.py` 生成，不要手改；`data/trial_avatars.json` 的原始数据来自社区解包仓库 `GuraFoundation/YuanShenResources` 的 `ExcelBinOutput/AvatarExcelConfigData.json`。

## 版本记录

- **v1.2.0**（2026-12-23）— 新增 DualSense **自适应扳机**（先只适配弓箭角色）：`characters.json` 补 `weapon` 字段、`avatar_table` 增至 4 列（名字 / 元素 / 武器），弓箭角色 R2 写 Bow `0x22` 拉弓效果（start 2→8、力度 5、回弹 5）、L2 写 Feedback `0x21` 轻阻力（区 3 起、力度 3），其他武器与未知角色全 OFF；新增 ini `trigger_effect` / `trigger_strength`；只置 `valid_flag0` 的 R2/L2 位（`0x0C`），不碰震动；离场 / 断开 / 卸载前发 OFF 释放；`led_probe trig` 可脱离游戏试手感。另：同步 yatta 列表新增角色达妮卡、安娜丝塔夏（`characters.json` 136→138 条，`avatar_table` +2）
- **v1.1.2**（2026-12-23）— 旅行者灯色不再是固定风绿：新增 ini `traveler_color`，默认 `gradient`（七元素色循环混合渐变，周期 6 秒），可选 `white`（纯白）或 `element`（旧行为按 `traveler_element` 单色）
- **v1.1.1**（2026-12-23）— 支持剧情 / 活动「试玩角色」（临时第 5 人，`100009xx` 段 avatarId）：值域上限放到 `10000999`，`avatar_table` 并入 6 个试玩 id（按 icon 匹配本体元素），内存直读不再被值域校验挡掉
- **v1.1.0**（2026-12-23）— 新增「内存直读 avatarId」主路径（只读，切人秒变），读不到自动回退 HUD；新增 `mem_read` 配置；同期修复：灯条写入不再误清震动（`valid_flag0=0x00`）、HUD 置信度假高分（f32 累加改 f64 并钳制）、支持旅行者（模板增至 124）
- **v1.0.1**（2026-12-23）— HUD 识别兼容：键鼠界面队伍栏整体上移、手柄界面亮背景干扰；新增独立加载器（脱离胡桃）
- **v1.0.0**（2026-12-23）— 第一版：胡桃插件 + 注入 DLL 内嵌灯控（Python 版为前身）

## 已知限制

- 内存链 RVA 只对原神 7.3.0 实测；游戏更新后失配会自动回退 HUD，但需要重新定位 RVA 才能恢复内存直读
- 旅行者只能认到「旅行者」身份，不知道当前共鸣元素：默认用七色渐变（或 `traveler_color=white` 纯白）；只有 `traveler_color=element` 时才需要手动指定 `traveler_element` 并在切换共鸣后改 ini + 重启游戏
- 新出的试玩 id 不在 `trial_avatars.json` 里时会按「在场但认不出」处理（保持颜色 1.5 秒），需补表重生成
- 自适应扳机 v1.2.0 只做了弓箭角色（其他武器全 OFF，双手剑 / 长柄 / 单手剑 / 法器的专属手感留到下个版本，`hid.rs` 里 `trigger_weapon` 等打包函数已备好）；扳机写入只在 USB 下用 `led_probe trig` 验证过，蓝牙路径按协议 +1 偏移与重算 CRC 类推、未实测；游戏内实际握感与 `trigger_strength` 的最佳数值需实机试
- 蓝牙模式下的 DualSense 灯条写入已按协议实现，但只实测了 USB
- 非 16:9 分辨率、游戏内 HUD 位置被改动的场景未全面验证（可用 `tools\calibrate.py --exe --loop 0.5` 出标注图排查）
- 纯屏幕识别旧版（`main.py`）没有内存直读、试玩角色、旅行者支持，仅作调试 / 回退用