# 进程内读取当前角色 avatarId — 实验记录（2026-12-23）

## 结论（先看这里）

**纯内存扫描方案没有找到可靠的 “当前在场角色 avatarId” 直读槽位。**



* 不存在 “切角色时同一个固定地址的 u32 从旧角色 ID 变成新角色 ID” 的槽位；

* 找到的含 avatarId 的 0x218 步长结构是**按角色缓存的属性 / 加成数据**，切走以后仍留在内存里并被原指针引用，不能代表当前在场角色；

* 当前队伍名单只以若干**短命副本**形式出现（UI / 布局切换后会被释放清零），不能作为稳定数据源。

因此原计划的 “内存 avatarId 快速路径 + HUD 回退” 混合方案，**内存快速路径当前不可用**；HUD 识别路径（v1.0.1 进程内方案，已经直接读屏幕并控灯）仍应作为主路径。



***

## 实验过2程

游戏版本：`CNRELWin7.3.0`，进程 `YuanShen.exe`（实验时 pid 5824，2560×1440，手柄 / 键鼠布局都出现过）。

### 1. 干净全量扫描（v3/v6 探针）



* 扫描所有 `MEM_PRIVATE + RW` 区域（约 5.3–6.4 GB），只匹配 124 个已知角色数字 ID 的 u32；

* 探针预分配全部缓冲并把自己的内存页加入跳过表，避免 v1 那种 “扫到自己结果” 的污染；

* 一次全量扫描约 15–60 秒（取决于提交内存量），结果写入：


  * `tmp/hitsA.bin`：快照 A（2026-12-23 11:52，在场 **钟离 10000030**），3447 条命中；

  * `tmp/hitsB.bin`：快照 B（2026-12-23 12:14，切到 **夜兰 10000060** 后），3372 条命中。

### 2. A/B 差分结果



* 同一地址上 `钟离 ID → 夜兰 ID` 的 u32 变化：**0 条**；

* 钟离命中数 100 → 70，夜兰命中数 40 → 86：变化来自**切换后动态创建 / 销毁的实体与界面对象**（地址每次都不同），而不是某个固定槽位；

* 大量命中位于全角色 124 人 master 表、账号角色列表、配置表副本中，属于噪声。

### 3. 可疑结构排查



1. **0x218 步长数组（如夜兰 0x1B3D2D9B0 起 16 项、钟离 0x1B97F61F0 一带）**

* 结构里 avatarId 在 +8，内容形如 `[1, -1, avatarId, propTag, ...float...]`，是属性 Modifier 类数据；

* 用自写指针扫描 DLL（`probe_dll` v7，`tmp/ptr_scan.txt`）找到 15 个指向该数组的指针；

* 切回钟离后（实时监视 DLL v8，`tmp/watch_ptr.log`）低地址外观槽 `0x3B6A3878 → 0x1B3D2F700` **没有变化**，`0x1D37C85F8` 等指针也仍指向夜兰数组；

* 结论：**按角色缓存的属性数据，不是在场角色标志**。

1. **0x7002C340B90 / 0x7002D390950 的 4 人成对列表（娜维娅 ×2、夜兰 ×2、琴 ×2、钟离 ×2）**

* 像当前队伍快照，但第二个副本在下一状态已被释放并清零；属于短命缓冲，不可依赖。

1. **玩家存档 JSON 标记**

* 用 UID 标记在低 2 GB 搜到的是错误上报日志 JSON，不是存档；存档 JSON 在登录页不存在、进世界后标记也未命中可回溯的大字符串。

### 4. 外部资料

UnknownCheats 上 6.7 的 offset 帖确认了这代 IL2CPP 运行时类布局（`klass+0x20 = name`、`klass+0x88 = methods`、image hashtable 带 XOR 混淆等），

但**没有**现成的 `TeamManager` / `AvatarManager` 字段偏移，且对应版本是 6.7 不是 7.3，不能直接套用。



***

## 若要继续走内存路线，剩下可行的方向（按成本排序）



1. **解析运行时 IL2CPP 类结构**：用 `klass+0x20 → name` 反查 `TeamManager`/`AvatarManager` 的 `Il2CppClass`，再按 `Il2CppClass.fields` / `static_fields` 找单例与字段偏移（版本相关、对抗更新、工作量大）。

