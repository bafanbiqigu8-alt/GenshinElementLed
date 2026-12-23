# 原神 · DualSense 元素灯效（屏幕识别版）

根据原神 HUD 右侧队伍栏判断当前场上角色，把 DualSense 手柄灯条渐变成对应元素的颜色。

**纯屏幕识别：不读游戏内存、不注入 DLL、不修改游戏文件**，理论上不受反作弊限制；代价是极少数情况下（过场遮挡、新角色未收录）会保持上一个颜色。

| 元素 | 颜色 (RGB) | 元素 | 颜色 (RGB) |
|---|---|---|---|
| 火 pyro | 255, 60, 20 | 草 dendro | 110, 205, 40 |
| 水 hydro | 30, 110, 255 | 冰 cryo | 130, 220, 255 |
| 风 anemo | 0, 220, 170 | 岩 geo | 255, 175, 30 |
| 雷 electro | 160, 70, 255 | 认不出角色 | 190, 190, 200（灰白） |

没进游戏 / 游戏窗口最小化超过 4 秒：灯灭。退出程序：恢复 DualSense 默认蓝。

> **2026-12-23 更新：新增「胡桃插件直连」模式（方案 C）**。安装 `HutaoPlugin\dist\GenshinElementLed.hutao` 后，胡桃会往原神进程里注入一个原生 DLL，在游戏进程内抓右侧队伍栏写进共享内存，主程序自动改读共享内存（跳过截屏，默认 `frame_source: "auto"`）。没装插件 / 插件没运行时自动回退纯屏幕识别，行为与旧版一致。详见下文「胡桃插件直连模式」。
>
> **2026-12-23 再更新：识别 + 灯控全部内置进注入 DLL，不再需要独立 Python 灯控程序**。新版 `GenshinElementLedHook.dll` 内嵌 122 个角色头像模板，自己在游戏进程里完成「抓队伍栏 → 识别当前角色元素 → 直接写 DualSense 灯条（渐变/保持/熄灯）」，只装胡桃插件、启动游戏即可生效。
>
> **2026-12-23 更新：修复两类 HUD 识别失败**。① 键鼠界面队伍栏整体上移约 50~70px 时固定锚点对不上 → 改为扫描编号牌排布（3 个亮白编号牌 + 1 个压暗的在场编号牌）自动锁定整列位置；② 手柄界面亮背景（白墙/楼梯/天空）干扰高亮横幅导致选错在场行 → 改为匹配在场名字右侧的白色 ◀ 三角箭头定位活跃行，不再依赖背景亮度。两张新截图实测：10:16 钟离(岩) 0.9695、10:20 钟离(岩) 0.9667。

> **2026-12-23 v1.1.1：支持剧情/活动「试玩角色」（临时第 5 人）**。这种角色在内存里读到的是 100009xx 段的试玩 avatarId（如 10000903 = 伊涅芙试玩版，不是本体 10000116），旧版值域校验把它挡掉后回退 HUD，5 人队伍时 HUD 行定位不稳 → 灯条不变色。现在值域上限放到 10000999，`avatar_table.rs` 并入试玩 id（`data/trial_avatars.json`，按头像 icon 匹配本体元素），内存直读直接给出正确元素。

### 灯控直接内置在注入 DLL（当前默认方式）

