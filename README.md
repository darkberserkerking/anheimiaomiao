# 暗黑喵喵（anhei-miaomiao）

开源、免费、**纯本地**的《暗黑破坏神 IV》桌面自动化工具箱：按键宏、视觉识别、游戏内自动化、
工作流编排与系统级集成，全部在本机完成，**不联网、不登录、不含会员/付费/交易/社交**。

> 本仓库是商业软件「暗黑妙妙屋 v1.9.0」功能结构的**原创重实现**：
> 只对齐能力与交互，不复刻其图标、色值、音效与商业模块，也不包含任何授权绕过。
> 自动化可能违反游戏服务条款，风险自负，详见 [docs/COMPLIANCE.md](docs/COMPLIANCE.md)。

## 目标与路线图

项目目标为八项主功能：**按键宏、自动巅峰盘、魔盒助手、地图导航、国服一键反和谐、装备伤害对比、自动罗盘、工作流**。
各项功能的当前状态、缺口与 P1→P4 实现计划见 [docs/FEATURES.md](docs/FEATURES.md)；
UI 结构、控件清单与打磨顺序见 [docs/UI-REFERENCE.md](docs/UI-REFERENCE.md)（原版参考截图归档于
[docs/ui-reference/](docs/ui-reference/)，仅作结构/交互参考，不复制视觉素材）。
本地版不含千岛/广场/社区/账号/会员/支付等线上业务。

## 当前状态（收尾验收）

八项主功能均已「可运行」并接入本机桥与前端：

| 功能 | 状态 | 主要入口 |
|---|---|---|
| 按键宏 | 可运行 | 宏方案/录制/热键/连招循环/策略配置 |
| 自动巅峰盘 | 可运行（规划/演练/校准/点亮识别/盘框自动校准/HUD） | `/api/paragon/*` + 巅峰盘页 |
| 魔盒助手 | 可运行（自动嬗变状态机/槽位识别/真实点击 confirm/轮盘） | `/api/magicbox/*` + 魔盒页 |
| 地图导航 | 可运行（离线数据/A*/点击行走/定位/到站重规划/信标） | `/api/map/*` + 地图页 |
| 国服一键反和谐 | 可运行（当前值/计划/备份/风险确认/应用/回滚） | `/api/anticensor/*` + 反和谐页 |
| 装备伤害对比 | 可运行（权重模型/tooltip OCR/历史/HUD） | `/api/damage/*` + 对比页 |
| 自动罗盘 | 可运行（箭头识别/跟随/切出暂停/HUD/热键/狂潮演练） | `/api/compass/*`、`/api/helltide/*` |
| 工作流 | 可运行（15 节点/校验/调试/编辑器/画布/导入导出） | `/api/workflow/*` + 工作流页 |

验收基线：cargo 测试 776 通过（39 个测试目标）、`clippy -D warnings` 通过、前端模型单测 56 通过、
桥 131 条路由；未发版、未打新 tag。剩余实机适配/待确认项见
[docs/FEATURES.md §0.2](docs/FEATURES.md)。

---

## 快速开始（Windows 10/11）

前置：Rust（stable，`cargo` 在 PATH）、Node.js ≥ 20。

```powershell
# 1) 构建后端 + 前端
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build.ps1

# 2) 启动（等价于双击根目录的 start.cmd）
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\run.ps1
```

启动后浏览器打开 `http://127.0.0.1:17891`，外壳会自动拉起本机回环桥
`anhei-bridge.exe`（`127.0.0.1:17890`）。桥未启动时界面会显示"未连接"，
不会静默伪造成功。

开发模式（Vite 热更新）：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\dev.ps1
```

---

## 闭环运行（感知 → 决策 → 执行）

先启动回环桥（`scripts\run.ps1`，或单独运行 `anhei-bridge.exe`），再按配置轮询视觉结果：

```powershell
# 演练模式：只决策、不点击
cargo run -p anhei-runtime -- --config examples\runtime-loop.json --duration-ms 10000