2. **Hook 切人函数 / 读实体组件**：用特征码或调用链找 `EntityActor` / `VCBaseCombat` 一类组件，读当前 LocalAvatar 的 avatarId（同样依赖版本特征）。

3. **放弃内存直读，继续优化 HUD 路径**：现有 DLL 已是进程内抓条 + Rust 模板匹配，单帧 5–6ms 量级；可继续做自适应间隔 / 多帧投票等低风险优化。

## 保留的实验资产



* `HutaoPlugin/probe_dll/src/lib.rs` + `lib_v3/v5/v6/v7_backup.rs`：探针 DLL 各版本源码（v6 两阶段差分、v7 指针扫描、v8 指针槽监视）

* `tmp/hitsA.bin`、`tmp/hitsB.bin`、`tmp/hits3.bin`：命中数据

* `tmp/ptr_scan.txt`、`tmp/watch_ptr.log`：指针扫描与监视日志

* `tmp/analyze_hits3.py`、`tmp/json_blobs/`：离线分析脚本与转储

* `HutaoPlugin/native/src/bin/avatar_probe.rs`、`inject_dll.rs`：外部探针与注入器



***

## 第二轮（2026-12-23 12:30–12:55）：IL2CPP 类结构 / 实体组件方向探测

用户选择继续走「Hook 切人函数 / 读实体组件」方向。本轮共注入 5 个新探针（v9–v14），均只读、未改动生产 DLL。

### v9：按 klass.name 反查类结构（`tmp\klass_scan.txt`）



* 全内存搜类名字符串（EntityActor / EntityAvatar / VCBaseCombat / BaseEntity / AvatarData / AvatarManager / TeamManager / EntityManager / LocalAvatar / Avatar），再搜指向这些字符串的指针并按 `klass = ptr - 0x20` 反推。

* 发现游戏 0x50000000000 起的元数据区存放**已解密的类名与方法描述**：


  * EntityActor 类描述结构在 `0x50001768A98`（+0x20 为名字指针 `0x50001768F20`，+0x80 起是一张指向模块代码的方法指针表）；

  * 另一份元数据记录在 `0x6E59E0F8`（+0x20 同样指向 EntityActor 名字）；

  * 0x67712F88–0x67713108 一带是 0x18 步长的类登记记录数组，依次能看到 Avatar / AvatarData / VCBaseCombat / EntityActor / EntityManager / TeamManager 等条目（形如 `[描述指针, 名字指针, 标志]`）。

* 但按 UC 6.7 帖的 Il2CppClass 布局（+0x00 image 指针等）校验，这些结构 +0x00 均为 0，并非 UC 描述的运行时 Il2CppClass；

* 用 `klass` 指针在堆里找对象实例，只命中元数据表自身的引用与上一轮探针释放后的残留内存，**没有找到活着的实体对象**。

### v11：用当前在场角色的 HP 值做特征定位（`tmp\hp_scan.txt`）



* 截屏确认当前大世界在场钟离、HP 33127/33127。

* 扫全内存 4 字节对齐值：f32 == 33127.0 只命中 **1 处** `0x144DAFCA8`（上下文形如 `[ptr][tag=0x17][ptr][float 33127.0][1]`，是属性 / 加成记录，不是 VCBaseCombat 本体）；uint 33127 的 65 处命中全是压缩 / 随机数据噪声（0x8167 高频字节对）。

* 随后用 v10/v12 进程内定点转储该页时，**整页已被内存分配器回收复用**（HP 记录是短命对象），说明这类数值记录生命周期很短，不能当稳定锚点。

### v13 /v14：按 UC 6.7 实体布局直接找 EntityActor / 组件（`tmp\entity_scan.txt`、`tmp\etype_scan.txt`）



* v13 条件：`+0x38`= 组件数组指针、`+0x40`= 组件数 1..200，且组件前 0x80 字节内出现 f32 33127.0 → 扫完 5.9GB，`raw_filtered≈1700 万`，HP 关联候选 **0 个**。

* v14 条件：`+0x0C==1`(AVATAR) 且 `+0x40` 组件数合法 → 命中 4000+ 直接到上限，抽样查看全是无关结构（指针 / 整数凑巧），**6.7 的字段偏移不能直接套到 7.3**。

### 本轮结论