- **不用再启动 `main.py`**：DLL 加载后自动读取 `%LOCALAPPDATA%\SnapHutaoRemastered\GenshinElementLed.ini`（首次自动生成默认配置），在抓帧线程里每帧做识别并直接通过 HID 写 DualSense；不再写一个独立的共享内存中间层给 Python。共享内存仍照旧写入（只做调试/兼容），头里的 `flags` 置 **bit0=1** 表示「DLL 自己控灯」。
- **Python 版保留为调试/回退**：旧版 `main.py` 仍可运行，读到 `flags bit0=1` 会自动退让（只读帧、不识别、不写手柄，退出时也不恢复蓝），不会再和 DLL 双写打架；若把 ini 的 `enabled=0`（或换回旧 DLL），`flags bit0=0`，Python 版会自动恢复正常控灯。
- **DLL 配置文件** `%LOCALAPPDATA%\SnapHutaoRemastered\GenshinElementLed.ini`（改完保存后重启游戏生效）：

  | 键 | 默认 | 说明 |
  |---|---|---|
  | `enabled` | 1 | 0 = 关闭 DLL 内灯控（此时可退回用 Python 版） |
  | `color_pyro` … `color_geo` | 同上表 | 7 种元素 RGB，`r,g,b` |
  | `color_unknown` / `color_off` | 190,190,200 / 0,0,0 | 认不出角色 / 熄灯颜色 |
  | `fade_ms` | 250 | 换色渐变毫秒，0 = 立即切换 |
  | `min_score` | 0.80 | 头像匹配最低置信度 |
  | `unknown_hold_s` | 1.5 | 认不出角色时保持原色多久再变灰白 |
  | `no_game_grace_s` | 4.0 | 游戏窗口消失/最小化后延迟多久熄灯 |
  | `led_brightness` | high | high / medium / low |
  | `traveler_element` | anemo | 旅行者当前元素（pyro/hydro/anemo/electro/dendro/cryo/geo），改完重启游戏 |
  | `detect_interval_ms` | 8 | 两次识别间最小间隔（抓帧循环里限速用） |
- **变化/限制**：DLL 内没有托盘图标，也就没有「暂停灯效 / 退出 / 退出时恢复默认蓝」；关闭游戏后 DLL 随进程结束，灯条停在最后状态（正常流程下最小化/退出 4 秒后会先熄灯）。想恢复默认蓝可用 `tools\test_led.py` 或重新插拔手柄。另：当前游戏进程如果之前已加载过旧版 DLL，再被注入新版时两者会同时存在（功能正常，但共享内存 seq 会互相干扰，本次已实测可正常工作；**下次重启游戏即为干净的单 DLL 状态**）。

### 脱离胡桃工具箱：独立加载器

