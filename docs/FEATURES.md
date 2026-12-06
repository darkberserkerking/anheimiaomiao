# 功能矩阵与目标：八项主功能

> 对照对象：商业软件「暗黑妙妙屋 v1.9.0」（分析见仓库外的功能分析报告）。
> 本文件先把项目目标收敛为**八项主功能**，再给出实现矩阵；避免把“有接口/有原型”说成“已交付可用”。
>
> **状态口径**
> - **逻辑层可运行**：有真实实现与单测，但可能只在库层，未接入桥/UI；
> - **接口+桩/原型**：契约或简化模型完整，真实感知、数据或执行待补；
> - **仅校验**：只做计划/参数/资源校验，不触碰游戏文件或输入；
> - **未接入**：库里有代码但桥/前端/运行进程未调用，用户无法直接使用。
>
> 基线（2026-12-06）：`main=598333b`，工作区版本 `0.1.10`；全仓 679 测试通过、clippy 无警告、CI 绿；
> 桥 59 条路由；**未发新 Release、未打新 tag**。依据仍为 `D4AutoTik_更新日志_0.5.0-1.9.1.md`，
> 范围只做本地版，剔除千岛/广场/社区/账号/会员/支付。

## 0.0 当前目标（2026-12-06 重新建立）

**目标状态：进行中**（旧目标因 20 轮上限被删除后重新建立，新一轮上限 40 轮）。

**目标**：交付可运行的本地版八项主功能——按键宏、自动巅峰盘、魔盒助手、地图导航、国服一键反和谐、
装备伤害对比、自动罗盘、工作流；功能依据更新日志，UI 依据 `docs/UI-REFERENCE.md` 与
`docs/ui-reference/` 截图（只对齐结构/控件/状态，不复制视觉素材）；剔除千岛/广场/社区/账号/会员/支付；
每项带单测、全仓 `cargo test` 与 `clippy -D warnings` 通过、代码提交 GitHub；默认只提交不发版。

**验收标准（Definition of Done）**

1. 八项功能分别达到本文件口径下的「可运行」或明确设计口径（如反和谐“仅校验”）并接入运行路径（桥/UI）；
2. 每项有对应单测；全仓 `cargo test --workspace` 与 `cargo clippy --workspace --all-targets -- -D warnings` 通过；
3. UI 页面结构、控件行为与状态反馈对齐 `docs/UI-REFERENCE.md`（不追求像素级一致，不复制图标/色值/动画/音效）；
4. 本地版不含千岛/广场/社区/账号/会员/支付入口，不发起外部业务请求；
5. 代码已推送到 GitHub；未发新 Release、未打新 tag（除用户另行确认发版）；
6. 日志未写清的细节记录在“待确认”，不臆测实现，待确认后补齐。

**当前基线（2026-12-06 收尾验收）**：`main = 6a3bc2c`；cargo 测试 **776 通过 / 39 个测试目标**；
`clippy --workspace --all-targets -D warnings` 通过；桥 **131 条路由**；前端模型单测 **56 通过**；
八项功能全部「可运行」并接入桥/UI；**未发版、未打新 tag**（最新 tag 仍为 v0.1.10）。
**进度**：P1–P4 主路径均已完成并完成收尾验收；剩余为实机适配/外部依赖与 §0.2 待确认项，不影响本地版运行。

## 0. 八项主功能目标与现状