* 「读实体组件」按旧版（6.7）公开偏移在 7.3 上**不可行**：字段偏移已变化，且类名元数据在 7.3 是定制结构（非标准 Il2CppClass 布局）。

* 继续这条线需要先 **从 0x50000000000 元数据区解析 7.3 自己的类描述 / 字段表**（或对 EntityActor 方法表 0x50001768A98+0x80 区的代码指针做反汇编定位 GetAvatarId / 切人函数）再谈 hook；工作量明显大于 HUD 路径，且每个游戏版本都可能重来。

* 生产路径（v1.0.1 HUD 方案）未受影响、未改动。



***

## 续：v16–v28（7.3 运行时 Il2CppClass 定位成功 + avatarId 全局扫描）

### 关键突破：7.3 的 Il2CppClass 布局



* 元数据区（0x50000001000 起）里的 “类记录” 地址 = **klass + 0x50**；运行时 klass 基址的 **类名字符串指针在 +0x70**，parent 在 +0xb0（低 32 位为父 klass 偏移、高位 0xFFFF）。

* 用此规则校验通过 13 个类的 klass：EntityActor 0x50001768A48、BaseActor 0x50001768F30、Player 0x50001A49730、Entity 0x5000405B1C8、ActorManagerData 0x50005013220、ActorManager 0x50005D6B7F0、AvatarInfo 0x500068B6030、Avatar 0x50006A26EF8、AvatarState 0x50006B16570、AvatarStateData 0x50006B16F90、Team 0x500072832D8、SelfTeam 0x50007283500、AvatarActor 0x50007EF1670；String klass 0x5000106C588。

* klass 结构：+0x00 image、+0x08 哈希、+0x18/+0x28 指针、+0x30 typeIndex（+0x80 重复）、+0x38 flags、+0x70 name、+0xa8 自身 ×2、+0xb0 parent、+0xd0 起虚表 / 方法代码指针数组（AvatarActor 起 +0x520 还有方法表指针）。

### v20–v24：按 klass 搜 “活对象” & FieldInfo 定位



* v20 全内存搜 klass 指针得到一批命中，但混有大量元数据表 /klass 常量比较（要按地址过滤：0x5000… 元数据、0x7FF6… 代码都要排除）。

* v20/v23 里看起来最像活实例的：ActorManager 0x70000869900（0x7000 堆，一堆 0x7000… 指针）、Player 0x70007CD91C0 / 0x70007CD9500、Avatar 0x700285E9600 等（0x7000 堆对象头为 \[klass]\[0x40/0x41]）。

* v21 全内存搜 “指向字段名字符串 'avatarId' 的指针”→ 只在 0x2322… 区找到 6 份同构的 “字段描述结构”（name/typeName/typeKlass/u32×2），是 TypeTree 式的序列化描述表（avatarData→avatarId/pos/scale/weaponData…），**不是运行时类字段表**，不能当字段偏移用。

* v24 把 13 个 klass 各 dump 0x800 字节，仍未找到可确定的 fields 数组（7.3 的 Il2CppClass 布局与公开资料不同）。

### v23–v28：avatarId 数值扫描



* v23 对活对象候选各 dump 0x800：**没有任何 10000000..10000150 的 u32**。

* v25 从 16 个种子对象做指针 BFS（3 层 / 1278 节点）：**0 命中**。

* v26 全内存统计 u32 ∈ \[10000000,10000150]：共 143 个值、数万处命中；大量分布在堆 / 元数据表（如 0x7001F000000 一带、0x24D…、0x1C7… 等，有 stride=16/32 的记录表形态；例如 0x70000A22C28 一带是 key=avatarId（0x00989686=10000006）的 Dictionary 条目）。

* v28 连拍两次全内存快照（间隔 2.5s，文件 `tmp\idsnap_v28_a.txt` / `_b.txt`，行格式 `地址 值`）：a=13266 处、b=73154 处，**同址变化 4340 条**—— 短时间内这些表大量变动（疑似当时在游戏里操作 / 开界面 / 加载），说明「同址差分」必须先做基线噪声过滤。

### 下一步