不想装/不想开胡桃也可以直接用同一套 DLL：`Standalone\` 目录（打包件也可从 `release\GenshinElementLed-Standalone-v1.0.0.zip` 获取）里有 `GenshinElementLedLoader.exe` + `GenshinElementLedHook.dll` + `使用说明.txt`。

- 双击 `GenshinElementLedLoader.exe` → UAC 点「是」→ 保持黑窗口运行 → 正常启动原神即可；它每 0.5 秒扫描 `YuanShen.exe` / `GenshinImpact.exe`，没注入过就用和胡桃插件相同的 `OpenProcess + CreateRemoteThread(LoadLibraryW)` 注入，游戏重启后会自动重新注入。注入成功后关掉加载器窗口也不影响本次游戏（DLL 已留在游戏进程里）。
- `GenshinElementLedLoader.exe --once` 只注入当前已运行的游戏后退出；`--help` 看帮助。
- 源码：`HutaoPlugin\native\src\bin\standalone_loader.rs`（纯 Rust + Win32 API，无额外依赖）；加载器日志写 `%LOCALAPPDATA%\SnapHutaoRemastered\GenshinElementLed.loader.log`，DLL 的配置/日志路径与胡桃版完全一致。
- 若游戏已被胡桃版注入过，加载器通过 `K32EnumProcessModules` 看到同名模块会跳过，不会重复注入；两套入口二选一即可。
- 如果完全不想注入，也还能用更早的纯 Python 屏幕识别版：`run.bat`（`main.py`），不依赖胡桃、不往游戏里注入任何东西，但没有旅行者支持和震动修复等最新改动。

## 胡桃插件直连模式（可选，帧龄约 10~20ms）

**先说清楚它做了什么、没做什么**：本机原神 7.3.0 的 IL2CPP 元数据被加密且类名混淆，拿不到 `avatarId` 之类的角色 ID，所以 DLL **没有**去读角色 ID，而是把「屏幕识别」的那块画面换成**在游戏进程内用 GDI BitBlt 抓右侧队伍栏窄条 → 写入命名共享内存**；主程序从共享内存拿到同一块像素，识别逻辑（头像匹配）完全没变。好处是：不用每帧从外部截屏、帧间间隔从 120ms 降到约 16ms，切人时灯条反应更跟手（换色渐变的 250ms 仍在）。

**风险自担**：这是往原神进程里注入第三方 DLL，与「纯屏幕识别」不同，存在被反作弊判定/封号的风险；介意账号安全就只用屏幕识别（`frame_source: "screen"` 或不装插件即可）。

### 安装与使用

1. **以管理员身份打开胡桃**（插件要往原神进程注入 DLL，需要管理员权限）。
2. 安装插件包（任选其一）：
   - 在 `D:\GenshinElementLed` 下执行一次 `powershell -ExecutionPolicy Bypass -File HutaoPlugin\build.ps1 -Install`（会构建并复制安装到 `%LOCALAPPDATA%\SnapHutaoRemastered\Plugins\`）；
   - 或手动把 `HutaoPlugin\dist\GenshinElementLed.hutao` 复制到 `C:\Users\<你>\AppData\Local\SnapHutaoRemastered\Plugins\`；
   - 然后**重启胡桃**。插件 `GenshinElementLed`（原神元素灯效）会随胡桃加载，并在后台每 1 秒检查一次 `YuanShen.exe` / `GenshinImpact.exe`，发现就注入 `inject\GenshinElementLedHook.dll`（同一进程只注入一次；游戏重启成新进程会再注入）。
3. **正常启动原神**即可（不必非用胡桃的「启动游戏」）。注入成功后：
   - 插件日志：`%LOCALAPPDATA%\SnapHutaoRemastered\GenshinElementLed.plugin.log`
   - 原生模块日志：`%LOCALAPPDATA%\SnapHutaoRemastered\GenshinElementLed.native.log`
   - 插件状态：`%LOCALAPPDATA%\SnapHutaoRemastered\GenshinElementLed.status.json`
4. 启动/重启 `run.bat`（或 `main.py`）。日志里出现
   `发现胡桃插件共享内存 Local\GenshinElementLed_Frame，尝试直连` → `已接入进程内直连（胡桃插件共享内存），跳过截屏`
   就说明在直连；托盘提示会带 `直连 12ms` 字样。`main.py --once` 也会打印帧来源、写入进程 PID、帧龄和窄条尺寸。
5. 想关掉直连：把 `config.json` 的 `frame_source` 改成 `"screen"`（只用截屏）或 `"memory"`（只用直连、不回退；适合排错）。

### 重新构建插件包（改代码后）

工具链已经装在项目里，`cd D:\GenshinElementLed\HutaoPlugin` 后执行 `.\build.ps1`（加 `-Install` 顺便复制到胡桃插件目录）：
- C# 插件：`GenshinElementLed.Plugin\`（net11.0，用 `.dotnet\dotnet.exe` 本地 SDK 编译，引用本机 `C:\Program Files\Snap.Hutao.Remastered\Snap.Hutao.Remastered.dll`，私有复制关闭）
- 原生 DLL：`native\src\*.rs`（Rust，`rustup run 1.98.1-x86_64-pc-windows-gnu cargo build --release --lib` 编译；`src\lib.rs` 抓帧/worker，`detector.rs`+`templates.rs`+`assets\templates.bin` 内嵌模板识别，`hid.rs` DualSense HID，`led.rs` 灯控状态机，`settings.rs` ini 配置；成品约 9.1MB，压缩进 .hutao 约 2.3MB）
- 产物：`dist\GenshinElementLed.hutao`（zip 包，内含 `manifest.json`、`GenshinElementLed.dll`、`icon.png`、`inject\GenshinElementLedHook.dll`）

### 共享内存协议（供排查/二次开发）

名称 `Local\GenshinElementLed_Frame`，8MiB；头 64 字节小端 `<IIIIiiiiiiQiiII`：magic `0x31454C47`（'GLE1'）、version 1、seq（Release 递增的 seqlock，写前后各加 1）、status（0 初始化 / 1 正常 / 2 无窗口 / 3 抓取失败）、full_w、full_h、x0、strip_w、strip_h、format（1=BGRA 32bpp 顶向下）、timestamp（GetTickCount64，毫秒）、target_pid、writer_pid、flags（bit0=1 表示 DLL 自己控灯，Python 读到后不再写 HID）、reserved；像素从 0x40 起，是整窗宽度的稀疏帧（只填 `x0..x0+strip_w` 这几列，其余为 0）。读取端 `genshin_led\sharedmem.py` 会校验 seq 一致（丢撕裂帧）、帧龄超过 `stale_ms` 视为过期，连续 3 次读不到就丢帧（但判定 DLL 控灯看头部 flags，不依赖是否读到新鲜帧）。原生模块窗口选择顺序：本进程窗口 > `UnityWndClass` > 标题含 原神/Genshin；抓取窄条宽 = `0.30×高 + 8`，抓帧周期约 8ms（实测 54~57fps）。

## 快速使用

环境已经建好（`D:\GenshinElementLed\.venv`，Python 3.12，依赖见 `requirements.txt`）。日常只需：

1. 手柄连上电脑（USB 线或蓝牙配对均可）。
2. 双击 `run.bat` → 后台运行，右下角托盘出现一个圆点图标（颜色会跟着元素变）。
   - 想要看日志：双击 `run_console.bat`，或命令行 `...\.venv\Scripts\python.exe main.py --console`。
3. 打开原神，切人即变色；托盘菜单可以 **暂停灯效 / 恢复**、**打开程序目录**、**退出**。

> 换新电脑 / 重装环境：
> `py -3.12 -m venv .venv`
> `.venv\Scripts\python.exe -m pip install -r requirements.txt`
> 头像素材已随项目放在 `data\`；如需更新角色表：`.venv\Scripts\python.exe tools\fetch_assets.py --force`

## 硬件先自检（强烈建议第一次先跑）

```
.venv\Scripts\python.exe tools\test_led.py
```

灯条会依次刷 7 种元素色 → 白 → 灭 → 恢复蓝。如果没反应，先排查手柄连接/占用（DS4Windows、DSX、Steam Input 等可能抢走 HID 接口，关掉其中一个再试）。

## 识别效果自检 / 校准

```
:: 用已有截图测（会输出每行白像素、候选角色和最终结果，并在 captures\ 存标注图）
.venv\Scripts\python.exe tools\calibrate.py --file tmp\hud_gf2.jpg