| # | 功能 | 逻辑层现状（代码） | 运行/UI 接入 | 主要缺口 | 计划 |
|---|---|---|---|---|---|
| 1 | 按键宏 | **可运行**：时间线/调度器/回放/校准/智能战斗/急停（`macro` crate） | 桥 `/api/macro/run|status|stop`；方案接口 `/api/macro/scheme/*` + 前端宏方案面板（**连招循环拟人节奏/录制跳转/排序、导出 JSON**）、**右侧策略配置列**、自动能力 6 卡 + 技能策略 6 槽；全局热键注册/分发（`/api/hotkey/*`，含 all-stop 急停）+ 设置页热键 UI；**键鼠录制钩子（`/api/record/*`）+ 前端录制面板（导出方案一键载入宏方案）** | 回放真实注入验证、手柄/G HUB；热键与真实键鼠捕获需非沙箱环境人工复测；策略配置后端联动 | P1 |
| 2 | 自动巅峰盘 | **可运行（规划/演练/校准/点亮识别/盘框自动定位/HUD）**：邻接贪心、校准持久化、盘框自动校准、点亮识别、HUD 状态卡与让位（`paragon_api.rs`、`paragon_vision.rs`、`paragon_hud.rs`） | 桥 `/api/paragon/*`（含 auto-calibrate/hud）+ **前端巅峰盘页（含新手教程弹窗）** | 节点文字识别、D2Core 导入、真实点盘实机确认、HUD 小窗/后台输入 | P4 |
| 3 | 魔盒助手 | **可运行（自动嬗变状态机 + 真实槽位识别）**：槽位顺序/动画等待/重试/跳过占用识别；13 项功能卡（1 可用 + 12 待接入） | 桥 `/api/magicbox/*`、`/api/vision/slots` + **前端魔盒页（8 扇区轮盘/分页指派/功能库页签/常驻菜单/自动嬗变/真实点击确认）** | 真实点击执行（已按识别坐标接入，实机确认取回方式）、其余 12 项功能、拖拽指派、呼出键录制、常驻菜单联动、HUD 进度 | P2 |
| 4 | 地图导航 | **可运行（数据/搜索/A*/点击行走/人物定位/到站重规划）**：离线数据、A*、逐步点击、颜色标记定位与卡住重规划（`map_walk.rs`、`map_localize.rs`） | 桥 `/api/map/*`、`/api/overlay/beacon` + **前端地图页（地图指引/箭头指引双页签、信标、图层、路径、行走方式、定位导航、罗盘/狂潮）** | 大地图缩放平移、指针寻路节点、蠕虫地图自动切区域、按住行走模式 | P3 |
| 5 | 国服一键反和谐 | **可运行（计划/备份/应用/回滚框架）**：战网启动参数 + WTF OverrideArchive 计划与备份（`anti_censor_api.rs`）；不内置资源 | 桥 `/api/anticensor/*` + **前端反和谐页（状态标签/当前值/风险确认/计划/应用/备份回滚）** | 启动参数具体值、资源替换规则（**待确认**）；资源文件级替换/校验和待补 | P4 |
| 6 | 装备伤害对比 | **可运行（权重模型 + tooltip OCR 解析）**：词缀单位/关键词权重、条件触发单独参考、历史 50 条；OCR 文本解析词条（`tooltip_parse.rs`） | 桥 `/api/damage/*`（含 `parse-tooltip`）+ **前端对比页（监听开关/计算过程/截图识别填充/基准/历史/HUD 悬浮卡）** | 悬停自动触发的热键、角色面板采集、真实伤害乘区模型、属性差异 HUD | P2 |
| 7 | 自动罗盘 | **可运行（识别 + 跟随 + 切出暂停/HUD/热键 + 狂潮演练）**：颜色识别、前进/转向/到站/卡住脱困、前台暂停、HUD 状态卡、`compass-toggle`；地狱狂潮步骤状态机（`auto_compass.rs`、`compass_hud.rs`、`helltide.rs`） | 桥 `/api/compass/*`、`/api/helltide/*` + **前端地图页罗盘/狂潮区块** | 真实移动实机确认、狂潮真实识别与宏方案绑定、波次/步骤胶囊外显、与宏/导航共享配置 | P3 |
| 8 | 工作流 | **可运行**：15 节点、校验/dry-run/条件/循环/断点/禁用/从选中/回边、调试日志、CLI | 桥端 CRUD/校验/dry-run/运行/停止/状态接口（`workflow_api.rs`）；**前端工作台已接桥**：画布拖拽/节点属性/连线/校验/演练/运行/状态轮询/本地日志 | 调试时间线可视化、节点参数表单细化、子程序端口（IR 待确认） ；**工具栏（启用/撤销重做/导入/导出/整理）+ 底部状态栏 + 画布平移/缩放/锁定** | P1 |