* 三态快照差分：同一状态连拍≥2 次做噪声基线；用户切角色后再拍，找「稳定地址上值从 A 变成 B（且都是合法 avatarId）」的槽位；再回溯该地址属于哪个对象 / 结构。### 切角色对照实验（v28 复跑，14:47–14:55）
- 用户配合切换：切前艾尔海森（快照 top 值 10000078，5681 处）→ 切后夜兰（10000060）。
- 切后快照 a：44,668 处命中（文件 `tmp\idsnap_v28_a.txt`）。
- 与切前快照对比：5,167 处同址值改变，翻转对 top：10000078→10000060(528)、→10000047(449)、→10000000(310)、→10000005(117)…全是成片的哈希表/记录表槽位在动，没有单一“当前角色”槽位信号。
- 同一状态 2.5s 后第二次快照暴增到 1.17 亿处（约 470MB 的表，值分布含 10000078/10000060/10000047…），探针保存逻辑无上限 → 生成 2.2GB 文本、内存一度吃紧（已删大文件，留 `idsnap_v28_b_sample.txt` 采样）。同期还发现 14:15 遗留的 python 分析脚本 `an_am2.py` 占 8GB，已 kill。
- 结论：**「数字快照同址差分」噪声过大，放弃**。改走：klass 方法表（klass+0x520 附近指针数组）反汇编 → 找 get_avatarId/切换角色相关函数 → 取字段偏移。

### v30–v37：托管堆类直方图（新能力）+ 排除（15:05–15:45）

* v30：v23 里"最像活实例"的种子 BFS → Player 实为 UnityEngine.InputSystem 的 PlayerInput 链（ControllerHelper/MapHelper…），Avatar 实为 UnityEngine.Avatar（动画）；属引擎类不是游戏数据。只有 ActorManager 0x70000869900 是真游戏对象。
* v31/v33 新工具：**托管堆类直方图**——扫 [0x70000000000,0x70040000000) 已提交内存，对每个 qword 落在 metadata 区且 klass+0x70 可读到可打印类名 → 记 (klass,name) 计数。v31: 212 regions / 5,925,079 对象 / 30,449 类（heap_v31.txt 前 400 + 过滤）；v33 全量 30,404 行（heap_v33.txt：count name klass first）。注意这个数字是"槽位"数（含对象池里的空对象）。
* 活的游戏类（v33）：NpcActor 390、QuestActor 434、GadgetActor 99、GlobalActor 3、NpcGlobalActor 1、ActorManager 1、MoleMoleILuaActorBridge 541、ActorInfoData 10、VCAvatarModel 4、VCAvatarEquipController 4、AvatarStyle 14、AvatarMaterial 9、AvatarAttachInFixedAreaData 10、VCHumanoidMove 4…
* **没有任何 AvatarActor / EntityActor / BaseActor 的活实例**。v35：用 klass+0x48 读继承链（数组：+0x18 计数，+0x20 数据）过滤 30,404 个类 → 含 EntityActor/BaseActor/LuaLogic 的只有 6 类：QuestActor、NpcActor、GadgetActor、GlobalActor、NpcGlobalActor、FGLJABGFPFL。→ 本地角色的 actor 不在 managed heap（Lua 侧/原生层）。
* v32：dump ActorInfoData×10、VCAvatarModel×4、VCAvatarEquipController×4、AvatarStyle×14、AvatarMaterial×9、AvatarAttachInFixedAreaData×10 等 → 只有配置味的值：AvatarMaterial +0x110=10000087、AvatarAttachInFixedAreaData +0x40=10000007；无当前角色，无 10000000..10000150 其它命中。
* v34：把 v28 的 528 个"10000078→10000060 切换地址"做上下文 dump：5 簇（0x1c7da2…、0x244a56e48、0x24d06b…、0x24d396…、0x24d6b1…）现在读到 0 或不可读 → 临时缓冲（切换时分配、随后释放）→ 确认瞬态，放弃。
* v36：从 VCAvatarModel / VCAvatarEquipController / MoleMoleILuaActorBridge / NpcActor / ActorManager 做 BFS（≤4 层，3000 节点，每节点 0x200 字节）：邻居全是 Unity 组件（Transform/SkinnedMeshRenderer/Animator/Material/List/Dictionary…），u32∈[10000000,10000150] 命中 0。
* v37：dump MonoAvatarMiniInfo / MonoAvatarInfoBrief / MonoAvatarBaseInfo / MonoAvatarCircleIcon / MonoAvatarFrameIcon / MonoTeamBtn / VCHeroModel / GameRoleManager / RoleCombatLocalData 等 UI 类实例 → 无 10000000..10000150 命中。
* 另：v35 过程中确认 hierarchy 数组格式 = il2cpp 数组（len@+0x18, data@+0x20），klass+0x48 即 hierarchy 指针（与 v24 观察一致）。