:: 进游戏后实时诊断为一张图（结果存 captures\calibrate_latest.png / _debug.png）
.venv\Scripts\python.exe tools\calibrate.py --exe

:: 持续轮询 0.5 秒一张，切人观察打印
.venv\Scripts\python.exe tools\calibrate.py --exe --loop 0.5

:: 只检测一次，打印当前识别结果
.venv\Scripts\python.exe main.py --once
```

已用三张 1080p 真实截图验证（见 `captures\*_debug.png` 标注）：

| 截图 | 界面 | 活跃行 | 结果 | 置信度 |
|---|---|---|---|---|
| `tmp\hud_gf2.jpg`（1080p） | 键鼠 | 1（菲谢尔） | electro 雷 | 0.963 |
| `tmp\hud_gf.jpg`（1080p） | 键鼠 | 1（菲谢尔） | electro 雷 | 0.959 |
| `tmp\hud_pb.jpg`（1080p 旧版 UI） | 键鼠 | 2（安柏，1 号位是旅行者） | pyro 火 | 0.858 |
| `captures\calibrate_latest.png`（实机 2560×1440） | 键鼠 | 1（娜维娅） | geo 岩 | 0.966 |
| `captures\live_now.png`（实机 2560×1440） | 手柄 | 2（娜维娅） | geo 岩 | 0.955 |
| `captures\user_shot_0053.png`（实机 2560×1440） | 手柄 | 2（娜维娅） | geo 岩 | 0.928 |
| `captures\live_now2.png`（实机，剧情对话后队伍栏上移） | 手柄 | 3（夜兰） | hydro 水 | 0.980 |
| `tmp\user_1016.png`（实机 2560×1440，键鼠界面队伍栏上移） | 键鼠 | 1（钟离） | geo 岩 | 0.970 |
| `tmp\user_1020.png`（实机 2560×1440，手柄界面亮楼梯背景） | 手柄 | 1（钟离） | geo 岩 | 0.967 |
| `captures\sample_loading.png`（加载画面） | — | — | 无（保持上一颜色） | — |

稳态（角色没变）时每帧约 4~12ms（含相位扫描）；切人、键鼠↔手柄切换时才跑完整搜索（2K 下约 200~450ms，只发生一次）。

## 工作原理（简述）

1. **识别当前是哪种界面**：原神会随最后使用的输入设备在「键鼠界面」和「手柄界面」之间自动切换，两者队伍栏布局不同：
   - 键鼠：行距 0.0847H，头像在右缘内 0.117H；后台角色有实心白**编号牌**，在场角色编号牌变暗。对首行 y 做相位扫描，以「3 个亮白编号牌 + 1 个压暗编号牌」锁定队伍栏位置（兼容 50~70px 整体上移）。
   - 手柄：行距 0.0710H，头像在右缘内约 0.18H；没有编号牌（是十字键图标），在场行名字右侧有白色 **◀ 三角箭头**。用三角模板匹配定位活跃行，不受亮背景（白墙/楼梯/天空）的高亮横幅干扰。
   - 判定依据：出现 3 亮 1 暗的编号牌排布 → 键鼠；否则若箭头模板得分 ≥ 0.78 → 手柄；都没有（加载/菜单/过场）→ 保持上一颜色。
2. **认角色**：取在场行侧脸头像，与 `data\avatars` 下 122 个角色模板比对——先 32×32 缩略图多尺寸+像素偏移粗搜取前 6，再原分辨率带 alpha 掩码精修；最高分 ≥ `min_score` 才采信，否则先保持原色 1.5 秒再变灰白，绝不乱跳色。
3. **写灯条**：按 DualSense HID 输出报告直接写灯条 RGB（USB 64 字节 / 蓝牙 78 字节带 CRC），不依赖 DSX、DS4Windows。换色带 250ms 线性渐变。

## 配置 `config.json`

首次运行会自动生成，改完保存后重启程序生效。常用项：

| 键 | 默认 | 说明 |
|---|---|---|
| `colors.<元素>` | 见上表 | RGB 0~255，随便调 |
| `fade_ms` | 250 | 换色渐变毫秒，0 = 立即切换 |
| `poll_interval_ms` | 120 | 截屏识别间隔，卡顿可调大到 200 |
| `min_score` | 0.80 | 头像匹配最低置信度，误识别可调到 0.85 |
| `led_brightness` | "high" | 灯条亮度 high / medium / low |
| `no_game_grace_s` | 4.0 | 游戏窗口消失后延迟多久熄灯 |
| `unknown_hold_s` | 1.5 | 认不出角色时先保持原色多久再变灰白 |
| `game_processes` | YuanShen.exe / GenshinImpact.exe | 按进程名找窗口；用其他启动器/国际服可自己加 |
| `frame_source` | "auto" | `auto` 自动（有插件共享内存就直连，否则截屏）/ `memory` 只用直连 / `screen` 只用截屏 |
| `shared_memory.name` | `Local\GenshinElementLed_Frame` | 共享内存名（需与原生 DLL 一致） |
| `shared_memory.stale_ms` | 800 | 超过这个毫秒数没更新的帧不再使用 |
| `shared_memory.poll_interval_ms` | 16 | 直连模式每轮间隔（毫秒）；12~16 最灵敏，调大更省 CPU |
| `led_brightness` | "high" | 灯条亮度 high / medium / low |

## 常见问题

- **在胡桃里点「禁用」后再点「启用」报 `System.UnauthorizedAccessException: Access to the path is denied`**：这是胡桃 2.0.2.0 自身卸载插件的时机问题，不是插件代码抛的。点禁用时胡桃只调用了 `AssemblyLoadContext.Unload()` 就马上去删临时解压目录，而 .NET 要等 GC 后才会真正卸载，临时目录里的 `GenshinElementLed.dll` 仍被胡桃进程锁着删不掉；紧接着点启用，胡桃又往同一个目录重新解压并覆盖这个 DLL，于是 `ExtractToDirectory` 抛 Access denied。
  恢复办法：退出胡桃 → 删掉 `%TEMP%\SnapHutaoRemastered\plugins\` 下的旧目录 → 把 `%LOCALAPPDATA%\SnapHutaoRemastered\Plugins\GenshinElementLed.hutaodisabled` 改回 `.hutao`（或从 `HutaoPlugin\dist\` 重新复制一份 `.hutao`）→ 重新启动胡桃，插件日志出现新的 `OnLoad` / `OnEnable` 即恢复。平时不用这个插件没必要去点禁用；实在想停用，禁用后先重启胡桃再启用，或者直接删掉 `.hutao` 并重启胡桃。
- **找不到原神窗口**：`--once` / 校准工具会提示。确认 `config.json` 的 `game_processes` 包含你实际运行的进程名（国际服是 `GenshinImpact.exe`，国服是 `YuanShen.exe`）；云·原神没有本地游戏窗口，此方案不适用。找不到窗口时程序不会乱截桌面，只是熄灯。
- **需要什么显示模式**：无边框窗口 / 独占全屏都可以（抓的是游戏窗口客户区，不是整屏）。但**不要把工具所在显示器缩放改来改去**，程序已声明 DPI 感知。
- **识别成 unknown（灰白）**：当前角色是版本新增、素材库还没收录的角色，或头像被特效完全遮挡。更新素材：`tools\fetch_assets.py --force` 后重新导出模板/重启。**旅行者（空/荧）**已支持：模板里新增「旅行者·空 / 旅行者·荧」两条身份模板（`element_id=9`），识别到旅行者后灯色由 ini 里的 `traveler_element=pyro|hydro|anemo|electro|dendro|cryo|geo` 决定（默认 `anemo`）；在游戏里切换了旅行者共鸣元素后，改 ini 并重启游戏生效。
- **灯条不亮**：先跑 `tools\test_led.py`。若提示找不到 DualSense：确认手柄唤醒（按一下 PS 键）、线/蓝牙正常、没有被 DSX/DS4Windows 独占；本工具会自动重连（每 3 秒）。
- **游戏切到后台/最小化**：切到别的窗口（游戏仍可见时）保持最后颜色；最小化超过 4 秒熄灯，回来重新识别。
- **手柄界面 / 键鼠界面**：两套 UI 自动识别，用鼠标键盘点一下游戏会切成键鼠界面、按一下手柄会切回手柄界面，都不影响变色（切换瞬间有一次约 0.2~0.4 秒的重新搜索）。剧情对话时队伍栏会上移变暗，识别到就继续跟色，认不清就保持上一个颜色。
- **单实例**：重复启动会被自动忽略，不会两个进程抢手柄。
- **退出**：托盘右键 → 退出，或控制台 Ctrl+C；退出时灯条恢复默认蓝。

## 目录结构

```
D:\GenshinElementLed\
├─ main.py                 主程序（托盘、主循环、状态机）
├─ run.bat / run_console.bat
├─ config.json             配置（首次运行自动生成）
├─ genshin_led\
│  ├─ config.py            配置默认值与加载
│  ├─ winutil.py           按进程名找游戏窗口客户区 + DPI 感知
│  ├─ capture.py           mss 截屏（BGR）
│  ├─ detector.py          队伍栏活跃行判定 + 头像匹配
│  ├─ sharedmem.py         共享内存读端（胡桃插件直连，seqlock 防撕裂）
│  └─ dualsense.py         DualSense HID 灯条控制（USB/BT）
├─ HutaoPlugin\            方案 C：胡桃插件 + 注入 DLL（源码 & 构建产物）
│  ├─ manifest.json        插件清单（camelCase 键）
│  ├─ GenshinElementLed.Plugin\  C# 插件（自动注入 / 状态 / 日志）
│  ├─ native\src\lib.rs   Rust 原生 DLL（进程内抓窄条 → 共享内存 + 每帧识别 + 灯控 worker）
│  ├─ native\src\detector.rs / templates.rs   Rust 版头像识别（参数与 detector.py 对齐）
│  ├─ native\src\hid.rs / led.rs / settings.rs  DualSense HID 写入 / 灯控状态机 / ini 配置
│  ├─ native\assets\templates.bin  内嵌 124 角色模板（122 角色 + 旅行者空/荧身份模板）+ 裁剪中心表（8.0MB）
│  ├─ tools\export_templates.py    从 data\ 重新导出 templates.bin
│  ├─ build.ps1            一键构建并打包 .hutao（-Install 安装到胡桃）
│  ├─ dist\GenshinElementLed.hutao  成品插件包
│  └─ tools\               dnfile/dncil 逆向脚本、图标生成、本地 dotnet SDK
├─ tools\
│  ├─ calibrate.py         截图 / 实时窗口识别校准
│  ├─ test_led.py          灯条硬件测试
│  └─ fetch_assets.py      抓取角色表与侧脸头像
├─ data\                   136 个角色头像 + characters.json
├─ captures\               校准输出（带标注的调试图）
└─ tmp\                    调研用截图与临时脚本（可删）
```

## 实测记录与已知限制

- **已实机验证（2026-12-23）**：2560×1440 窗口下实时抓取识别通过——键鼠界面（娜维娅 0.966）与手柄界面（娜维娅 0.962 / 0.937，夜兰 0.980）都正确；加载画面正确判为「无队伍栏」保持颜色；DualSense（USB）灯条写入测试 `tools\test_led.py` 全程无报错。
- **2026-12-23 方案 C 实测（胡桃 2.0.2.0 / 原神 7.3.0 / 2560×1440）**：`.hutao` 包在胡桃加载成功（OnLoad/OnEnable 触发），插件自动向运行中的 `YuanShen.exe` 注入原生 DLL 成功；共享内存直连 `main.py --once` 读到帧龄 16ms、窄条 440×1440@x0=2120；`main.py` 直连模式连续识别出手柄界面的钟离（岩 0.973）、娜维娅（岩 0.931）、夜兰（水 0.978）等。性能：DLL 写帧 54~57fps、帧龄均值约 11~16ms，读取+识别单线程约 16ms/轮（约 60 轮/秒）。踩过的坑：OpenCV 默认 24 线程在 60fps 小图识别下会空转吃 239% CPU，`main.py` 已固定 `cv2.setNumThreads(1)`，实测降到约 65% 单核；想更省可把 `shared_memory.poll_interval_ms` 调大到 24~33。
- 未验证：通过胡桃「启动游戏」走 Island 流程时是否也会自动注入 `inject\*.dll`（目前由插件自身的注入器完成，已实机验证）；DualSense 灯条肉眼变色仍建议先跑一次 `tools\test_led.py` 确认。
- 2026-12-23 修复：原生 DLL 原先在找不到本进程窗口时会退而按标题「含原神」匹配任意进程窗口，实测把标题为“原神手柄LED插件 - 豆包”的豆包聊天窗口当成游戏窗口抓了；现已收紧为「本进程窗口，或 UnityWndClass 且标题含原神」，找不到时写 status=2（无窗口）而不是乱抓。
- **2026-12-23 再更新：灯控内置进 DLL 的实机验证**：Rust 检测器与 Python 版在 8 张截图上结果一致（live_now 娜维娅 0.9545、live_now2 夜兰 0.9798、calibrate_latest 娜维娅 0.9656、hud_gf 菲谢尔 0.9588、hud_gf2 0.9627、hud_pb 安柏 0.8583、sample_loading 无；live_now 全搜索约 100ms、稳态校验快得多）。实机注入后日志依次出现 `DualSense 灯条已连接（USB）`、`当前角色: 娜维娅（岩）0.967`、`琴（风）0.908`、`夜兰（水）0.971`、`钟离（岩）0.974`，均为 2560×1440 手柄界面实时切人；Rust CRC32 与 Python `zlib.crc32(seed=0xEADA2D49)` 结果一致（0x63DA9F12 / 0xCF7047EB）；HID 用 `WriteFile` 写 USB report 0x02（64 字节）成功。Python 避让实测：启动后只打印「检测到注入模块已内置灯控，退让」，不再连接手柄。
- **未验证**：蓝牙连接模式下的灯条写入（协议已按 pydualsense 布局实现并核对 CRC，但只实测了 USB）；非 16:9 分辨率（16:10、21:9 等）和 HUD 位置被游戏内设置改动的场景未验证，若失配请用 `tools\calibrate.py --exe --loop 0.5` 出图反馈。
- **剧情对话/过场**：队伍栏上移变暗时也能识别（见上表夜兰帧）；完全看不清时保持上一颜色，不会乱跳色。
- **2026-12-23 修复震动丢失**：之前 DualSense 输出报告把 valid_flag0（USB buf[1] / BT buf[2]）设成 `0xFF` 且电机字节为 0，等于每次写灯（换角色、250ms 渐变期间会连续写多次）都顺带命令手柄「震动=0」，会打断游戏正在输出的震动。现改为 `valid_flag0=0x00`（只启用 valid_flag1 的灯条/玩家灯位与 valid_flag2 的灯条设置位），灯条实测写入正常且不再触碰震动/触觉字段。**已部署新版 .hutao，但需要完全退出胡桃和原神后重新启动才会加载新 DLL。**
- **2026-12-23 修复识别假高分（>1 的置信度）**：实机日志曾出现 `法尔伽（风）置信度 2.658`、`魈（风）1.659` 这类不可能的值。根因是 Rust 移植版相关系数用 f32 累加，在加载/转场/纯色等近纯色区域方差发生灾难性抵消（~1e7 相减得到 ~0），产生 >1 的假高分并误判角色。现已把粗搜与精修的累加改为 f64 并把结果钳制在 [-1,1]；8 张基准截图结果与之前完全一致，纯灰/纯白图稳定返回无队伍栏。
- **2026-12-23 支持旅行者**：模板从 122 增至 124（增加 `旅行者·空`、`旅行者·荧` 身份模板，`element_id=9`），合成侧脸图测试识别为 traveler（空 0.990 / 荧 0.924）；灯色读 ini `traveler_element`（默认 anemo）。头像本身分不出 7 种元素，切换共鸣后需手动改 ini + 重启游戏。
- 未来新角色可能识别为 unknown（灰白）；新角色可跑 `tools\fetch_assets.py --force` 更新素材后重新导出模板。