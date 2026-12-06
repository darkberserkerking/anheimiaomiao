# 更新日志

本仓库遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/) 与
[语义化版本](https://semver.org/lang/zh-CN/)。

**规则：每次改动都要在这里留下记录。** 未发布的内容写在 `[Unreleased]` 下，
发版时把它改成版本号并补上日期；分类固定用：新增 / 变更 / 修复 / 移除 / 安全。

## [Unreleased]

### 新增

- **工作流调试日志 TXT（复刻原版 1.8.1）**：`anhei-runtime` 每次运行写
  `workflow-logs/run-<UTC时间>-<pid>.txt`，逐轮记录 CONFIG / HIT / CLICK / DRY / MISS / ERR
  与最终 `stop=... actions=... misses=... errors=... elapsedMs=...`；运行结束按最新 50 份滚动清理。
  CLI 新增 `--log-dir DIR` 与 `--no-log`（默认写当前目录下 `workflow-logs/`）。
- **窗口控制与失焦自动拉回（复刻原版 1.7.13）**：桥新增 `GET /api/window/foreground`、
  `POST /api/window/topmost`（置顶 / 取消置顶）、`POST /api/window/activate`（还原并拉到前台）；
  `anhei-runtime` 新增 `--pull-back TITLE`：运行中前台被其它窗口抢走时自动拉回，
  限频 2 秒，日志写 `PULLBACK` 行。
- **找图/等图稠密尺度 + 命中元数据（复刻原版 1.7.0/1.7.1）**：
  `POST /api/vision/find` 默认开启稠密尺度阶梯（主尺度 ±18% 五档：0.82/0.91/1.0/1.09/1.18），
  跨尺度按中心距离去重；`multiScale:false` 保持旧单尺度行为。响应新增
  `algorithm`（`zncc-multiscale` / `zncc`）、`scale`（实际匹配尺度）、`maxScore`（未命中时的实测最高分）、
  `centerX/centerY`、`matchWidth/matchHeight`；命中坐标仍是匹配框中心点。
- **OCR 预热与文字位置输出（复刻原版 1.0.1/1.1.14/1.7.0）**：
  `POST /api/vision/ocr/warmup` 预热 Windows OCR 引擎与 MNN 管线（模型齐全时），
  `GET /api/vision/ocr/status` 新增 `warmed`；`/api/vision/ocr` 响应新增 `found`、`lineCount`，
  每行新增 `centerX/centerY`（文字位置，可直接接鼠标点击）。

- **等待节点双出口（复刻原版 0.9.3/1.0.1/1.7.0）**：`POST /api/vision/wait`，
  支持 `kind=ocr|image|color`、`mode=appear|disappear`、`timeoutMs/intervalMs`；
  OCR 支持多关键词（逗号/换行分隔，`=` 前缀表示全等）；响应返回 `hit`（等待是否达成）
  与 `found`（本次找到/未找到）两条信号，以及 `attempts/elapsedMs/detail`。

- **多点取色与红色按钮检测（复刻原版 0.9.3/1.5.0/1.6.3）**：
  `POST /api/vision/colors` 一次最多 64 点取色（`points:[[x,y],…]` 或 `[{x,y}]`）；
  `POST /api/vision/red-buttons` 在区域内检测红色按钮连通块，返回每颗的包围盒、中心点、
  像素数与填充率，参数 `minArea/maxSize/maxCount/minRed/redDominance` 可调。

- **JSON 解析节点（复刻原版 1.7.0）**：`POST /api/json/pick` 按路径 `a.b[0].c`（`$` 或空为根）
  从任意 JSON 取值，返回 `found/type/value`；取不到时 `ok=true + found=false + reason=unparsed`
  （对应"未解析"出口，不打断流程）。

- **工作流时间与触发能力（复刻原版 0.9.3/0.9.4/1.6.2）**：
  `timing.rs` 新增 `random_delay_ms`（延迟节点随机区间，0..60s 收敛）与 `TriggerLimit`
  （按次数 / 无限 / 定时停止，`Observer::with_limit` 接入视觉触发）；执行器新增
  `delay`（随机延迟节点）、`timerStart`/`timerStop`（计时开始/停止，输出 `elapsedMs`）节点，
  IR schema 的 `kind` 枚举同步补齐 `visionFindImage/condition/loop/delay/timerStart/timerStop`。

- **文本模板与文本转数字节点（复刻原版 1.6.2/1.6.8）**：`text.rs` 新增
  `render_template`（`{a} {b} {t}` 占位符，缺失变量保留原样）与 `extract_first_number`
  （忽略千分位逗号、支持负号与小数）；执行器新增 `textTemplate`（可接上游文本到 `{t}`）
  与 `textToNumber`（输出 `value/found`，无数字走未找到）节点。

- **文本输入节点（复刻原版 1.6.1）**：输入层 `InputBackend::type_text(text, intervalMs)`
  （Mock/Standard 记录文本用于审计，`utf16_units` 覆盖中文/英文/符号/表情代理对）；
  执行器新增 `textInput` 节点（文本可来自配置或上游 `text`，字符间隔 ≤500ms），
  IR schema 的 `kind` 同步加入 `textInput`。

- **桥端 Unicode 文本键入（复刻原版 1.6.1 文本输入的系统输入通道）**：
  `POST /api/input/text` 用 `SendInput(KEYEVENTF_UNICODE)` 逐码元键入中文/英文/符号/表情，
  字符间隔 ≤500ms、单次 ≤1000 字符；`dryRun:true` 只换算码元不发送，便于调试与自动化断言。

- **工作流调试能力（复刻原版 1.6.3）**：`DebugLog` 记录节点进入/退出/跳过/断点/错误与
  相对时间线（`at_ms`），支持关键字过滤（节点/状态/类型/详情）与 `node_at(seq)` 定位；
  执行器新增「禁用节点」（条件节点禁用后不猜走向，其它节点直通下游）、「断点」（执行到该节点前
  受控暂停，`RunStatus::Paused` + `paused_at`）、「从选中节点运行」（`run_from`）。

- **自由回边重试上限（复刻原版 1.7.0「自由回边终态」）**：`WorkflowEdge` 新增
  `backEdge` / `maxRetries`（0 = 不限）；执行器统计回边经过次数，超过上限时丢弃该回边、
  记录 `retry-limited` 状态，循环正常收尾而不是靠步数上限兜底；schema 同步补充边字段。

- **鼠标滚轮 + 执行节奏（复刻原版 1.2.2「滚轮动作」、1.3.4「兼容模式」、1.2.6「1ms 极速」）**：
  输入层新增 `mouse_wheel` 与 `InputEventKind::Wheel`（Mock/Standard/录制/回放全链路支持）；
  时间线新增 `TimelineAction::MouseWheel`（`wheelUp/wheelDown` 映射 ±120）；调度器新增
  `ExecutionMode`（Compat = 8ms / Turbo = 1ms，`set_execution_mode` + `tick_ms`），tick 下发滚轮。

- **键鼠录制回放时序引擎（复刻原版 1.0.0/1.2.6「按原时序回放」）**：
  `ReplayPlan` 将录制事件按速度缩放并归零时间轴，提供 `schedule()`/`next_due()`/`play()`
  与 `apply_event`；`play` 按事件间隔调用注入 sleep，事件前后都可取消（取消随时生效），
  支持按键/鼠标点击/移动/滚轮/释放全部。

- **按住跨循环（复刻原版 1.2.6「按住步骤跨循环保持按住」）**：调度器新增
  `set_loop_enabled`，时间线跑完后回到起点重新计时；期间按下的键不主动释放，
  引导类技能（如旋风斩）跨循环保持按住；循环默认关闭以保持既有单趟语义，显式开启。

- **后台输入（复刻原版 1.3.3/1.5.0）**：`POST /api/input/background` 通过
  `PostMessage` 向目标窗口投递键鼠消息（不要求窗口在前台）；前置校验窗口必须存在、可见且
  未最小化，条件不满足**明确拒绝且不回退前台**；键盘用扫描码 + 按下/抬起 lparam，
  鼠标用客户区坐标（左/右/中键）；真实输入必须 `confirm:true`。

- **HUD 捕获保护开关（复刻原版 1.0.0）**：`/api/overlay/hud` 与 `/api/overlay/draw` 新增
  `hideFromCapture`；开启后对覆盖层窗口调用 `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`，
  抓屏/录屏看不到 HUD 但屏幕上仍可见；状态机避免重复调用，D3D 与 GDI 回退两条路径都支持，
  响应返回 `captureProtected`（失败带 `captureError` 但不影响绘制）。

- **HUD 跟随窗口 / 前后台隐藏（复刻原版 0.9.7 / 1.1.0）**：新增
  `POST /api/overlay/follow`、`/api/overlay/follow/stop`、`GET /api/overlay/follow/status`；
  D3D 覆盖层缓存最近一帧并用 `reposition` 平移（不重绘）；跟随线程每 250ms 根据目标窗口矩形
  与前台标题决策 Move/Show/Hide，`hideWhenUnfocused`（默认 true）在目标失焦或消失时隐藏 HUD，
  回到前台/窗口恢复后重新显示。

- **HUD 胶囊堆叠与出入场动画（复刻原版 0.9.7 / 1.1.0）**：新增
  `POST /api/overlay/hud/stack`（最多 8 条胶囊，按 id diff）；`hud_stack.rs` 维护进入/可见/退场
  三阶段与堆叠槽位，入场从上方滑入淡入、退场向上滑出淡出，退场中的胶囊不占位；D3D 侧新增
  `draw_hud_stack` 一帧绘制多行（避免逐条闪烁），动画结束后按最终状态补画一帧，避免退场残影；
  支持 `hideFromCapture`。

- **工作流状态卡（复刻原版 1.4.0）**：新增 `POST /api/overlay/workflow-card`
  `{workflow, node?, status, progress?}`，运行/暂停时在 HUD 顶部显示工作流名称、当前执行节点与
  运行状态（含进度条），完成/失败/停止后自动隐藏；新增 `POST /api/overlay/hud/yield`
  `{active, owner?}` 实现「被更高优先级 HUD（原版为巅峰盘）占用时让位，释放后恢复」，
  `GET /api/overlay/workflow-card/status` 可查询显示/让位状态。

- **热更数据 + 本地缓存回退（复刻原版 1.7/1.9 日程与节点热更）**：新增 `hotfix.rs` 与
  `POST /api/hotfix/resolve` `{name, remote?, builtin?, persist?, cacheDir?}`：来源优先级
  服务端 > 上次缓存 > 内置默认；缓存写入用「临时文件 + 原子替换」，损坏缓存按不存在处理；
  `GET /api/hotfix/cache?name=...` 查询缓存（版本/时间/路径）。名字白名单防路径穿越。

- **鼠标连点器（复刻原版 1.7 工具箱连点器）**：新增 `clicker.rs` 与
  `POST /api/tool/clicker/start|stop`、`GET /api/tool/clicker/status`：
  左右/中键、点击间隔 1ms~60s、单击/按住两种模式、按住触发键（`holdTrigger`+`triggerVk`）、
  仅游戏前台运行（`foregroundOnly`+`title`）；停止时若处于按住模式会补发鼠标释放。
- **截图保存复核**：`POST /api/capture`（GDI）与 `GET /api/window/capture`（WGC）本就落盘 BMP，
  本轮实机复核通过（1440×900、5.18MB、`BM` 文件头），录屏 MP4 暂未实现。

- **HUD 空闲刷新优化（复刻原版 0.9.1/0.9.4/0.9.5「降低 HUD 空闲刷新开销」）**：
  新增 `frame_dedupe.rs`；D3D 绘制/单胶囊/胶囊堆叠在「位置 + 尺寸 + 像素」与上一帧完全相同时
  跳过窗口提交，响应新增 `presented:false`；`hide` 会清空帧签名，避免隐藏后同内容无法重新显示；
  跟随平移 `reposition` 始终提交（位置变化必须重绘）。

- **工作流桥接口（P1：让工作流可用）**：新增 `/api/workflow/list|get|save|delete|validate|dry-run|run|stop|status`；
  本地存储 `data/workflows/*.json`（原子写、名称白名单）；运行器复用 `anhei-miaomiao-workflow`，
  视觉适配器用本机截图 + OCR/模板匹配，输入适配器走 SendInput；`run` 异步执行并可在
  `/api/workflow/status` 查看 entered/通知/错误，`/api/workflow/stop` 协作式中断；支持 `startNode`、
  `mode:normal|dry`，真实输入仍需 `confirm:true`。

- **工作流编辑器接桥（P1：前端可用）**：`WorkflowEditor` 从桥加载/保存本地工作流
  （`/api/workflow/list|get|save|delete`），画布支持节点拖拽与选中，面板可增删节点、配置连线、
  编辑节点 JSON 与名称/类型；工具栏提供 校验/演练/运行一次/停止，右侧轮询展示运行状态
  （entered/lastDelta/通知/错误）与本地调试日志；不含云端同步/工作流广场/会员入口。
  画布模型抽到 `workflowModel.ts`（编辑态↔IR、默认配置、自动布局、id 去重、连线校验）。

- **宏方案桥接口 + 前端面板（P1）**：新增 `/api/macro/scheme/list|get|save|delete|run|stop|status`；
  方案存 `data/macro/*.json`（原子写、名称白名单）；运行复用 `anhei-miaomiao-macro` 的
  `Scheduler`（时间线/定时动作/循环、兼容 8ms / 极速 1ms），输入走 SendInput，`dryRun:true`
  改用 MockBackend 只演练不注入。前端新增「宏方案（时间线）」面板：方案列表/加载/保存/删除、
  连招步骤与定时动作编辑、方案名/启用/技能槽键、整份方案 JSON 高级编辑、运行/停止/状态
  （tick/动作数/最近事件/错误）；原有快速步骤区保留。

- **全局热键（P1）**：新增 `hotkeys.rs` 与 `/api/hotkey/register|unregister|list`；
  使用 `RegisterHotKey`（`MOD_NOREPEAT`）+ 隐藏窗口消息循环接收 `WM_HOTKEY`，动作限定为本地安全动作
  `macro-stop / workflow-stop / clicker-stop / all-stop`；`all-stop` 会同时请求停止宏方案、工作流、
  连点器并补发按键释放（急停）。热键文本支持 CTRL/ALT/SHIFT/WIN + A–Z、0–9、F1–F12 与常用键；
  注册失败返回带 Win32 错误码的明确原因。

- **全局热键 UI（P1）**：设置页新增「全局热键」面板（`HotkeySettingsPanel`）：
  动作选择（全部急停/停止宏/停止工作流/停止连点器）、组合键录制或手动填写、注册/注销、
  已注册列表与占用/失败原因展示；组合键格式化抽到 `hotkeyModel.ts`（修饰键固定顺序、
  主键规范化、仅修饰键/未知键拒绝），并补前端模型单测。

- **键鼠录制钩子（P1）**：新增 `recorder.rs` 与
  `/api/record/start|stop|status|export|save|clear`；用 `WH_KEYBOARD_LL` / `WH_MOUSE_LL`
  低级钩子采集真实键鼠事件，**过滤注入事件**（避免录到程序自身注入）并默认**过滤鼠标左键**
  （与原版「录制禁止左键」规则一致）；事件可导出为宏方案（key-down/up → down/up 步骤，
  延时按相对时间计算；鼠标与未知键计入忽略数），录制可原子保存到 `data/recordings/*.json`。

- **录制 UI + 回放接入（P1）**：宏工作台新增「键鼠录制」面板（`RecorderPanel`）：
  开始/停止录制、是否录制鼠标左键（默认关闭）、导出为宏方案、保存录制、清空缓冲、
  状态轮询与忽略统计展示；导出的方案可**一键载入上方宏方案面板**（继续编辑/保存/运行）。
  录制面板逻辑抽到 `recorderModel.ts`（时长格式、状态摘要、导出摘要），补前端模型单测。

- **装备伤害对比（P2-1）**：新增桥端 `/api/damage/compare|catalog|history|clear` 与前端
  **装备伤害对比页**。本地**可解释权重模型**：按词缀单位 + 关键词给权重（进攻 percent 1.0、
  冷却/资源等 0.3、护甲/生命 flat 0.02），**条件触发词条不计入总分、单独列出**；
  给出换装前后分数、变化百分比与「明显/小幅提升·下降·持平」结论；历史最多 50 条、可清空；
  词缀目录读取 `data/offline/affixes.json`，支持按名称/ID 查询。
- 前端页面：换装前/后词条编辑（名称联想、数值、%、条件触发）、对比基准（伤害类型/部位/标签）、
  最近结果、历史对比；显示 AI 对比热键 ALT+D 与“悬停 OCR 待接入”说明，无会员/云端入口。

- **魔盒助手（P2-2）**：新增桥端 `magic_box.rs` 与 `/api/magicbox/features|transmute/start|stop|status`：
  - 13 项内置功能卡（自动嬗变=可用，其余明确标注“待接入”，不伪装已实现）；
  - **自动嬗变状态机**：按槽位顺序处理、等待嬗变动画结束再取回（动画期不误判失败）、
    重试上限、可「跳过背包占用识别」（全部槽位都尝试）；支持 **演练槽位**（`simulateSlots`）
    在无游戏环境演示/验证；真实识别路径读取视觉槽位（当前为简化实现）。
- 前端 `MagicBox` 页重写：功能卡网格、自动嬗变参数（演练/跳过占用/槽位/重试）、
  演练槽位勾选、进度条与最近动作、开始/停止；轮盘/呼出键/游戏内常驻菜单标注为后续打磨。

- **地图导航第一版（P3-1）**：新增桥端 `map_nav_api.rs` 与
  `/api/map/data|search|route|path`：读取离线区域/兴趣点/地名/巡游路线（59 POI、1762 地名、10 类图层、
  2 条巡游路线），支持关键字搜索（POI/地名/区域）、路线查询与**本地 A* 网格寻路**
  （四方向、障碍外扩净空、返回路点与总长度、无路可走明确报错）。
- 前端 `WorldMap` 页重写：SVG 离线地图、图层开关、搜索并选中 POI、起点坐标/中心、寻路路径预览与
  摘要；明确标注“人物实时定位、大地图缩放平移、点击行走待接入”。

- **自动罗盘核心（P3-2）**：新增 `auto_compass.rs` 与 `/api/compass/start|stop|status`：
  - 按 `#RRGGBB` 箭头颜色 + 容差在截图中找指引箭头质心，换算相对画面中心的朝向/距离；
  - 跟随状态机：搜索/前进/左转/右转/到站/卡住反向脱困（连续 N 帧无进展时触发）；
  - **默认演练（dryRun）**不注入输入；真实模式需 `confirm:true`，仅执行最小动作（转向鼠标 + 前进键）。
- 前端地图页新增「自动罗盘（箭头跟随）」区块：箭头颜色/容差/步长/演练开关、启动/停止、
  状态（识别/动作/角度/距离/帧数）；热键启停、切出暂停、地狱狂潮步骤托管与 HUD 胶囊标注为后续。

- **自动巅峰盘第一版（P4-1）**：新增原创示例盘面 `data/offline/paragon-boards.json`（2 块盘、12/9 节点）
  与桥端 `paragon_api.rs`：`/api/paragon/boards|plan|run|stop|status`。
  - **规划器**：从起始节点开始，按「深度→花费→id」邻接贪心扩展，预算/已用可配，预算不足/受限给出原因；
  - **执行**：默认演练（按步骤推进并显示进度）；真实点盘需 `confirm:true`，按盘面屏幕锚点执行
    Ctrl 连点/单点点击，支持停止；
- 前端新增 `Paragon` 页（替换原面板壳）：盘面下拉、预算/已用、点击模式（Ctrl 连点/单点稳定）、
  规划结果与 SVG 盘面顺序、演练执行与状态、使用要点；盘框识别/校准/D2Core 导入/HUD 小窗/后台输入
  明确标注为后续打磨。

- **国服一键反和谐（P4-2）**：新增 `anti_censor_api.rs` 与
  `/api/anticensor/detect|plan|apply|rollback`：
  - 检测默认战网配置 `%APPDATA%\Battle.net\Battle.net.config` 与游戏 `WTF\Config.wtf`；
  - **计划预览**：战网启动参数 `AdditionalLaunchArguments` 追加（具体参数值日志未写清 → 用户填写）、
    `OverrideArchive` 设为 0/1；文件不存在会明确警告并跳过，不猜配置结构；
  - **应用前自动备份**（`data/anticensor/backups/<id>/` + manifest），必须 `confirm:true`；支持回滚；
  - 不内置任何第三方资源，默认只生成计划。
- 前端 `AntiCensor` 页重写：写入项检测、游戏目录/战网配置/启动参数/OverrideArchive 输入、
  计划预览与警告、应用（确认+备份）、备份列表与回滚；标注待确认项。

- **槽位网格真实识别（打磨）**：新增 `slot_grid.rs` 与 `POST /api/vision/slots`：
  按区域/行列切分格子，用「主色占比」判定是否被物品占据（空槽通常是均匀背景），
  支持行列推断（按槽位数与区域宽高比）、主色占比阈值与最小像素保护；
  `BridgeVision::read_slot_grid` 已接入真实识别（工作流「读取格子」不再恒空）；
  **魔盒助手真实模式**改为视觉检测（演练仍用 `simulateSlots`；真实点击执行待接入）。

- **装备伤害对比：tooltip OCR 解析（P2-3）**：新增 `tooltip_parse.rs` 与
  `POST /api/damage/parse-tooltip`：
  - 纯解析器：从 OCR 文本提取词条名（优先匹配离线词缀目录）、数值（支持 `+/-`、小数、千分位逗号）、
    单位（%/固定值）与条件触发标记（持续/触发/条件/低于/高于/每/当）；
  - 桥接口支持直接传 `text`，或按区域截图后 OCR（engine：auto/windows/mnn）；
  - 前端伤害对比页新增「从截图识别 tooltip」卡片：识别区域 x/y/w/h、填充到前/后、OCR 引擎、
    识别并填充词条、原始文本预览。

- **地图点击行走（P3-3）**：新增 `map_walk.rs` 与 `/api/map/walk|walk/stop|walk/status`：
  - 复用 A* 路径，把世界坐标按 `screen = offset + world*scale` 映射为屏幕点，逐步点击；
  - 默认演练（不注入输入）；真实点击需 `confirm:true`；可配点击间隔、支持停止与进度；
  - 前端地图页新增「点击行走」区块：屏幕映射、演练开关、开始/停止、路点进度与最近动作。
  - 人物实时定位、到站停止与卡住重规划依赖定位，明确标为待接入。

- **自动巅峰盘：校准持久化 + 点亮识别（P4-3）**：新增 `paragon_vision.rs` 与
  `/api/paragon/calibration`（GET/POST）、`/api/paragon/detect`：
  - 校准保存到 `data/paragon/calibration.json`（按盘面覆盖、原子写），把节点坐标映射为
    `screen = anchor + node*scale`；真实点盘优先使用已保存校准；
  - 点亮识别：在节点期望位置取窗口，按平均亮度 + 饱和度阈值判断是否已点亮；
  - 前端巅峰盘页新增「校准与点亮识别」区块：锚点/缩放保存、亮度阈值、识别点亮节点并高亮。
  - 盘框自动定位/节点文字识别仍待后续接入（当前校准由用户填写屏幕锚点）。

- **自动罗盘收尾（P3-4）**：切出暂停 + HUD 状态卡 + 热键启停：
  - `focusTitleContains`：前台窗口标题不匹配（如切出游戏）时暂停动作与截图识别，回到游戏自动恢复；
  - 新增 `compass_hud.rs`：游戏内 HUD 状态卡显示「运行中/已暂停（切出）· 动作 · 角度 · 距离」，
    覆盖层不可用时静默失败、不影响罗盘主流程；状态接口 `/api/compass/hud/status`；
  - 热键新增动作 `compass-toggle`：运行中 → 停止；未运行 → 用上次颜色/容差配置启动（无配置明确提示）；
  - 前端罗盘区块新增「切出暂停标题」「HUD 状态卡」开关与暂停状态显示；设置页热键动作列表同步。

- **地狱狂潮一键托管（演练，P3-5）**：新增 `helltide.rs` 与 `/api/helltide/start|stop|status`：
  - 配置生成步骤：回活动中心 → 逐个清魂塔（带波次）→ 采集以太 → 选择供奉；
  - 按节拍推进并输出进度（步骤/波次/塔/以太/供奉/最近动作）；支持停止；
  - 真实托管需要活动/魂塔/采集物识别与宏方案绑定，**明确拒绝**并提示先用演练；
  - 前端地图页新增「地狱狂潮托管（演练）」区块：魂塔/以太/供奉数量、开始/停止、进度条与计数。

- **导航人物定位 + 到站停止/卡住重规划（P3-6）**：新增 `map_localize.rs` 与
  `/api/map/localize`、`/api/map/nav-walk|stop|status`：
  - 人物定位：在指定屏幕区域按标记颜色找质心，按地图校准 `screen = offset + world*scale`
    反算世界坐标；
  - 导航会话：到站半径内停止；位置连续多拍无进展时「卡住重规划」（用当前坐标重新 A*），
    超过重规划上限则失败；
  - 演练默认不注入输入，真实点击需 `confirm:true`；视觉定位每拍识别标记（找不到时等待标记）；
  - 前端地图页新增「人物定位与导航」区块：标记颜色/定位、视觉定位开关、到站半径、
    开始/停止、距离/重规划/最近动作与定位结果。

- **自动巅峰盘：盘框自动定位 + HUD 状态卡/让位（P4-4）**：
  - 新增盘框自动校准：检测亮内容外接矩形，按盘面节点范围等比换算屏幕锚点/缩放并保存
    （`/api/paragon/auto-calibrate`）；前端「自动校准盘框」一键写入锚点/缩放；
  - 新增 `paragon_hud.rs` HUD 状态卡：点盘运行时显示「点盘中 · 当前节点」+ 进度，完成后隐藏；
  - 点盘运行期间**让出工作流状态卡**（HUD 让位），结束自动恢复。

- **UI/交互对齐打磨（UI-1）**：按 `docs/UI-REFERENCE.md` 补齐各页结构与状态反馈：
  - 按键宏：**自动能力 6 卡**（自动喝药/闪避/拾取/交互/瞄准/移动，开关+徽标，参数面板待接入）、
    **技能策略 6 槽**（技能名本地编辑，拖拽排序/录制待接入）；
  - 自动巅峰盘：**新手教程弹窗**（前提/步骤/排障；首次自动显示，可“不再显示”，教程按钮重开）；
  - 装备伤害对比：顶部「监听悬停」开关（自动触发待接入）、最近结果新增「计算过程」折叠
    （前后得分、权重口径、条件词条单列）；
  - 魔盒助手：功能库**页签（内置功能/工作流列表）**、呼出键占位、游戏内常驻菜单 3 开关
    （魔盒/铁匠/秘术师，联动待接入）、功能库摘要（已内置/预留位）。

- **地图导航 UI 对齐（UI-2）**：
  - 顶部「**地图指引 / 箭头指引**」双页签：地图/搜索/图层/寻路/行走/定位 → 地图指引；
    自动罗盘/地狱狂潮 → 箭头指引；两者独立运行、可同时开启，页签只切换视图；
  - 新增「**信标**」卡（地图指引）：蠕虫 / 地狱狂潮宝箱两路信标，颜色/角度/距离可调，
    接 `/api/overlay/beacon` 显示/更新与隐藏，状态摘要（距离码数）；距离 ≤5 码自动收起；
  - 行走方式：连点 / 按住（按住模式标注待接入，当前为连点）。

- **按键宏连招循环增强（UI-3）**：
  - 连招循环：**拟人节奏**开关（`rotationTimingMode=human/fixed`，随方案持久化）、
    **录制**按钮跳到录制面板、步骤**上移/下移排序**、执行状态徽标（已启用/待运行）、
    空态提示“拖入技能生成连招循环步骤条”；
  - 页面右侧新增「**策略配置**」列：游戏内菜单呼出键、触发按键、触发模式（按住/点击）、
    输出方式（标准输入；手柄/G HUB 标注待接入）、目标进程、宏状态 HUD（本地 UI 配置，后端联动待接入）。

- **魔盒轮盘（UI-4）**：按截图结构补左侧轮盘预览：
  - 8 扇区 SVG 轮盘 + 中心「魔盒助手 · 数字键 1-8」+ 3 页分页圆点；
  - **点击扇区选中 → 功能卡“指派到此扇区”**，可清除当前扇区，显示本页已指派 X/8；
  - 指派结果 **localStorage 持久化**（非法数据安全回退默认空轮盘）；
  - 拖拽指派明确标注待接入；右侧功能库/工作流页签与常驻菜单保留。

- **工作流工具栏/状态栏对齐（UI-5）**：
  - 工具栏补齐：**启用**开关（触发器联动待接入）、**撤销/重做**（快照历史 ≤100，恢复不入栈）、
    **导入** JSON 工作流文件（载入为草稿，需保存）、**整理**（3 列网格自动布局节点）；
  - 底部新增状态栏：运行状态、节点/连线数、输入方式（标准输入）、启用状态与快捷操作提示；
  - `workflowModel` 新增 `layoutNodes` 纯函数（不修改原数组）。

- **伤害对比 HUD 悬浮卡（UI-6）**：新增 `damage_hud.rs` 与
  `/api/damage/hud/show|hide|status`：
  - 对比完成后在游戏内 HUD 显示「伤害对比 · 结论 / 前后得分（+x%）/ 条件词条未计入」；
  - `POST /api/damage/compare` 带 `hud:true` 时自动更新悬浮卡；覆盖层不可用时静默失败，不影响对比；
  - 前端对比页新增「HUD 悬浮卡」开关与「隐藏 HUD」按钮。

- **工作流画布交互（UI-7）**：
  - **平移**：空格+拖拽 / 中键拖拽；**缩放**：滚轮围绕指针缩放 + 右下「+/−/适应/复位/锁定」；
  - 节点拖拽坐标按当前缩放与平移换算；锁定后禁用拖拽/平移/缩放（仍可选中节点）；
  - 画布新增点阵网格背景；视口模型抽为 `canvasModel`（夹取 0.4–2.5 倍、适应窗口、步进缩放）。

- **导入/导出对称（UI-8）**：
  - 工作流工具栏新增「**导出**」：把当前编辑态转为 IR 并下载 JSON（文件名安全化）；
  - 宏方案面板新增「**导出**」：导出当前方案 JSON（与已有 JSON 粘贴导入互补）；
  - 纯函数：`exportFileName`（非法字符转 `-`、空名回退）、`exportJson`（2 空格缩进+换行）、
    `schemeExportFileName`。

- **反和谐页状态/风险确认（UI-9）**：
  - `/api/anticensor/detect` 增加**当前值读取**：战网 `AdditionalLaunchArguments`（兼容
    `"Key": "value"` 与 `Key = value`）与游戏 `OverrideArchive`，并返回 `enabled`；
  - 页面顶栏显示**已开启/已关闭**状态标签，写入项显示当前值（启动参数/OverrideArchive）；
  - 「应用」改为**风险确认弹窗**（会先备份、可回滚、不内置资源），确认后写入并自动重新检测刷新状态。

- **魔盒真实点击执行（P2-7）**：
  - 真实模式（`dryRun:false`）必须带 `confirm:true`，否则明确拒绝并提示先用演练；
  - 视觉槽位识别保留**槽位中心坐标**，状态机 `Click/Retrieve` 动作按坐标左键点击
    （取回方式待实机确认）；状态新增 `clicks` 点击次数；
  - 前端真实模式启动前二次确认，进度显示点击次数。

- **收尾验收（2026-12-06）**：八项主功能全部「可运行」并接入本机桥/UI；基线写入
  `README.md` 与 `docs/FEATURES.md`（cargo 测试 776 通过 / 39 个测试目标、clippy 通过、
  前端模型单测 56 通过、桥 131 条路由、未发版/未打新 tag）；剩余实机适配与待确认项见 FEATURES §0.2。

### 验证

- `cargo test --workspace`：39 个测试目标全部 ok，合计 **776 passed**；`clippy -D warnings` 通过；
- `npm run build` 通过；`npm run test:model` **56 passed**；AOCI `verify` 0 errors；
- CI 最新 run 绿；`main` 干净、未新增 tag/Release。

**魔盒真实点击**
- 桥单测新增 `positions_from_grid`（保留 Found 中心、空格为 None），魔盒共 7 个测试通过。
- 实机：真实模式未带 confirm → 明确拒绝；`confirm:true + simulateSlots` 安全完成
  `clicks=0, processed=1`（模拟槽位无坐标，不注入点击）。
- 前端构建、模型单测 56 通过；全仓 `cargo test`/`clippy` 通过。

**反和谐状态**
- 桥单测：`read_launch_arguments`（引号/JSON 风格/缺失）、`read_cvar`（存在/缺失），反和谐共 6 个测试通过。
- 实机：真实 `Battle.net.config` → `launchArguments=-enableagentmanager`；临时 `Config.wtf`
  `OverrideArchive "0"` → `overrideArchive=0, enabled=true`；前端构建、模型单测 **56 通过**；
  全仓 `cargo test`/`clippy` 通过。

**导入/导出**
- 前端模型单测新增 3 个（文件名规范化、JSON 缩进/换行、宏方案文件名），合计 **54 通过**；
  `npm run build`、全仓 `cargo test`/`clippy` 通过。
- UI：工作流/宏方案「导出」触发浏览器下载；导出内容可用工作流导入按钮/宏 JSON 粘贴导入回载。

**工作流画布**
- 前端模型单测新增 3 个（缩放夹取、适应窗口、步进缩放），合计 **51 通过**；
  `npm run build`、全仓 `cargo test`/`clippy` 通过。
- UI：空格/中键平移、滚轮缩放示数、适应/复位/锁定按钮状态；节点拖拽在缩放后位置正确。

**伤害对比 HUD**
- 单测 3 个：升级卡文案、条件词条+负变化、小数分数显示。
- 实机：`compare`（10%→12%，hud=true）→ `hud/status` `showing=true,
  text=伤害对比 · 明显提升, detail=10 → 12（+20.0%）`；`hide` → ok。
- 前端构建、模型单测 48 通过；全仓 `cargo test`/`clippy` 通过。

**工作流工具栏**
- 前端模型单测新增 2 个（3 列网格布局坐标、不修改原数组），合计 **48 通过**；
  `npm run build`、全仓 `cargo test`/`clippy` 通过。
- UI：撤销/重做按快照恢复节点与连线；导入非法 JSON 明确报错；整理后节点按 3 列排列。

**魔盒轮盘**
- 前端模型单测新增 2 个（默认 3×8、指派/清除/非法数据回退/页码标签），合计 **46 通过**；
  `npm run build`、全仓 `cargo test`/`clippy` 通过。
- UI：扇区选中高亮、指派后扇区显示功能名（截断 4 字）、翻页/清除、持久化键 `anhei.magicbox.wheel`。

**宏连招循环与策略配置**
- 前端模型单测新增 2 个（连招摘要/空态提示、触发输出方式选项），合计 **44 通过**；
  `npm run build`、全仓 `cargo test`/`clippy` 通过。
- 实机：保存方案带 `rotationTimingMode=human` 与 2 个连招步骤 → 读取回 `timingMode=human, steps=2, enabled=true`
  （随方案持久化）。

**地图导航 UI**
- 前端模型单测新增 2 个（`hexToRgba` 颜色转换/回退、信标摘要），合计 **42 通过**；
  `npm run build`、全仓 `cargo test`/`clippy` 通过。
- 实机信标：POST `/api/overlay/beacon`（slot=worm, angle=45°, distance=60, #FFD700）→
  `ok=true, backend=d3d, visible=1, 260×76`；status 返回该信标；hide → `beacons=[]`。

**UI 对齐打磨**
- 前端模型单测新增 7 个（自动能力/技能槽/徽标、计算过程摘要、常驻菜单/功能库摘要），
  合计 **40 通过**；`npm run build` 通过；全仓 `cargo test`/`clippy` 通过。
- 结构对齐截图：三列宏工作台（方案/内容+自动能力/策略配置待后续）、巅峰盘教程弹窗、
  对比页监听+计算过程、魔盒功能库页签/常驻菜单/呼出键。

**巅峰盘自动校准与 HUD**
- 单测新增：亮内容外接矩形检测、暗屏无框、节点范围→屏幕框自动校准映射（共 15 个巅峰盘测试）。
- 实机：`auto-calibrate` 返回 `scale=5.17, anchor=-206.7`（当前桌面非游戏盘面，框架可用）；
  点盘运行时 HUD `showing=true, text=自动巅峰盘 · 点盘中, detail=当前节点…` 且
  `workflow-card/status.yielded=true`；结束后 `showing=false, yielded=false`。
- 前端构建、模型单测 35 通过；全仓 `cargo test`/`clippy` 通过。

**人物定位与导航**
- 单测 6 个：标记质心识别、无匹配/区域外返回空、屏幕↔世界往返、到站判定、
  卡住→重规划→上限失败、进展重置卡住计数。
- 实机：`/api/map/localize` 找到 1 像素红色标记 → `screen(605,449) → world(605,449)`；
  `/api/map/nav-walk` 演练 `total=6`，最终 `arrived=true, distance=28.3, replans=0`。
- 前端构建、模型单测 35 通过；全仓 `cargo test`/`clippy` 通过。

**地狱狂潮托管**
- 单测 5 个：步骤顺序、会话推进与计数、波次只在清塔阶段、配置夹取、动作文案。
- 实机：`towers=2,aether=1,offerings=1` → `total=5`；中途 `cursor=4/lastAction=采集以太 1`；
  结束 `cursor=5, done=true, 塔2/以太1/供奉1`；真实模式被明确拒绝（需识别/宏绑定）。
- 前端构建、模型单测 33 通过；全仓 `cargo test`/`clippy` 通过。

**自动罗盘收尾**
- 单测：`focus_matches`（匹配/不匹配/空不限制）、热键白名单含 `compass-toggle`、HUD 动作标签。
- 实机：`focusTitleContains=Diablo IV`（当前前台为终端）→ `paused=true, action=paused-focus, frames=0`；
  `/api/compass/hud/status` → `showing=true，text=自动罗盘 · 已暂停（切出）`；停止后 `running=false`。
- 前端构建、模型单测 31 通过；全仓 `cargo test`/`clippy` 通过。

**巅峰盘校准与识别**
- 单测 5 个：校准保存/覆盖/读取、节点→屏幕映射（锚点+缩放）、亮度识别点亮、
  高阈值全灭、暗背景不误判。
- 实机：保存校准 `screen=200,150,1` 并读回；`/api/paragon/detect` 返回 12 节点
  `litCount=0`（当前桌面没有盘点亮）；未知盘面明确报错；规划响应 `calibrated=true`。
- 前端构建、模型单测 31 通过；全仓 `cargo test`/`clippy` 通过。

**地图点击行走**
- 单测 5 个：世界→屏幕映射、步骤顺序映射、会话步进/到站、配置夹取（缩放/间隔）、空路径。
- 实机：带障碍路径 `total=12`，演练完成 `cursor=12, done=true`，末步 `点击 (300,140) 世界(200,40)`
  （映射正确）；真实模式未带 `confirm` 明确拒绝。
- 前端 `npm run build`、模型单测 31 通过；全仓 `cargo test`/`clippy` 通过。

**tooltip OCR 解析**
- 单测 6 个：数字提取（符号/千分位/负号）、目录词条百分比解析、固定值解析、条件触发标记、
  未知词条前缀回退、无数值文本忽略。
- 实机（text 路径）：`暴击伤害 +12.5% / 护甲值 1,234 / 持续 6 秒内暴击伤害提高 15%` →
  3 条词条（12.5% percent、1234 flat、15% conditional=true）。
- 实机（OCR 路径）：区域截图 OCR 返回 362 字符并解析出 4 条词条（当前屏幕为 DSH 界面，非游戏 tooltip）。
- 前端 `npm run build`、模型单测 31 通过；全仓 `cargo test`/`clippy` 通过。

**槽位网格**
- 单测 6 个：区域切分、超界裁剪、行列推断、均匀空格/图标格判定、整网格顺序、极小格视为空。
- 实机：`/api/vision/slots {slots:24,rows:4,cols:6}` → `occupied=11 / 24`（1440×900 当前画面）；
  魔盒真实模式检测到 12 槽中 2 个有物品并继续按状态机推进（真实点击待接入）。
- 全仓 `cargo test`/`clippy` 通过；前端无改动。

**国服一键反和谐**
- 桥单测 5 个：`set` 变量替换/追加、启动参数安全追加（重复/找不到键不动）、计划就绪判定、
  应用→备份→回滚完整往返、不可执行计划拒绝。
- 实机（仓库内临时文件）：计划 ready、2 项存在；应用后 `AdditionalLaunchArguments = "-abc -launch"`、
  `OverrideArchive "0"`，生成备份；回滚后恢复 `OverrideArchive "1"` 与原始启动参数。
  （%TEMP% 在本机沙箱拒写，改用仓库内路径；属环境限制。）
- 前端模型单测 3 个（`npm run test:model` 合计 **31 通过**）；`npm run build`、全仓
  `cargo test`/`clippy` 通过。

**自动巅峰盘**
- 桥单测 6 个：示例盘面加载、起始节点与预算约束、预算不超支、大预算连通性/全覆盖、过小预算提示、盘面 id 非空。
- 实机：`boards=2, board.war=12 节点`；预算 5/单点规划 `steps=5`；演练预算 6 → `total=6, totalCost=6`，
  状态最终 `cursor=6, done=true, spent=6`；预算 0 明确拒绝“预算不足以点亮起始节点”。
- 前端模型单测 3 个（`npm run test:model` 合计 **28 通过**）；`npm run build`、全仓
  `cargo test`/`clippy` 通过。

**自动罗盘**
- 桥单测 7 个：颜色解析、箭头方向识别（右/上）、无匹配颜色返回 None、跟随前进/转向/到站、
  丢箭头后搜索、卡住帧后脱困、参数夹取与区域解析。
- 实机演练：启动后识别到屏幕红色像素 → `found=true, angle≈24.8°, distance≈447, action=turn-right`，
  帧数与动作递增；停止后 `running=false`；非法颜色 `#GG0000` 明确拒绝。
- 前端模型单测 2 个（`npm run test:model` 合计 **25 通过**）；`npm run build`、全仓
  `cargo test`/`clippy` 通过。

**地图导航**
- 桥单测 6 个：离线数据加载、POI/地名搜索、路线查找、空地图直线寻路、绕障寻路、全阻挡返回 None。
- 实机：`/api/map/data` → `regions=6, pois=59, routes=2, names=1762, bounds=1340×600`；
  搜索“霜谷”返回 50 条；带障碍寻路 `ok=true, points=12, length=451.5`；巡游路线查询成功。
- 前端模型单测 3 个（`npm run test:model` 合计 **23 通过**）；`npm run build`、全仓
  `cargo test`/`clippy` 通过。

**魔盒助手**
- 桥单测 6 个：空槽跳过/占用处理、跳过占用识别、动画重试→失败、正常动画等待后取回、
  参数夹取、功能卡状态（1 可用 + 12 待接入）。
- 实机演练：槽位 `[1,1,0,1]` → `processed=3, skipped=1, done=true`；跳过占用识别 3 槽 →
  `processed=3`；运行中停止 → 状态终止且不再误报“完成”。
- 前端模型单测 3 个（`npm run test:model` 合计 **20 通过**）；`npm run build`、全仓
  `cargo test`/`clippy` 通过。

**装备伤害对比**
- 桥单测 6 个：权重规则、条件词条只列不计分、提升/下降/持平、目录单位解析、历史追加与 50 条裁剪。
- 实机：暴击伤害 10%→12% → `deltaPercent=20`、`明显提升`；护甲 1000→1200（flat 权重 0.02）
  → `20`、`明显提升`；条件词条被单独列出且不计入；目录查询/历史/清空正常。
- 修复：目录 `affixType`（transmute/unclassified 只是来源分类）曾被误判为条件词条导致总分为 0
  → 仅 `conditional/trigger/proc` 等显式类型才不计分；前端负数百分比四舍五入修正。
- 前端模型单测 4 个（`npm run test:model` 合计 17 个通过）；`npm run build` 通过。

**录制 UI**
- 前端模型单测 3 个（`npm run test:model`，共 13 个）：时长格式化、录制状态摘要、导出摘要（含忽略统计）。
- `npm run build` 通过；录制桥接口已在上轮实机验证（start/stop/status/export/save/clear）。
- 真实键鼠捕获仍需人工在非沙箱/桌面环境验证；本环境会过滤注入事件（设计如此）。

**键鼠录制**
- 单测 6 个：左键默认过滤、键事件→方案步骤与延时、鼠标/未知键忽略、键名映射、
  录制原子保存、注入事件过滤（LLKHF/LLMHF）。
- 实机：`start → status → stop → export → save → clear` 生命周期通过；
  沙箱内钩子可安装，但程序自身的合成输入会被注入过滤（设计如此），真实用户键鼠捕获需人工复测。

**全局热键 UI**
- 前端模型单测 4 个（`npm run test:model`，共 10 个）：组合键顺序、仅修饰键/未知键拒绝、
  主键规范化（SPACE/ESC/方向键）、动作白名单与标签。
- `npm run build` 通过；CI 的 `npm run test:model` 已覆盖 `tests/` 全部用例。
- 桥端注册实机仍受沙箱限制（Win32 1408），UI 会把错误原样展示；真实触发待非沙箱环境复测。

**全局热键**
- 单测 4 个：常见热键解析（CTRL+F12、ALT+D、F8、SHIFT+CTRL+F1）、非法热键拒绝（空段/重复修饰/
  缺主键/未知键）、动作白名单、`all-stop` 分发后工作流与宏方案的停止标志均置位。
- 桥 crate 149 个测试通过；前端无改动。
- 实机注册验证受本机沙箱限制：桥内 `RegisterHotKey` 对所有组合返回 Win32 1408
  （ERROR_HOTKEY_ALREADY_REGISTERED），而同一会话 PowerShell 直接调用该 API 可成功注册；
  已把错误码回传给调用方，待非沙箱环境或桌面外壳进程再复测真实热键触发。

**宏方案**
- 单测（bridge）：名称白名单/路径、保存-读取-删除往返、容错解析（非对象退化默认不 panic）、
  存储目录在 `data/macro`（4 个）；调度器行为沿用 macro crate 既有测试。
- 实机（dryRun，不注入真实输入）：`save → list(rotationSteps=2) → get → run(turbo, dryRun)`
  后 `status` 显示 `ticks>0, actions=12, lastEntry=rotation:r2 @60ms`；`stop` 后
  `phase=stopped, running=false`；禁用方案运行被拒绝；`delete` 成功。
- 前端 `npm run build` 通过；全仓 `cargo test` 与 `clippy -D warnings` 通过。

**工作流编辑器**
- 前端模型单测 6 个（`npm run test:model`，Node 内建 test）：默认配置、自动布局、编辑态↔IR 往返
  保留画布位置、缺位置自动布局、节点 id 去重、连线校验。
- `npm run build`（`tsc --noEmit` + vite）通过；CI 增加前端模型测试步骤。
- 桥侧接口已在本轮之前实机验证（保存/列表/读取/演练/运行/状态/删除）。

**工作流桥接口**
- 单测：名称白名单（拒绝 `../evil`、`a/b`、空、超长）、保存/读取/删除往返、未知节点在保存时被拒绝（3 个）。
- 实机：`save → list → get` 正常；`dry-run` 返回 `planned=[t,notify,stop]`；
  `run` 后 `entered=[t,notify,stop]`、`notifications=["hello"]`、`status=Completed`；
  非法节点校验返回“未知节点类型，拒绝执行”；`delete` 后列表为空。
- 桥 crate 141 个测试通过；全仓 `cargo test` 与 `clippy -D warnings` 通过。

**HUD 帧去重**
- 单测：FNV-1a 已知向量、相同帧跳过、内容/位置/尺寸变化重新呈现、首帧必定呈现（4 个）。
- 实机：同一 HUD 画两次 → `presented=true/false`；改文字 → `true`；hide 后同内容 → `true`
  （签名已清空）；胶囊堆叠同内容第二次 → `presented=false`。

**连点器**
- 单测：默认参数、间隔夹取与非法字段、前台门控必须带 title、按住触发必须带 triggerVk、
  前台/触发键门控组合（5 个）。
- 实机（dryRun 模式统计，不实际点击）：`foregroundOnly=false, 30ms` 400ms 内 `clicks=18`；
  `foregroundOnly=true, title=Program Manager`（非前台）→ `clicks=0`；
  `holdTrigger+triggerVk=A`（未按键）→ `clicks=0`；stop 返回 `wasRunning=true`。
- 截图：`POST /api/capture` → `ok=true, 1440x900, 5,184,054 bytes`，文件头 `BM`。

**热更数据缓存**
- 单测：来源优先级、名字白名单（拒绝 `../evil`、`a/b`、超长）、缓存往返与损坏忽略、
  服务端结果落盘后断网回退到缓存、只有内置时的回退（5 个）。
- 实机：内置 → `source=builtin`；服务端 v2 → `source=server` 且写入 `schedule.json`；
  再以无 remote 调用 → `source=cache, version=2`；缓存查询 `cached=true`，文件存在（57 字节）。
  （用户 Temp 目录在本机沙箱下拒绝写入，实测改用工作目录内路径。）

**工作流状态卡**
- 单测：解析状态别名、拒绝空名称/非法状态、终态隐藏、让位不显示且释放可恢复、
  标题/副标题包含节点与状态（5 个）。
- 实机：`running` → `shown=true`、状态查询 `showing=true`；`yield{active:true}` →
  `cardHidden=true`，期间更新卡返回 `reason=yielded`；`yield{active:false}` →
  `restored=true`；`completed` → `reason=terminal` 且 `showing=false`。

**HUD 胶囊堆叠**
- 单测：堆叠偏移、入场滑入/淡入到 Visible、移除先退场再消失、已有条目更新不重复入场、
  新条目追加在末尾、退场条目不占槽位（6 个）。
- 实机（运行时抓屏 BitBlt 在锁屏会话不可用，以接口返回为准）：3 条胶囊 →
  `capsules=3, height=232`（3×72+2×8）；改为 1 条 → 退场动画结束后
  `capsules=1, height=72`，说明 diff/退场/最终重绘都生效。

**HUD 跟随**
- 单测：首次 Show、同位置 Noop、窗口移动 Move、失焦 Hide/回前台 Show、目标消失 Hide、
  `mark_visible` 后首拍即可隐藏/不重复 Show（8 个）。
- 实机：HUD 画在 (400,300)，跟随 `Program Manager`（rect 0,0）偏移 (120,90) →
  `framePosition=(120,90)`、`lastAction="move:120,90"`，该位置抓屏像素为 HUD 背景；
  目标改为非前台的「设置」且 `hideWhenUnfocused=true` → `lastAction="hide"`，原 HUD 位置
  抓屏变回桌面背景；stop 后 `active=false`。

**HUD 捕获保护**
- 单测：捕获保护状态机（首次需应用 / 同值跳过 / 变更重应用）。
- 实机：同一 HUD 在 (400,300)，抓屏取色 `(410,310)`：
  `hideFromCapture=false → rgb(61,65,71)`（HUD 背景可见）；
  `hideFromCapture=true → rgb(255,255,255)`（HUD 被排除出抓屏）；
  再关掉 → 恢复 `rgb(61,65,71)`，且响应 `captureProtected=true/false` 正确。

**后台输入**
- 单测：窗口状态（不存在/隐藏/最小化分别报明确错误）；key/click/move 解析与非法参数拒绝。
- 实机（覆盖层窗口 `anhei-overlay`）：key/click/move 均返回 `backend=background, ok=true`；
  不存在的窗口返回 `未找到窗口`；缺少 `confirm` 返回拒绝信息。

**按住跨循环**
- 单测：`down Shift → tap Q` 时间线，开启循环后跑两轮下发 Down/Tap/Down/Tap，
  Mock 中 Shift 仍处于按下状态（未释放）；关闭循环后再跑一遍不复位，之后不再下发。
- `cargo test -p anhei-miaomiao-macro`：36 个测试通过；clippy 无警告。

**录制回放时序**
- 单测：2 倍速下 1000/1010/1020 → 0/5/10；回放顺序 Down→Tap→Wheel 且 waits=[5,5]；
  取消后只下发 1 条；`next_due` 不重复；空录制回放 0 条。
- `cargo test -p anhei-miaomiao-macro`：35 个测试通过；clippy 无警告。

**滚轮与执行节奏**
- 单测：`action_from("wheelUp")=+120 / wheelDown=-120`；`ExecutionMode` 设置后 `tick_ms()` 为 8/1；
  调度 tick 真实下发 `Wheel` 事件且 `x=120`；录制/回放保留滚轮事件。
- `cargo test -p anhei-miaomiao-macro -p anhei-miaomiao-input`：30 + 25 个测试通过；clippy 无警告。

**自由回边**
- 单测：`timer → notify` 再经 `backEdge,maxRetries=2` 回边 → timer/notify 各执行 3 次后停止，
  报告含 `retry-limited` delta；既有线性/循环/条件用例保持通过（48 个）。
- 待确认（不臆测）：**子程序函数式端口**（原版 1.6.8/1.7.0）日志只描述行为，没有给出复合节点/
  子图 IR 结构；本仓库 IR 目前无嵌套子图模型，按"不臆测"原则暂列待确认，待拿到原版 IR 形态或
  确认自行设计端口语义后再实现。

**工作流调试**
- 单测：时间线记录/过滤/定位；禁用节点跳过且直通；禁用条件分支不再执行下游；断点暂停在目标节点前
  且 `paused_at` 正确；`run_from("grid")` 只执行 grid 之后；`with_debug` 记录 entered/exited 且
  `at_ms` 非递减。
- `cargo test -p anhei-miaomiao-workflow`：47 个测试通过；clippy 无警告。

**桥端文本键入**
- 单测：`utf16_units`（ASCII/中文/表情两码元）、空文本/超长/间隔上限校验。
- 实机 dryRun：`冰霜 123` → `length=6, units=6`；`中😀` → `length=2, units=3`（代理对）；
  空文本返回 `text 不能为空`。
- 真实键入未在本会话实测（沙箱对输入注入有限制，且会干扰当前窗口），代码路径与既有 SendInput 一致。

**文本输入节点**
- 单测：`utf16_units`（ASCII/中文/表情两码元/空串）；Mock/Standard 的文本记录。
- 执行器测试：`textInput("冰霜抗性 123")` 运行后 Mock 记录该文本、输出 `typed=true`。
- 真实 Unicode 键入接口在下一提交（桥 `/api/input/text`）单独验证。

**文本模板与文本转数字**
- 单测：模板字符串/数字/缺失占位符/非法花括号；数字提取 `123`、`1,234`、`12.5`、`-20`、无数字返回 None。
- 执行器测试：`textTemplate("{a} {b} {t}")` 输出 `冰霜 2 {t}`（无上游时保留占位符）；
  `textToNumber("一共 1,234 件")` 输出 `value=1234, found=true`；空配置节点从上游文本取值同样得 1234。

**工作流时间与触发**
- 单测：随机延迟落在区间内/参数写反自动纠正/上限 60s；`TriggerLimit` 次数用尽、无限放行、定时窗口停止；
  `Observer::with_limit` 触发 2 次后不再触发；执行器 `timerStart → delay(2ms) → timerStop → stop`
  输出 `delayedMs=2` 且 `elapsedMs≥2`、`running=true`。
- `cargo test -p anhei-miaomiao-workflow`：34 个测试通过；clippy 无警告。

**JSON 解析**
- 单测：路径解析（点/下标/`$`/非法括号）、嵌套取值、缺失路径返回 None、类型标签（text/number/bool/object/array/null）。
- 实机：`lines[0].text` → `type=text value=暴击伤害`；`lines[9].text` → `found=false reason=unparsed`；
  `score` → `type=number value=0.93`。

**多点取色与红色按钮**
- 单测：红按钮检测的 2 颗按钮中心/填充率、噪点与超大红色块过滤、无红色为空、最大数量截断、非法缓冲。
- 实机：覆盖层画 60×20 与 40×16 两个红块 → `red-buttons` 返回 `count=2`，
  中心 `(80,30)/(270,28)`（相对 region）、`fillRatio=1.0`；`colors` 两点取色返回
  `rgb(217,25,25)`。

**等待节点**
- 单测：模式解析、`condition_met`（出现/消失）、关键词包含与全等、任一关键词命中。
- 实机（MNN OCR + HUD 文本 `WAIT 123`）：`appear` 1 次命中、`disappear`（关键词 999）命中、
  关键词 999 等出现 900ms 超时返回 `hit=false reason=timeout`；
  颜色等待：覆盖层画红块后 `color appear` 命中（实测 rgb 229,25,25，diff=2），
  hide 后 `color disappear` 在 64ms 内命中。

**OCR 预热与文字位置**
- 单测：`line_center` 取包围盒中心；预热返回 `windows/mnn` 分项结果与耗时。
- 实机：预热前 status `warmed=false` → warmup 59ms（windows+mnn 均 ok）→ status `warmed=true`；
  MNN 识别 HUD 文本 `found=true, lineCount=3`，行带 `centerX/centerY`，Windows 识别同样带中心点。

**调试日志**
- 单测：时间戳（epoch/已知日期）、写入与结束行、prune 只保留最新 50 份且不动其它文件；
  `run_with_log` 命中/点击/超时停止都会落盘，`stop=` 汇总正确。
- 实机：`anhei-runtime --template docs/FEATURES.md --log-dir target/wf-logs --duration-ms 500`
  生成日志，含 CONFIG、`[ERR] find failed`、`stop=duration`。

**窗口控制与失焦拉回**
- 桥实机：`foreground` 返回标题/pid；对 `anhei-overlay` 置顶/取消置顶返回 ok；
  `activate` 对当前前台窗口返回 ok，对不存在窗口返回「未找到窗口」。
- runtime 单测：`title_matches` 精确匹配、2 秒限频只拉回一次、前台匹配时不拉回；
  实机 `--pull-back no-such-window` 日志出现 `PULLBACK failed` 且运行继续到 duration 停止。

**稠密尺度找图**
- 视觉 crate 单测：`resize_gray` 尺寸/非法尺度、缩放嵌入模板在正确尺度与中心命中、
  未命中仍返回最高分、同尺度命中。
- 桥单测：`multi_scale_finds_template_and_reports_scale`、
  `find_ex_reports_best_score_when_below_threshold`；原单尺度 `find` 用例保持通过。
- 实机：截图裁 40×20 模板（CPU、region 300×160）→ `multiScale:true` 返回
  `algorithm=zncc-multiscale, scale=1.0, maxScore≈0.978, center=(317,200)`；
  `multiScale:false` 返回 `algorithm=zncc`，均命中。

## [0.1.10] - 2026-12-05

### 新增

- **鼠标移动四方式 `POST /api/move/path`（复刻原版 1.8.4）**：
  `instant`（瞬间直达）、`slide`（轨迹滑行，缓入缓出）、`spiral`（螺旋扩散，由外向内）、
  `orbit`（圆形环绕，转 `turns` 圈后落到目标点）；参数 `durationMs / intervalMs / turns / from / dryRun`。
- **`GET /api/cursor`**：读取当前光标位置，便于调用方计算起点或做断言。
- 光标移动增加 **SendInput 绝对移动回退**：`SetCursorPos` 被拒时（受限桌面/沙箱）改用
  `SendInput(MOUSEEVENTF_ABSOLUTE)`，并在两者都失败时返回 Win32 错误码。

### 实现要点

- 路径生成为纯几何（`crates/anhei-bridge/src/move_path.rs`）：点集含起点与精确终点、
  连续重复点去重、步数上限 2000；`dryRun:true` 只返回点集不落光标，便于调试与自动化测试。
- 执行层复用既有 `win::move_to`（与 `/api/click` 同一路径），按 `intervalMs` 逐点落下，
  `durationMs` 上限 10 秒。

### 实测

- `dryRun` 端到端（起点 1350,750 → 目标 800,400）：
  `instant` 2 点、`slide` 19 点、`spiral` 65 点、`orbit` 68 点，四种方式的 `last` 均为 `(800,400)`；
- 单元测试：瞬间/滑行单调性、螺旋起终点、环绕半径保持（>20 个点在半径 100±6 圆上）、
  重复点去重、非法 mode 拒绝、空 mode 默认 slide。

### 已知限制（环境相关，非代码问题）

- 本机这个沙箱会话里，桥进程对真实光标没有写效果（`SetCursorPos` 返回失败，`SendInput`
  绝对移动也观察不到位移；`GetCursorPos` 读取正常），因此四种方式的**实机移动**未能在本会话验证，
  只验证了路径生成与接口；在普通桌面环境运行时应正常（执行路径与点击共用）。
- 原版是画布上的「鼠标移动节点」，本仓库先提供 HTTP 动作接口；运行时节点的接入后续补。
## [0.1.9] - 2026-12-05

### 新增

- **信标 `POST /api/overlay/beacon`（复刻原版 1.9.0「信标」）**：
  用覆盖层箭头指出目标方向，箭头后跟距离（单位可配，默认「码」），距离 ≤ `hideWithin`（默认 5）
  自动收起；每个 `slot`（如 worm / chest）独立开关与颜色，最多同屏多条；
  `POST /api/overlay/beacon/hide` 全部收起，`GET /api/overlay/beacon/status` 查看状态。
- **方向输入两种方式**：直接传 `angleDeg`（相对屏幕正右方），或传 `player`/`target` 坐标由桥换算夹角。

### 实现要点

- 箭头几何：尾→尖 + 两条箭头翼（3 条线，`Shape::Line`），角度归一化到 0..360；
- 文字标签：整数距离显示「42 码」，小数保留一位（「12.4 码」）；
- 窗口按可见信标行数自适应（每行 52px），屏幕顶部居中；全部收起时隐藏覆盖层；
- 仍走 D3D11 离屏 + Direct2D，D3D 不可用时由 `/api/overlay/draw` 的同一套回退逻辑处理。

### 实测

- `{"slot":"worm","angleDeg":0,"distance":42}` → 箭头指向正右，窗口 x=1150 y=40，
  箭杆取色 `(1228,70) → rgb(89,255,115)`；
- 再加 `{"slot":"chest","angleDeg":90,"distance":3}` → `visible=1 / total=2`，
  距离 3 ≤ 5 自动收起（`visible=false`）；
- `beacon/hide` 后信标清空、覆盖层隐藏。

### 对照原版公告

- 对应 1.9.0「信标：用游戏原图箭头指出最近蠕虫/宝箱方向，图标和距离（码）跟在后面，
  5 码内收起；两种信标各自开关，箭头颜色可自定义」；
- 原版的箭头美术资源（游戏原图、去光晕）与地图数据来源静态不可见，本实现用几何箭头 +
  Direct2D 文字复刻方向与距离信息，颜色可配；世界坐标由调用方提供（本仓库不含游戏内存读取）。
## [0.1.8] - 2026-12-05

### 新增

- **血条识别 `POST /api/vision/healthbar`（复刻原版 1.9.1「半血怪物也能识别攻击」）**：
  按**整条血条**（含空槽）识别，返回每条血条的包围盒、填充比例、是否残血（低于 `lowRatio`，默认 0.5）、
  红/槽像素数；支持 `region` 裁剪与 `engine=gdi|wgc`，参数 `minWidth / lowRatio / maxHeight` 可调。
- **覆盖层新增填充矩形图元 `fillRect`**：用于画血条/进度条/色块（此前只有描边矩形），
  与圆形、线、文字、HUD 胶囊共用同一绘制管线。

### 实现要点

- 检测算法（`crates/anhei-bridge/src/healthbar.rs`，纯函数、可单测）：
  逐行找红色连续段（允许 2px 抗锯齿间隙）→ 向左右扩到暗红色空槽 → 跨行按 x 重叠合并成血条 →
  `fill_ratio = 红色像素 / （红色 + 空槽像素）`；纯黑背景不会被当成空槽一路扩到画面边缘。
- 空槽判定为「暗红/暗灰红」（`R≥20 且 R>G、R>B 且 RGB<480`），比单纯"很暗"更稳。
- 坐标与 `/api/vision/ocr` 一致：相对传入 `region` 的画面坐标，`region` 原样回传。

### 实测

- 用覆盖层在 (600,300) 画两条 300×16 血条（填充 180px = 60%、填充 60px = 20%），
  再调 `/api/vision/healthbar` 指定 region：
  `count=2 lowCount=1`，两条比例分别为 `0.600 / 0.200`，`low=false / true`，宽度均识别为 300。
- 单元测试覆盖：满血=1.0、半血=0.5 判残、两条血条分离、无红色为空、4px 小红点被忽略、纯黑背景不误扩。

### 对照原版公告

- 对应 1.9.1「半血怪物也能识别攻击：血条变短后此前认不出来，现在按整条血条识别」；
  原版具体阈值/血条采样位置静态不可见，本实现把阈值与区域做成参数，便于按游戏实际血条调。
## [0.1.7] - 2026-12-05

### 新增

- **HUD 胶囊（复刻原版「魔盒状态胶囊两行版 / 自动罗盘顶部胶囊」）**：
  `POST /api/overlay/hud` 用 D3D11 + Direct2D 渲染圆角背景、边框、标题、副标题与可选进度条；
  `POST /api/overlay/hud/hide` 关闭。默认屏幕顶部居中，位置/宽高/进度可传，失败回退 GDI 文本。
- **范围圈图元（复刻原版「显示拾取范围」）**：`/api/overlay/draw` 的 shapes 新增 `circle`，
  可画拾取/识别范围圈，不想要时不下发即可（原版关闭后不再绘制）。

### 实现要点

- HUD 参数收敛：`text` 必填（≤120 字符）、`detail` ≤160、`progress` 夹到 0..1、
  宽 240..1000、高 56..200、坐标夹到 -8192..16384。
- 绘制仍走已有 D3D11 离屏纹理 + Direct2D，读回预乘 BGRA 后由分层窗口呈现；
  D3D 不可用时按 `fallbackToGdi` 回退并返回原因。

### 实测

- 在 (400,200) 画 420×80 HUD：背景取色 `(410,210) → rgb(60,64,70)`；
  MNN OCR 读出「自动罗盘第3波」「清理魂塔62%」两行文本。
- 600×400 覆盖层画半径 100 的圆：`(1000,700) → rgb(0,255,0)`（下边缘命中），
  圆心 `(1000,600)` 保持透明。
- `POST /api/overlay/hud/hide` 后同一像素恢复背景色（249,250,251）。

### 对照原版公告

- 对应 1.9.1「自动罗盘 HUD 顶部胶囊（步骤/波次）」、1.8.1「魔盒状态胶囊两行版」、
  1.9.1「智能拾取：关闭显示拾取范围后不再绘制范围圈」；原版的具体绘制实现与胶囊内
  圆环动画静态不可见，本版以圆角胶囊 + 进度条 + 两行文本复刻信息结构，未做圆环动画。
## [0.1.6] - 2026-12-05

### 新增

- **驱动级输入注入（Interception）**：动态加载官方 `interception.dll`，用其 C API 发送
  键盘扫描码与鼠标绝对移动/按键；`ANHEI_INTERCEPTION_DLL` 可覆盖 DLL 路径，默认走系统 PATH。
- **输入后端选择**：`GET /api/input/backend`、`POST /api/input/backend`
  （`standard | interception | kmhid | auto`）。默认 `standard`，`/api/key`、`/api/click`
  行为与之前完全一致，响应新增 `backend` 与 `fallback` 字段。
- **自动回退**：驱动/DLL 缺失时回退 SendInput，并返回具体原因；`auto` 依次尝试
  interception → kmhid → standard。
- **kmhid 探测**：检测 `kmhid.sys` 是否安装；因其注入协议未公开，本仓库未实现注入，
  选中 `kmhid` 时明确回退 SendInput 并说明原因。

### 实测

- 本机未安装驱动：`interception/auto/kmhid` 均回退 `standard`，`fallback` 给出
  "加载 interception.dll 失败…" / "kmhid 驱动未安装，已回退 SendInput"。
- **桩 DLL 验证**（自制 `interception.dll` 语义相同的桩，记录调用不产生真实输入）：
  - 选中 `interception` 后 `/api/key {"key":"a"}` → `backend=interception`，桩记录
    `device=1`、扫描码 `0x1E`、`state=0x0000`（按下）与 `0x0001`（抬起）；
  - `/api/click {"x":400,"y":500,"confirm":true}` → `backend=interception`，桩记录
    `device=11`，绝对移动 `flags=0x0003`（MOVE_ABSOLUTE|VIRTUAL_DESKTOP），
    左键 `state=0x0001`/`0x0002`（按下/抬起）。
- 移除桩 DLL 后 `GET /api/input/backend` 恢复 `current=standard`，默认路径无回归。

### 已知限制

- 真实驱动注入需安装 Interception 并以管理员运行；本机无驱动，只能用桩验证协议与路由。
- kmhid 仅做安装探测，注入未实现（协议未公开），需要时请告知或提供其 SDK。
- Interception 每次按键/点击都会重新创建上下文（打开设备），高频场景可再优化为常驻上下文。
## [0.1.5] - 2026-12-05

### 新增

- **DirectX 绘制/标注**：`POST /api/overlay/draw`，用 D3D11 离屏纹理 + Direct2D 渲染
  `rect / line / crosshair / text` 四种图元，读回预乘 BGRA 后经分层窗口呈现；
  坐标、尺寸、颜色、线宽与文本字号都可控，单次最多 256 个图元。
- `GET /api/overlay/d3d/status`、`POST /api/overlay/d3d/hide`。
- D3D/D2D 不可用时自动回退 GDI 文本覆盖层（`fallbackToGdi` 默认 true），响应带 `fallback` 原因。

### 变更

- 覆盖层窗口复用 GDI 覆盖层那套已验证的分层窗口，D3D 只负责离屏渲染；
  避免重复维护窗口生命周期。

### 实测

- 在 (300,300) 画 600×300 覆盖层：矩形边框取色 `(311,311) → rgb(0,255,0)`，
  十字线 `(700,500) → rgb(0,255,255)`；
- 文本 "D3D OK"（40 px）在截图中可见，MNN OCR 识别为 "D3B"（Windows OCR 对该合成大字返回空，
  属系统 OCR 对渲染文本的识别差异）；
- `hide` 后同一像素恢复背景色，覆盖层窗口不可见。

### 已知限制

- 文本通过 DirectWrite 渲染，未做自动换行/对齐参数暴露；
- Windows OCR 对覆盖层上的合成大字识别不稳定，自动校验建议用 MNN 或像素取色；
- 截图为 GDI 抓屏，D3D 覆盖层内容能被抓到（已验证），但极端全屏独占游戏可能抓不到。
## [0.1.4] - 2026-12-05

### 新增

- **PP-OCRv6 + MNN 推理**：`POST /api/vision/ocr` 新增 `ocrEngine: "windows" | "mnn" | "auto"`，
  默认仍是 Windows 系统 OCR（行为不变）；`mnn` 走自带的 C++ shim + `MNN.dll` + PP-OCRv6 模型，
  检测（DBNet 概率图 → 连通域取框）与识别（CTC 贪心解码）在 Rust 里完成。
- **`GET /api/vision/ocr/status`**：报告 MNN 目录、缺失文件与可用引擎。
- shim 源码与构建脚本入库：`crates/anhei-bridge/mnn_shim/`（shim.cpp、gen_def.py、build.ps1、
  内置 MNN 头文件与 Apache-2.0 LICENSE）。

### 变更

- MNN 模型走 `createFromBuffer` 内存加载，规避 MNN 对非 ASCII 路径的限制（本仓库路径就是中文）。
- `auto` 在 MNN 不可用时回退 Windows OCR，并在响应里带 `fallback` 原因；显式 `mnn` 则直接报错。

### 实测

- 同一块 1200×400 屏幕区域：Windows OCR 26 行 / 101 ms；MNN 33 行 / 98 ms（首次含模型加载约 650 ms）。
- 断链测试：移除 shim 后 `auto` 返回 `ocrEngine=windows` + `fallback=MNN 目录缺少文件…`；`mnn` 返回明确错误。

### 已知限制

- 仓库不分发 `MNN.dll` 与 PP-OCRv6 模型权重：需按 `crates/anhei-bridge/mnn_shim/README.md` 自备。
- 检测后处理为轴对齐连通域 + 固定外扩，未做透视矫正/方向分类；倾斜文本会退化。
- OCR 引擎首次加载后常驻，暂不支持热切换目录。
## [0.1.3] - 2026-12-05

### 新增

- **WGC 抓屏（Windows Graphics Capture）**：`/api/capture?engine=wgc&title=<窗口标题>`，
  视觉接口（`find/ocr/color/centroid`）也支持 `engine: "wgc"` + `title`，按窗口抓取，
  被遮挡的窗口也能拿到内容；默认仍为 GDI 全屏。
- 抓屏响应新增 `engine` 字段；`title` 缺失或窗口不存在时返回明确错误。

### 变更

- WGC 走 D3D11 + WinRT 帧池，单次抓取比 GDI 慢；默认仍用 GDI，只有显式 `engine=wgc` 才走 WGC。
- 每个处理线程独立 `RoInitialize`：桥的请求跑在 worker 线程上，只初始化主线程会得到 E_ACCESSDENIED。

### 已知限制

- **可执行文件路径含非 ASCII 字符时，系统会拒绝 WGC**（`E_ACCESSDENIED`）。本仓库开发路径
  `Desktop\暗黑喵喵` 就属于这种情况；请把程序安装/复制到纯英文路径（发布包默认如此）。
  错误信息里会附带这条提示。
- WGC 每次捕获新建设备与帧池，尚未做与会话复用。
## [0.1.2] - 2026-12-05

### 新增

- **GPU 模板匹配**（复刻原版 `vision::template_gpu` 的做法）：D3D11 计算着色器做 ZNCC，
  `POST /api/vision/find` 新增 `backend: "cpu" | "gpu" | "auto"`；设备不可用或特性级别不足时自动回退 CPU。
  候选点上限 400 万，计算量 ≥2000 万才在 `auto` 下走 GPU。

### 变更

- 桥的 `windows` 依赖增加 D3D11 / Dxc 相关特性；GPU 着色器编译期内嵌，运行时不读文件。

### 实测

- 300×250 区域 / 48×48 模板：CPU 903 ms → GPU 153 ms，坐标 (324,324) 与置信度一致（0.99852 vs 0.99856）。
- 700×500 区域：CPU 因计算量护栏拒绝，GPU 200 ms 完成（同一坐标）。
- 本机 GPU：AMD Radeon 780M（D3D11 FL 12_1，计算着色器可用）。

### 已知限制

- 首版每次调用新建 D3D11 设备与缓冲，尚未缓存；GPU 与 CPU 结果存在 <1e-3 浮点差。
- 核显共享内存带宽，极小模板优势不明显，`auto` 会用 CPU。
## [0.1.1] - 2026-12-05

### 修复

- **打包版启动失败**：桌面外壳原先只认源码布局（`Cargo.toml` + `crates/`），而交付 zip 里没有这些文件，
  启动即报"找不到仓库根目录"。现在优先识别运行根（`frontend/dist` + `data/offline`），源码布局保持兼容。
## [0.1.0] - 2026-12-05

首个可运行版本：纯本地、零外部网络、Windows 桌面。

### 新增

- **桌面外壳** `anhei-desktop`：托管 `frontend/dist`、按需拉起回环桥、打开默认浏览器；
  SPA 回退、路径穿越防护、端口占用与产物缺失时的明确报错。
- **本机回环桥** `anhei-bridge`：只绑 `127.0.0.1:17890`，来源白名单、写操作 `confirm` 二次确认、
  请求体上限 1 MiB；提供健康检查、离线状态、截屏、窗口查询/置前、点击、按键、宏计划执行。
- **视觉识别（真实可用）**：
  - GDI 抓屏与零依赖 BMP 解码；
  - 截图模板匹配 `POST /api/vision/find`（ZNCC，返回坐标与置信度，计算量护栏）；
  - 取色 `POST /api/vision/color`、区域质心 `POST /api/vision/centroid`；
  - **OCR `POST /api/vision/ocr`**：调用 Windows 自带 OCR（`Windows.Media.Ocr`），
    直接从内存位图识别，不依赖文件代理，`zh-Hans-CN` / `en-GB` 等语言包可用；
    返回行/词文本与包围盒。
- **覆盖层窗口**：置顶、点击穿透、分层透明的 GDI HUD，
  `POST /api/overlay/{show,hide}`、`GET /api/overlay/status`；DPI 感知，坐标与截图一致。
- **感知→决策→执行闭环** `anhei-runtime`：轮询视觉结果 → 命中点击 → 统计；
  支持演练模式（只决策不点击）、动作上限、错误熔断、时长上限，逻辑可用假客户端完整测试。
- **输入后端诊断** `GET /api/input/backends`：报告 SendInput 可用性，以及
  Interception / kmhid 驱动是否存在于系统。
- 宏、输入、工作流、Luau 沙箱、离线数据、AOCI 索引等既有模块随仓库提供。
- CI（Windows）：`cargo test`、`cargo clippy -D warnings`、AOCI `verify`、前端 `npm ci && build`。

### 变更

- 截图目录从系统临时目录改为仓库根 `shots/`，避免受限账户/沙箱下抓屏失败。
- 桥进程启动时设置 Per-Monitor DPI 感知，坐标与截图像素一致。
- PowerShell 脚本统一写为 UTF-8 with BOM，Windows PowerShell 5.1 下不再乱码。
- 不再随仓库分发本机 cargo 镜像配置（`.cargo/config.toml` 已忽略）。

### 修复

- CI 中 AOCI `orphan`（缺失 `.cargo/config.toml`）与 `macro_smoke` 夹具未入库导致的失败。
- 前端 `npm ci` 与锁文件在 Node 20/npm 10 下不同步的问题（CI 固定 Node 24）。

### 已知限制

- **GPU 模板匹配尚未实现**：当前是 CPU ZNCC（含计算量护栏），GPU 路径留待后续版本。
- **驱动级注入尚未启用**：Interception / kmhid 只做探测与降级；注入需在安装签名驱动、
  具备管理员权限的环境中验证后再开启，本仓库不分发驱动。
- OCR 依赖系统语言包，未安装对应语言时返回明确错误。
- 覆盖层为进程内窗口，暂不支持随游戏窗口移动。

### 安全

- 无数字签名；所有能力仅绑定 `127.0.0.1`，不发起任何外部网络请求。
- 自动化可能违反游戏服务条款，风险自负，详见 `docs/COMPLIANCE.md`。
