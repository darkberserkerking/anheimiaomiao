# 需求-实现对照矩阵（110 项严格口径）

> 口径：143（原始功能清单）− 9（账号/会员/付费域 F-14~F-22）− 1（F-102 地图权限校验）− 23（千岛交易、资讯社区社交、工作流云、WxPusher、埋点、HTTP 客户端）= **110 项**。
> 若沿用 04 文档字面「134」口径，则为 111 项；两者功能集合完全一致，差异仅 F-102 计数口径。

## 1. 分类覆盖总表

| # | 功能域 | 保留项数 | 实现位置（主要） | 验证方式 |
|---|---|---|---|---|
| 1 | 界面与导航（F-01~F-13） | 13 | `anhei-miaomiao-lib/src/interface/*`、`frontend/src/pages/*`、`components/*` | 命令信封/事件白名单/启动计划单测；前端 `npm run build` |
| 2 | 账号会员权益（F-14~F-22） | 0（整域删除） | — | `command_scan` 扫描被删族=0 |
| 3 | 宏工作台与战斗宏（F-23~F-36） | 14 | `crates/anhei-miaomiao-macro/*`、`lib/application/macro_engine/*` | macro 29 测试 + `macro_smoke` 6 |
| 4 | Luau 脚本与编辑器（F-37~F-48） | 11 | `crates/anhei-miaomiao-lua/*`、`lib/infrastructure/lua_worker/*`、`scripts/*` | lua 20（+luau 特征 21） |
| 5 | 视觉识别（F-49~F-56） | 8 | `crates/anhei-miaomiao-vision/*`、`platform/capture/*` | vision 22 + platform capture |
| 6 | 输入与手柄（F-57~F-66） | 10 | `crates/anhei-miaomiao-input/*`、`platform/input/*`、`platform/gamepad/*` | input 24 + platform 21 |
| 7 | 游戏内自动化（F-67~F-84） | 18 | `lib/application/{auto_compass,arrow_nav,auto_attack,smart_pickup,loot_filter,paragon,worm_tour,capture_tool,damage_compare,tts_stream,recent_inventory_item,magic_box,clicker,anti_censor}.rs` | application 73 + `loot_filter_smoke` 3 |
| 8 | 工作流与编排（F-85~F-96） | 9 | `crates/anhei-miaomiao-workflow/*`、`lib/application/workflow_application/*`、`mcp_server.rs` | workflow 27 + lib mcp 8 |
| 9 | 世界地图与事件（F-97~F-102） | 5 | `crates/anhei-miaomiao-offline/*`、`lib/application/world_*` | offline 20 + world 9 + `offline_contract` 8 |
| 10 | 千岛交易（F-103~F-113） | 0（整域删除） | — | `command_scan` 扫描端点/命令族=0 |
| 11 | 资讯社区社交（F-114~F-117） | 0（整域删除） | — | 同上 |
| 12 | 通知与外部集成（F-118~F-122） | 3 | `lib/interface/commands/system_cmd.rs`、`sprite-runner/src/notify.rs` | system_cmd 4 + sprite-runner 7 |
| 13 | AI 助手（F-123~F-126） | 4 | `crates/anhei-miaomiao-ai/*`、`lib/application/local_rule_engine.rs` | ai 15 + local_rule 6 |
| 14 | 配置/日志/诊断（F-127~F-135） | 8 | `crates/anhei-miaomiao-store/*`、`lib/interface/app_setup.rs` | store 15 + lib 日志测试 |
| 15 | 辅助程序（F-136~F-138） | 3 | `crates/{gamepad-probe,sprite-runner,sprite-shell}` | probe 14 + runner 7 + shell 构建 |
| 16 | 数据资产（F-139~F-143） | 4 | `assets/*`、`data/offline/*` | `offline_contract`/`loot_filter_smoke` |
| — | **合计** | **110** | — | — |

## 2. 严格删除项清单（33 项）

| 组 | 项 | 说明 |
|---|---|---|
| 账号会员 | F-14~F-22（9） | 登录/注册/会员/租约/时长/闸门/捐赠/积分/提权 |
| 地图权限 | F-102（1） | 地图权限校验与回收 |
| 千岛交易 | F-103~F-113（11）+ F-47（1） | 扫码登录、WAF 中继、采集、估价、上架、下单、IM、定时、行情、卖家联系 |
| 资讯社区社交 | F-114~F-117（4）+ F-143（1） | 新闻、社区、组队、资料、资讯缓存 |
| 工作流联网 | F-90~F-92（3） | 云端方案、公共库/分享/订阅、合集 |
| 推送与埋点 | F-118（1）、F-133（1） | WxPusher、漏斗与用量上报 |
| 网络客户端 | F-121（1） | HTTP/WS 客户端整体移除 |

## 3. 本地化改造项（保留但改变实现）

| 项 | 原实现 | 现实现 |
|---|---|---|
| F-04 首页轮播 | 服务端轮播/公告 | 本地 `announcements.json` |
| F-93 工作流模板 | 云端 + 加密解锁 | 纯本地模板，无加密无云 |
| F-120 失败通知 | 含评论通知 | 仅工作流失败本地通知 |
| F-132 更新 | 联网检查 | 纯本地信息 + 手动安装包 |
| F-135 时间校准 | `/api/v2/time` 对时 | 本地系统时间判断 |
| F-76/F-140 词缀目录 | 服务端 builder-data | 内嵌 `assets/loot/*` + `data/offline/*` |
| F-96 MCP | 含交易写工具 | 仅 127.0.0.1、无交易工具、写操作二次确认+审计 |

## 4. 未纳入可测范围的项（客观限制）

| 能力 | 限制 | 当前处理 |
|---|---|---|
| 内核驱动输入（Interception/kmhid） | 需商业签名 + 管理员 | 桩实现 + feature 门控，默认降级 Standard |
| 虚拟手柄 / HidHide | 需签名驱动 | 桩 + 明确错误，诊断可用 |
| D3D11 覆盖层绘制 | 无 GPU 运行时 | Stub 返回降级态，不崩溃 |
| MNN OCR / YOLO 推理 | 无模型运行时 | 接口冻结 + Stub，模型可后续另发 |
| WebView2 窗口外壳 | 未引入 tauri 依赖 | 纯逻辑 lib + 前端独立构建 |