# 真正点击（去掉 dryRun 或显式 --no-dry-run）
cargo run -p anhei-runtime -- --template target.bmp --max-actions 5 --no-dry-run
```

配置字段见 [examples/runtime-loop.json](examples/runtime-loop.json)：`template`（`data/templates/*.bmp`）、
`threshold`、`region`、`intervalMs`、`maxActions`、`maxErrors`、`dryRun`。命中后调用 `/api/click`，
桥端仍要求 `confirm:true`；连续失败超过 `maxErrors` 会熔断退出。

覆盖层 HUD：

```powershell
Invoke-RestMethod -Method Post http://127.0.0.1:17890/api/overlay/show `
  -ContentType 'application/json' -Body '{"text":"宏运行中","x":200,"y":200,"width":420,"height":40}'
Invoke-RestMethod -Method Post http://127.0.0.1:17890/api/overlay/hide
```

D3D 绘制（画框/十字/文字）：

```powershell
$body = '{"x":300,"y":300,"width":600,"height":300,"shapes":[{"type":"rect","x":10,"y":10,"width":300,"height":100,"color":[0,1,0,1],"stroke":4},{"type":"text","x":20,"y":140,"text":"D3D OK","size":28,"color":[0,0,0,1]}]}'
Invoke-RestMethod -Method Post http://127.0.0.1:17890/api/overlay/draw -ContentType 'application/json' -Body $body
```

更新日志见 [CHANGELOG.md](CHANGELOG.md)；每次改动都要在 [Unreleased] 下补一条。
## 五大功能域

| 功能域 | 本仓库实现 | 状态 |
|---|---|---|
| **按键宏** | `anhei-miaomiao-macro`（方案/时间线/智能战斗决策）、`anhei-miaomiao-input`（Standard/Mock 后端 + CTRL+F12 急停）、`anhei-bridge` 宏计划执行 | 可运行；真实注入走 SendInput，驱动级后端为桩 |
| **视觉识别** | `anhei-miaomiao-vision`（`VisionBackend`/`OcrEngine`/`TemplateMatcher` trait、Stub、录制回放、worker 状态机）；`anhei-bridge` 提供真实 GDI/WGC 抓屏、BMP 解码、**截图模板匹配（CPU ZNCC + D3D11 GPU 计算着色器）**、**取色/区域质心**、**Windows 原生 OCR** 与**可选 PP-OCRv6+MNN**（`/api/vision/{find,color,centroid,ocr}`，`ocrEngine=windows|mnn|auto`） | 抓屏（GDI+WGC）/匹配（CPU+GPU）/取色/质心/OCR（系统 OCR 或 PP-OCRv6+MNN）可运行 |
| **游戏内自动化** | `anhei-miaomiao-lib` 的 application 层：罗盘、箭头寻路、自动攻击、智能拾取、战利品筛选、巅峰盘、蠕虫巡游、伤害对比、截图/录屏、魔盒、连点器、反和谐 | 逻辑与校验可运行；依赖视觉/输入的环节在无游戏时降级 |
| **工作流** | `anhei-miaomiao-workflow`（IR 执行器、演练模式、观察器去抖、节点校验）、`anhei-miaomiao-lua`（Luau 三环境沙箱）、本地模板、MCP 回环 | 可运行；云端方案与分享码按设计不存在 |
| **系统** | `anhei-desktop`（静态托管 + 拉桥 + 开浏览器）、`anhei-bridge`（127.0.0.1 回环、来源白名单、confirm 二次确认）、**覆盖层 HUD**、**输入后端诊断**、`anhei-miaomiao-store`（原子写 + 路径锁）、离线数据、日志与诊断 | 可运行 |

更细的能力清单、与原版的差异、未实现项，见 [docs/FEATURES.md](docs/FEATURES.md)。

---

## 架构

```text
┌─────────────────────────────┐        HTTP (127.0.0.1:17890)
│  frontend/  Vite+React+MUI  │  ──────────────────────────────┐
│  页面 / 组件 / i18n / 音效   │                                │
└──────────────┬──────────────┘                                ▼
               │ 静态托管（127.0.0.1:17891）        ┌────────────────────────┐
               │                                   │  anhei-bridge          │
┌──────────────▼──────────────┐                    │  回环 HTTP + GDI 抓屏   │
│  anhei-desktop（桌面外壳）   │                    │  SendInput / 宏计划     │
└─────────────────────────────┘                    └────────────────────────┘
                                                             ▲
┌────────────────────────────────────────────────────────────┴───────────┐
│  anhei-miaomiao-lib（渲染无关的集成层）                                  │
│  命令信封 {code,data,message} / 事件白名单 / 启动计划 / 应用编排           │
│  ├── macro（宏） ├── vision（视觉） ├── workflow（工作流） ├── lua（脚本） │
│  ├── ai（本地规则） ├── offline（离线数据） ├── store（本地存储）          │
└────────────────────────────────────────────────────────────────────────┘
```

设计约束：

- **零外部网络**：依赖树不含 HTTP 客户端 / TLS / WebSocket / 异步网络运行时；只有
  `127.0.0.1` 回环桥这一条进程内通道。
- **命令统一**：所有命令返回 `{code,data,message}`；事件名必须在白名单内。
- **失败可见**：桥未连接、校验不通过、数据缺失都必须显式报错，不得伪造成功。
- **本地状态只写数据目录**：`ANHEI_HOME`（默认仓库根）下的 `data/` 与临时目录。

## 目录

```text
crates/anhei-miaomiao-domain      纯领域类型（无 IO）
crates/anhei-miaomiao-store       本地 JSON 存储（原子写、按路径加锁）
crates/anhei-miaomiao-offline     离线快照加载与校验
crates/anhei-miaomiao-input       输入抽象与急停
crates/anhei-miaomiao-vision      视觉抽象、桩与录制回放
crates/anhei-miaomiao-macro       宏调度器与智能战斗
crates/anhei-miaomiao-lua         Luau 沙箱与能力白名单
crates/anhei-miaomiao-ai          本地规则引擎与 BYOK 配置
crates/anhei-miaomiao-workflow    工作流 IR 执行器
crates/anhei-miaomiao-platform    平台层（驱动/覆盖层/捕获，桩 + feature 门控）
crates/anhei-miaomiao-lib         集成层：命令、事件、应用编排
crates/anhei-miaomiao-aoci        AOCI 索引内核与 anhei-aoci 命令行
crates/anhei-desktop              桌面外壳（静态托管 + 拉桥 + 开浏览器）
crates/anhei-runtime              感知→决策→执行闭环（轮询视觉结果并点击）
crates/anhei-bridge               本机回环桥（真实截图/点击/宏执行）
crates/gamepad-probe              手柄诊断
crates/sprite-runner              工作流运行辅助程序
crates/sprite-shell               覆盖层/独立程序壳
frontend/                         Vite + React + MUI + Tailwind
data/offline/                     离线数据包（可手动替换）
scripts/                          构建/启动/开发脚本与 Luau 示例
docs/                             架构、合规、功能矩阵、AOCI 说明
aoci.txt / aoci.meta.txt / aoci.code.txt   AOCI 认知索引
```

## 构建与测试

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"

cargo test --workspace                 # 单测 + 集成测试
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release --workspace      # 主库与五个可执行程序

cd frontend
npm install
npm run build
```

> 在受限环境（沙箱/CI 容器）里若 `std::env::temp_dir()` 不可写，测试会报
> `PermissionDenied`；把 `TEMP`/`TMP` 指到仓库内可写目录再跑即可，例如
> `$env:TEMP="$PWD\target\tmp"`。这是环境问题，不是代码问题。
>
> 网络访问 crates.io 困难时，可在本机新建 `.cargo/config.toml` 指向镜像（该文件已
> 加入 `.gitignore`，不随仓库分发）。CI 使用官方源。

可选特性：

```powershell
cargo test -p anhei-miaomiao-lua --features luau          # 真实 Luau 执行
cargo check -p anhei-miaomiao-platform --features win-driver  # 真实驱动分支（需签名/管理员）
```

## 离线数据

`data/offline/*.json` 随仓库分发，程序**不联网下载**；替换文件后重启生效。
可用环境变量 `ANHEI_OFFLINE_DIR` 指向自定义数据目录。

## AOCI 认知索引

仓库根维护 [AOCI](docs/aoci.md) Volumes v1 索引：把"每个文件负责什么、改它要连带看什么、
对外承诺了什么、绝不能搞错什么"写成可 diff、可校验的纯文本地图。

```powershell
cargo run -p anhei-miaomiao-aoci -- status
cargo run -p anhei-miaomiao-aoci -- verify
cargo run -p anhei-miaomiao-aoci -- show code:crates/anhei-miaomiao-macro/src/scheduler.rs
cargo run -p anhei-miaomiao-aoci -- search 急停
```

新增文件必须补条目，否则 `verify` 报 `missing` 且 `cargo test` 失败。规范与更新流程见 [docs/aoci.md](docs/aoci.md)。

## MCP（可选）

MCP 服务只绑定 `127.0.0.1`，用标准库 `TcpListener` 实现；工具清单不含任何交易/店铺写工具，
写操作必须二次确认后才写入审计（含时间、结果、确认人）。

## 合规与版权

- 完全离线、不采集数据、不含商业与社交功能；不含任何第三方授权绕过或破解逻辑。
- 自动化可能违反游戏服务条款，使用风险由使用者自行承担。
- 不含原程序的图标、素材、音效与代码；界面为原创实现（见 [docs/REPLICA-NOTES.md](docs/REPLICA-NOTES.md)）。

## 许可证

[MIT](LICENSE)