### 下一步候选（未做）

1. Lua 侧：MoleMoleILuaActorBridge 541 实例，沿 +0x10 / 列表字段深入，找 xLua 的 LuaState → 全局表"当前角色"。
2. 方法表路线续：klass+0x28 → 方法项（0x38 字节，+0x20=method index）→ 方法名 obfuscation（6.7 帖提到 per-method-index name obfuscation）→ 找 get_avatarId / 切换角色函数。
3. 若都不行：HUD 方案仍是已知可用的生产路径（v1.0.1）。

## v38–v60：Lua（xLua 5.3）侧 —— 已完全打通 Lua 内存结构，结论：Lua 层也没有 avatarId

- xLua 存在：LuaEnv×2（main @0x7000195F7E0 / scene @0x700063B0A80）、LuaManager×13、LuaTable×3、LuaFunction×3、lua_CSFunction 6298、MoleMoleILuaActorBridge 541（[0]@0x70012CB6540 的 +0x10=scene LuaEnv）。
- **LuaEnv+0x58 = lua_State\***（rawL）：env0 → 0x7732F758，env1 → 0x772E2D78。验证：state+0x08 的 tt=8=LUA_TTHREAD，+0x18 的 l_G 首字段是 lua_Alloc 代码指针。
- **7.3 的 Lua 结构体是“打包”布局**（Table/TString 都没有对齐填充）：
  - lua_State: +0x00 next, +0x08 tt/marked, +0x10 top, +0x18 l_G, +0x20 ci, +0x28 oldpc, +0x30 stack_last, +0x38 stack, ...
  - global_State: +0x00 frealloc, +0x08 ud, +0x10 totalbytes, +0x18 GCdebt, +0x30 strt.hash, +0x38 nuse/size, +0x40 l_registry TValue(value)，+0x48 tt(=0x45)，+0x58 allgc。
  - Table: +0x08 tt=5, +0x0A flags, +0x0B lsizenode, +0x0C sizearray, +0x10 array, +0x18 node, +0x20 lastfree, +0x28 metatable, +0x30 gclist。**Node = 0x20 字节**（i_val 16B: value@0 tt@8；i_key 16B: value@0x10 tt@0x18 next u32@0x1C）。
  - TString: +0x08 tt(0x04=短/0x14=长), +0x0B shrlen, +0x0C hash, +0x10 u(lnglen), **内容在 +0x18**。
  - TValue tt: 0x13=int, 0x03=float, 0x44/0x54=str, 0x45=table, 0x46/0x66=Lua/ C 闭包, 0x16=cfunc, 0x47/0x67=userdata(xLua 类的包装), 0x48=thread。