### 0.1 后续计划（按依赖分四阶段，每项单独 commit、不发版）

- **P1 宏 + 工作流打通**：桥端工作流存储/校验/运行/停止/调试接口 + 前端画布编辑器接桥；
  宏方案持久化与工作台全量接桥、全局热键（RegisterHotKey）与真实录制钩子（键盘/鼠标低级钩子，含左键禁用规则）、急停接全局通道。
- **P2 装备伤害对比 + 魔盒助手**：词条解析（离线词缀/暗金数据驱动）→ 伤害模型（条件触发单列）→ 属性面板 OCR → 对比 HUD/基准；
  自动嬗变工作流节点 + 背包/魔盒区域识别 + 循环/动画防护 + HUD 进度/通知/启停热键。
- **P3 地图导航 + 自动罗盘**：大地图视图/图层/人物定位/网格与 A*/点击行走执行/指针寻路节点/蠕虫地图；
  箭头颜色识别 + 跟随控制器 + HUD 步骤胶囊 + 地狱狂潮活动状态机（复用导航与宏）。
- **P4 自动巅峰盘 + 国服一键反和谐**：盘面数据模型/识别/规划/执行/校准/HUD；
  反和谐先交付与规则无关的「计划 → 校验 → 备份 → 原子替换 → 回滚」框架与 dryRun，规则待确认后接入。
- **横向**：接口风格与桥一致（`ok/error` 信封、`confirm:true`、仅绑 127.0.0.1）；每项单测；AOCI 同步；待确认项不臆测。

### 0.3 UI 参考（2026-12-06 用户提供截图）

原版界面截图已归档到 `docs/ui-reference/`，逐功能的界面结构、控件清单、待打磨点与本地化差异见
[`docs/UI-REFERENCE.md`](UI-REFERENCE.md)。仅作结构/交互参考：不复制图标/色值/动画/音效；
会员、云同步、工作流广场、千岛、社交、账号相关入口在本地版隐藏或移除。覆盖页面：
按键宏、自动巅峰盘（含使用教程）、魔盒助手、地图导航（地图/箭头指引）、国服一键反和谐、
装备伤害对比、工作流编辑器、战利品筛选（装备域相关）；自动罗盘复用地图导航页 + 运行 HUD。

**UI 复刻目标**：页面结构、控件行为与状态反馈对齐即可，不追求像素级一致；各功能内部细节按
`docs/UI-REFERENCE.md` 第 9 节的打磨顺序逐步完善。

### 0.2 待确认（日志未给足细节/外部依赖）

1. 国服一键反和谐：具体资源文件与替换规则；2. 自动巅峰盘：盘面/节点/连接数据来源；
3. 自动罗盘：地狱狂潮步骤、波次与供奉规则；4. 伤害对比：伤害公式系数与条件触发口径；
5. 手柄宏/虚拟手柄/G HUB 租约（外部驱动）；6. 子程序函数式端口的 IR 形态；
7. 录屏 MP4、按需下载资源包的参数与包结构；8. 排除项：千岛/广场/社区/账号/会员/支付；
9. 自动巅峰盘：节点文字识别与 D2Core 构筑链接格式；10. 自动罗盘：真实移动执行方式（按键/点击/步长）与狂潮识别区域；
11. 魔盒助手：真实背包区域与取回方式、其余 12 项功能细节；12. 真实键鼠捕获/热键注册需非沙箱环境人工复测（环境依赖）。

## 1. 按键宏（`anhei-miaomiao-macro` + `anhei-miaomiao-input` + `anhei-bridge`）