- 两个 env 的 globals：env0（state 0x7732F758）52 键（print/type/xlua/requireMHY/base/cast/typeof/_LOADED_MHY(空) ...）；env1（scene，state 0x772E2D78）511 键 = 大量枚举表 + actorMgr / actorData / sceneData / currSceneData / gameManager / LuaManager / singletonManager 等。
- **actorMgr @0x179CA14F0**：45 个字段；`ActorDic @0x179CA0F70` 619 键 / 269 个 actor 表（全是 Quest/Gadget/Npc，如 alias "70079"、metaPath "Actor/Quest/WQ70079"、"Actor/Gadget/Q..."，字段 configID/bornPos/uActor...）。**没有任何 avatar/player/team 键**；逐表扫 "avatar" 字段和 10000000..10000150 的数值 → 0 命中。
- **allgc 全表扫**：env0 12,211 个对象/823 表 → 唯一命中 TicksPerSecond=10000000（误报）；env1 185,864 个对象/**92,770 个表** → 区间内整数 0 命中；数字字符串（"10000060"）0 命中。
- Lua 堆里有字符串 "avatarId"（@0x784F1170，应是 xLua 反射注册的 C# 字段名），但没有任何 Lua 表以它为键（说明 Lua 脚本不读这个字段）。带 "avatar" 键的 5 张表都是传送点配置（pos/scene_id）。
- **结论**：当前操控角色的 avatarId 既不在 C# 托管堆（v30–v37 已排除），也不在 Lua 堆（v56–v60）。它是原生 C++ 侧（hk4e 引擎）的数据，il2cpp/Lua 两层都只是壳。

## v61–v64：找到 Lua 层的官方接口 `GetLocalAvatarConfigId`，直调把游戏打崩

- v61：env1 的 Lua 表 @0x179502450（ActorUtils 一大张 cfunc 表）里有 `GetLocalAvatarConfigId` → cfunc@0x14BF7DB50、`GetLocalAvatarSitEntityConfigId` → cfunc@0x14BF7E3C0。另 0x179C2B630 是枚举表：CurTeamAvatars=7、CurLocalAvatar=8。字符串池里还有 GetLocalAvatarConfigId / CurLocalAvatar / CurTeamAvatars / LocalAvatar 等名字。
- v62：0x14BF7DB50 不在 exe 模块内（VirtualQuery：allocBase 0x14B6D0000，MEM_PRIVATE），内容不是代码；是 Lua CClosure。
- v63：解析 CClosure：+0x08 tt=0x26(LUA_TCCL)、nupvalues=2；+0x18 = f = 0x7FF6B54A2DF0（exe 内的 xLua 桥接 trampoline：call 0x7ff6b54a41c0(L, 0xfff0b9d7) → call rax …）； 0x7FF6B54A2DF0 反汇编为通用 xLua“按 id 调 C# 方法”的包装器，不是简单 getter。
- v64：**在 Lua 空闲（ci==base_ci）时直接调 f(lua_State*=0x772E2D78)** → 游戏进程 11920 消失（没有写出 lua_v64.txt，崩在调用内部）。**教训：不要在自建线程里直接调用 xLua 桥接 cfunc，会崩游戏。**

## v65–v71：顺 xLua 桥接反查到数据源 —— 成功拿到 avatarId（重启后 pid 8720，模块基址仍 0x7FF6B50F0000）

- v65：`GetModuleHandleW(NULL)` 仍是 0x7FF6B50F0000（重启后基址没变）。重新 dump trampoline 0x7FF6B54A2DF0（rva 0x3B2DF0）字节一致；反汇编 lookup 0x7FF6B54A41C0（rva 0x3B41C0）：从当前 C 闭包的 upvalue 里取函数指针（tt 0x16=light C func / 0x66=CClosure → +0x18 f）。
- **关键理解**：trampoline 里的 `mov edx, 0xfff0b9d7` 其实是 `lua_upvalueindex(1)`（= LUA_REGISTRYINDEX−1 = −1001001 = 0xfff0b9d7，有符号），`0xfff0b9d6` = upvalueindex(2)。`call 0x7ff6b54a41c0(L, idx)` 取出 upvalue 的 C 函数指针 → `call rax`。不是“方法 id”。
- v66：上一会话 GetLocalAvatarConfigId 的 CClosure upvalue[0] = light C function **0x7FF6B6E94580**（rva 0x1DA4580）。反汇编它：`call 0x7FF6C1A9C680`（rva 0xC9AC680）。
- v67：0x7FF6C1A9C680 = 生成的方法 stub：查 [rcx+0xc7] 静态初始化标志 → `call 0x7FF6C4E0DA00` → eax → `lua_pushinteger(L, eax)`。
- v68：**0x7FF6C4E0DA00 = 真正的数据读取**（rva 0xFD1DA00）：
    ```
    mov rax, [0x7FF6BA7DD890]        ; → 0x5FE0090（il2cpp 全局数据区）
    cmp byte [0x7FF6BA7AA9FE], 1     ; 路径 flag（实测 0）
    je  flag1路径 (0x7FF6C0A16590, 另一套缓存结构，未用到)
    mov rcx, [rax+0x5ad0]            ; → 0x70012D3B900（IGCKGGHDHKB 实例, klass 0x50001F003B8）
    call 0x7FF6BDC40220              ; 字典查找 → 返回对象
    mov esi, [rax+0x494]             ; ← avatarId
    ```
- v69：flag=0；p1=0x5FE0090；[p1+0x5ad0]=0x70012D3B900；dump 0x7FF6BDC40220（rva 0x8B50220）反汇编 = `Dictionary<int,T>` 查找（bucket 头 + 24 字节 entry 链）。
- **v70（纯读复刻成功，不调用游戏代码）** —— 整条链：
    ```
    base = GetModuleHandleW(NULL) = 0x7FF6B50F0000
    p1   = [base+0x56ED890] (0x7FF6BA7DD890) → 0x5FE0090
    obj  = [p1+0x5ad0]                       → IGCKGGHDHKB 实例 0x70012D3B900
    key  = u32 [obj+0x230]                   → 0x8000286
    dict = [obj+0x170]                       → buckets=[dict+0x18], entries=[dict+0x20], comparer=[dict+0x28](=0)
    bucket_cnt = u32[buckets+0x18]=7, ent_cnt = u32[entries+0x18]=7
    bi    = (key & 0x7fffffff) % bucket_cnt;  first = u32[buckets+0x20+bi*4]   (其实索引 = first-1)
    entry = entries+0x20+idx*24 : { hash@0, next@4, key@8, value@0x10 }
    value = 0x70028C88C00 (klass 0x500015DE0B0 == [base+0x5715090] = ABNINHDJNFG)
    avatarId = u32 [value+0x494] = 10000060 = 夜兰 ✓
    ```
- v71：200ms 采样器（pid 8720）。t=59515ms 切角色：`10000060(夜兰) → 10000078(艾尔海森)`；key 0x8000286→0x8000284、value 指针变、klass 不变；953 次采样 fails=0 ✓。之后切枫原万叶（风）生产日志也确认 ✓。
- **静态速查（RVA 相对 base 0x7FF6B50F0000）**：0x56ED890=根指针槽；0x5715090=ABNINHDJNFG klass 槽；0x56BA9FE=路径 flag；0x3B2DF0 trampoline；0x3B41C0 upvalue 取值 helper；0x1DA4580 upvalue[0] stub；0xC9AC680 方法 stub；0xFD1DA00 getter；0x8B50220 字典查找；0xB926590 flag==1 路径。
- **已接入生产 DLL（v1.1.0）**：`native/src/avatar_mem.rs`（纯 ReadProcessMemory、klass+值域校验、失败返回 None → 回退 HUD 识别）+ `avatar_table.rs`（tools/gen_avatar_table.py 从 characters.json 生成：avatarId→名字+元素；10000005/10000007=旅行者→9）+ `settings.ini` 的 `mem_read=1`。实测注入 pid 8720：日志 `内存直读 avatarId 生效（内存快速路径）` → `当前角色: 艾尔海森（草） 置信度 1.000 内存直读` → 切人后 `当前角色: 枫原万叶（风） 置信度 1.000 内存直读` ✓

## v72（试玩角色 / 剧情临时第 5 人，2026-12-23）

- 现象：剧情战斗里队伍临时加入第 5 人，切到 TA 时灯条不变色。
- 实测（pid 10896，队伍 娜维娅/夜兰/琴/钟离 + 试玩伊涅芙）：同一条内存链路读到 avatarId = **10000903**，不是伊涅芙本体 10000116。字典 `IGCKGGHDHKB` 里 5 条 entry 都在（key 0x8001004/6/8/A + 试玩 0x8001013），链路本身通。
- 旧版 `AVATAR_ID_MAX = 10_000_400` 把 10000903 挡掉 → 返回 None → 回退 HUD；5 人布局下 HUD 不稳定（日志出现「钟离 第1行 / 夜兰 第3行 / 琴 第4行」及 0.926 的「伊涅芙 第4行」）。
- 试玩 id 来历（社区解包 GuraFoundation/YuanShenResources → ExcelBinOutput/AvatarExcelConfigData.json，2026-12-15）：`10000901 玛薇卡 / 10000902 胡桃 / 10000903 伊涅芙 / 10000904 哥伦比娅` 是本体复制行（只换 id 和展示资源 hash，skillDepotId / sideIconName 与本体一致）；10000998/999 是旅行者试玩。映射：试玩行 `sideIconName` == 本体在 data/characters.json 的 `icon` → 继承名字 + 元素；已存 `data/trial_avatars.json`。
- 修复（v1.1.1）：值域上限 → `10_000_999`；`gen_avatar_table.py` 并入 trial 行（`(10000903, "伊涅芙·试用", 3)`）；单测 `avatar_mem::tests::trial_avatar_maps_to_base_element`。
- 排查用工具：`tools/live_avatar_probe.py`（管理员运行，按同一条内存链路读当前 avatarId）。