| 能力 | 实现位置 | 状态 |
|---|---|---|
| 宏方案（游戏×职业、多方案切换） | `crates/anhei-miaomiao-domain/src/scheme.rs`（类型）、`macro/src/lib.rs`（装配） | 可运行 |
| 技能槽与键位/手柄映射 | `crates/anhei-miaomiao-domain/src/scheme.rs`（`SkillSlot`） | 可运行 |
| 循环时间线 + 定时施放（血量阈值/抖动/独立执行） | `crates/anhei-miaomiao-macro/src/timeline.rs`、`scheduler.rs` | 可运行 |
| 智能战斗（检测半径、最少怪数、走位/闪避决策） | `crates/anhei-miaomiao-macro/src/smart_combat.rs`、`domain/src/scheme.rs` | 可运行（决策层；感知来自视觉域） |
| 拟人化节奏与延迟剖面 | `crates/anhei-miaomiao-macro/src/scheduler.rs` | 可运行 |
| 急停（CTRL+F12，逆序 cleanup、释放按键） | `crates/anhei-miaomiao-input/src/emergency_stop.rs`、`lib/src/interface/emergency_stop.rs` | 可运行 |
| F9 技能栏校准 | `crates/anhei-miaomiao-macro/src/calibration.rs` | 接口+桩（依赖技能栏识别） |
| 输入后端 Standard / Mock / 驱动 | `crates/anhei-miaomiao-input/src/{backend_trait,standard,mock}.rs`、`platform/src/input` | Standard 可运行；Interception/kmhid 为 feature 门控桩 |
| 宏计划执行（点击/按键/等待/移动 + 进度） | `crates/anhei-bridge/src/macro_plan.rs` | 可运行（真实输入需 `confirm:true`） |

与原版的差异：**没有**会员资格校验、没有 G HUB 共享输入、没有内核驱动交付；
所有输入都在用户态完成，后台输入与驱动级注入不做。

## 2. 视觉识别（`anhei-miaomiao-vision` + `anhei-bridge`）

| 能力 | 实现位置 | 状态 |
|---|---|---|
| `VisionBackend` / `OcrEngine` / `TemplateMatcher` 契约 | `crates/anhei-miaomiao-vision/src/{backend_trait,ocr,template,yolo}.rs` | 可运行（trait + Stub） |
| 录制回放（离线复现识别结果） | `vision/src/recorder.rs` | 可运行 |
| worker 状态机（standby → warmed → supervising） | `lib/src/infrastructure/vision_client/runtime.rs` | 可运行 |
| 真实抓屏（GDI → BMP） | `crates/anhei-bridge/src/win.rs` | 可运行（Windows） |
| **WGC 窗口抓屏** | `crates/anhei-bridge/src/wgc.rs` + `engine=wgc` | **可运行**：D3D11 + WinRT 帧池，按窗口标题抓取；路径含非 ASCII 时系统拒绝 |
| BMP 解码（24/32 位、行对齐） | `crates/anhei-bridge/src/bmp.rs` | 可运行（零依赖，含 3 个单测） |
| **截图模板匹配（端到端）** | `crates/anhei-bridge/src/match_template.rs` + `/api/vision/find` | **可运行**：抓屏→解码→ZNCC，返回坐标与置信度；模板放 `data/templates/` |
| **取色 / 区域质心** | `crates/anhei-bridge/src/pixel_ops.rs` + `/api/vision/color`、`/api/vision/centroid` | **可运行**：颜色观察者与点击目标定位的感知原语（含容差与命中数） |
| 屏幕尺寸/窗口查询 | `anhei-bridge` `/api/health`、`/api/windows` | 可运行 |
| **OCR（Windows 原生，默认）** | `crates/anhei-bridge/src/ocr_win.rs` + `/api/vision/ocr` | **可运行**：`Windows.Media.Ocr`，内存位图直识，返回行/词与包围盒 |
| **OCR（PP-OCRv6 + MNN，可选）** | `ocr_mnn.rs`、`mnn.rs`、`mnn_shim/` | **可运行**：`ocrEngine=mnn|auto`；模型与 MNN.dll 由用户自备，缺失时自动回退并给原因 |
| **GPU 模板匹配（D3D11 计算着色器）** | `crates/anhei-bridge/src/gpu_match.rs` + `gpu_match.hlsl` | **可运行**：`backend=cpu/gpu/auto`，设备不可用回退 CPU |
| 颜色匹配 | 同上 | 接口+桩 |
| 专项识别器（技能栏/巅峰盘/拾取/Tooltip） | `lib/src/application/*` 消费视觉结果 | 逻辑可运行，感知为桩 |

与原版的差异：原版用 Windows Graphics Capture + MNN PP-OCRv6 + D3D11 覆盖层；
本项目保留同构契约，**不内置模型权重**，真实后端可按 trait 替换。

## 3. 游戏内自动化（`anhei-miaomiao-lib/src/application`）

| 能力 | 文件 | 状态 |
|---|---|---|
| 自动罗盘 / 箭头寻路 | `auto_compass.rs`、`arrow_nav.rs` | 决策函数可运行；感知（箭头颜色）与闭环执行未接入 |
| 自动攻击 | `auto_attack.rs` | 可运行（目标选择 + 施放决策） |
| 智能拾取 | `smart_pickup.rs` | 可运行（白名单 + 名称匹配） |
| 战利品筛选 | `loot_filter.rs` | 可运行（词缀目录 + 条件匹配 + 分解/入库/出售判定） |
| 自动巅峰盘 | `paragon.rs` | 原型：浅层贪心选点（示例盘面）；盘面识别/执行/HUD 未做 |
| 蠕虫巡游 | `worm_tour.rs` | 可运行（路线巡游状态机） |
| 伤害对比 | `damage_compare.rs` | 原型：词缀上限求和启发式；真实伤害模型/装备识别/HUD 未做 |
| 截图 / 录屏 | `capture_tool.rs` | 截图可运行（经桥抓屏）；**录屏 MP4 未实现** |
| 魔盒助手 | `magic_box.rs` | 原型：功能注册 + 脚本白名单；自动嬗变流程未做 |
| 鼠标连点器 | `clicker.rs` | 可运行（桥 `/api/tool/clicker/*`，dryRun 已验证） |
| 反和谐 | `anti_censor.rs` | 仅校验：只生成计划与校验，不改写游戏文件 |
| TTS 播报 | `tts_stream.rs` | 接口+桩（本地回退文案） |
| 最近背包装备 | `recent_inventory_item.rs` | 可运行（解析缓存） |

与原版的差异：原版把上述能力与会员权益、云端数据（词缀/地图/事件）、千岛交易绑定；
本项目全部去商业化，数据走 `data/offline/`。

## 4. 工作流（`anhei-miaomiao-workflow` + `anhei-miaomiao-lua`）

| 能力 | 实现位置 | 状态 |
|---|---|---|
| IR 执行器（节点、连线、分支、变量） | `crates/anhei-miaomiao-workflow/src/ir.rs` | 可运行 |
| 执行引擎与观察器去抖 | `workflow/src/runner.rs`、`observer.rs` | 可运行 |
| 演练模式（零副作用） | `workflow/src/runner.rs`（dry-run） | 可运行 |
| 节点注册表与校验 | `workflow/src/lib.rs`、`templates.rs` | 可运行 |
| 本地模板 | `workflow/src/templates.rs` | 可运行 |
| Luau 三环境沙箱（魔盒/工作流/定时） | `crates/anhei-miaomiao-lua/src/*` | 可运行（能力白名单；定时环境零能力） |
| 脚本 API（input/mouse/macro/vision/notify） | `lib/src/application/lua_callbacks.rs`、`scripts/api/*.luau` | 可运行 |
| MCP 回环（127.0.0.1，写操作二次确认 + 审计） | `lib/src/application/mcp_server.rs` | 可运行 |
| 云端方案 / 分享码 / 付费解锁 / 官方模板 | — | **按设计不存在**（去商业化） |
| 独立 exe 导出 | `sprite-shell`（壳） | 仅骨架 |

与原版的差异：原版工作流市场、云端同步、订阅、密码锁全部移除；只保留纯本地编排。

## 5. 系统（`anhei-desktop` + `anhei-bridge` + `anhei-miaomiao-store` + 平台层）

| 能力 | 实现位置 | 状态 |
|---|---|---|
| 桌面外壳（静态托管 + 拉桥 + 开浏览器） | `crates/anhei-desktop/src/main.rs` | 可运行（本版本新增） |
| 本机回环桥（健康/状态/截图/点击/宏） | `crates/anhei-bridge/src/main.rs` | 可运行 |
| 来源白名单 + confirm 二次确认 + 请求体上限 | `crates/anhei-bridge/src/http.rs` | 可运行 |
| 本地存储（原子写 tmp→rename、按路径锁、容错反序列化） | `crates/anhei-miaomiao-store/src/json_store.rs` | 可运行 |
| 命令信封与事件白名单 | `crates/anhei-miaomiao-lib/src/interface/*` | 可运行 |
| 启动计划与日志（`[日期][时间][级别][模块]`） | `lib/src/interface/app_setup.rs` | 可运行 |
| 离线数据快照（1762 地名 / 59 POI / 事件时间表） | `crates/anhei-miaomiao-offline`、`data/offline` | 可运行 |
| 手柄诊断（拓扑/驱动/HidHide/虚拟手柄） | `crates/gamepad-probe` | 可运行（无驱动时优雅降级并写恢复 JSON） |
| **覆盖层 HUD（GDI）** | `crates/anhei-bridge/src/overlay.rs` + `/api/overlay/*` | **可运行**：置顶/点击穿透/分层透明，DPI 感知 |
| **D3D 绘制/标注** | `crates/anhei-bridge/src/overlay_d3d.rs` + `/api/overlay/draw` | **可运行**：D3D11 离屏 + Direct2D 画框/线/十字/圆/文字；失败回退 GDI |
| **HUD 胶囊** | `crates/anhei-bridge/src/overlay_d3d.rs` + `/api/overlay/hud` | **可运行**：圆角胶囊 + 两行文本 + 进度条；失败回退 GDI |
| **血条识别** | `crates/anhei-bridge/src/healthbar.rs` + `/api/vision/healthbar` | **可运行**：按整条血条算填充比例，残血标记；纯函数可单测 |
| **信标箭头** | `crates/anhei-bridge/src/beacon.rs` + `/api/overlay/beacon` | **可运行**：方向箭头 + 距离标签 + 5 码收起 + 颜色/多槽位 |
| **鼠标移动四方式** | `crates/anhei-bridge/src/move_path.rs` + `/api/move/path` | **可运行（路径已验证）**：瞬间/滑行/螺旋/环绕，支持 dryRun |
| **输入后端诊断** | `crates/anhei-bridge/src/drivers.rs` + `/api/input/backends` | **可运行**：SendInput 可用性 + Interception/kmhid 驱动存在性；不含注入实现 |
| 托盘、全局热键注册（系统级） | `anhei-miaomiao-platform` | 接口+桩（需窗口宿主） |
| 账号 / 会员 / 权益租约 / 埋点 / 自动更新 | — | **按设计不存在** |

## 6. 感知 → 决策 → 执行闭环（`anhei-runtime`）

| 能力 | 实现位置 | 状态 |
|---|---|---|
| 轮询视觉命中并决策 | `crates/anhei-runtime/src/lib.rs`（`run` + `BridgeClient`） | 可运行（可用假客户端完整测试） |
| 真实桥客户端 | 同上 `HttpBridge`（`/api/vision/find`、`/api/click`） | 可运行（只连 127.0.0.1） |
| 演练模式 | `Config.dry_run` | 可运行：只累计动作、不点击 |
| 熔断与上限 | `maxActions` / `maxErrors` / `duration` | 可运行 |
| 命令行 | `crates/anhei-runtime/src/main.rs` | 可运行（`--config` 或 `--template`） |

与原版的差异：原版把"感知→决策→执行"写在游戏内的自动罗盘/自动攻击里，并与会员权益绑定；
本仓库把它做成可独立运行、可测试的本地闭环，任何模板/区域都能驱动。

## 7. 测试与门禁

- `cargo test --workspace`：领域、存储、输入、视觉、宏、Lua、AI、工作流、平台、集成层、AOCI、
  桥与桌面外壳的单测/集成测试。
- `cargo run -p anhei-miaomiao-aoci -- verify`：索引结构与基线校验（0 错误）。
- `frontend`: `tsc --noEmit && vite build`。
- 集成测试含 `command_scan`（扫描被删命令族与端点字符串，守住去商业化边界）、
  `data_contract`（离线数据契约）、`macro_smoke`、`loot_filter_smoke`、`offline_contract`。
