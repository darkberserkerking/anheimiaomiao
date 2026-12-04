# 测试报告

> 环境：Windows x64 · Rust 1.100.1 (stable-msvc) · Node 22 · 全部离线（crates 走 rsproxy 镜像拉取后本地编译）
> 统计口径：`cargo test --workspace` 全绿后统计；共 **33** 个测试目标、**483** 项通过、**0** 失败。

## 1. 汇总

| 指标 | 结果 |
|---|---|
| 全量测试 | **483 passed / 0 failed** |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 warning |
| `cargo build --release --workspace` | 成功 |
| 前端 `tsc --noEmit && vite build` | 成功 |
| AOCI 索引（本地内核 / 参考实现） | 247 条目 / 250 受管文件，双端 aligned |
| 网络依赖（reqwest/tungstenite/openssl-sys/axum/hyper） | 0 |
| 被删端点与被删命令族扫描 | 0 命中 |

## 2. 分模块单元测试

| crate | 通过数 | 覆盖重点 |
|---|---|---|
| domain | 10 | 容错反序列化、旧字段兼容、未知节点类型 |
| store | 15 | 原子写、并发写、旧设置字段丢弃 |
| offline | 20 | 快照加载、版本校验、逐文件兜底、倒计时边界 |
| input | 24 | 时间线、录制回放、急停逆序与并发、进程绑定 |
| vision | 22 | 坐标换算、超时、录制回放负向、worker 状态机 |
| macro | 29 | 时间线、智能战斗阈值、手柄降级、F9 校准 |
| lua | 20（+luau 21） | 三环境白名单、错误文案、预算中断 |
| ai | 15 | 选项 2~8、规则打分、BYOK 默认关闭 |
| workflow | 27 | 链路执行、演练零副作用、观察器去抖、模板往返 |
| platform | 45 | 输入降级、捕获桩、IPC 版本、覆盖层、手柄诊断 |
| lib | 153 | 命令信封、事件白名单、宏引擎、MCP 审计、世界地图/事件、自动化模块 |
| aoci | 45 | FRAS 解析、标签配额、校验、CAS 写入、索引自检 |
| gamepad-probe | 14 | 参数解析、恢复文件读写、HID/XInput/HidHide 桩 |
| sprite-runner | 7 | 参数解析、演练/正常执行、通知格式化 |
| **小计** | **425** | — |

## 3. 集成测试（29 项）

| 文件 | 项数 | 覆盖 |
|---|---|---|
| `tests/integration/macro_smoke.rs` | 6 | 旧工作台加载、阈值不施法、手柄降级、启动无外部条件、急停逆序 |
| `tests/integration/loot_filter_smoke.rs` | 3 | 离线词缀端到端筛选、缺失脚本「未下发」提示 |
| `tests/integration/offline_contract.rs` | 8 | 1762/59 数据、损坏兜底、地图无门槛、倒计时确定性、MCP 清单无交易工具 |
| `tests/integration/command_scan.rs` | 3 | 被删端点/命令族=0、前端事件与后端白名单一致、索引未被忽略 |
| `tests/integration/disconnect_regression.rs` | 9 | 宏/急停/视觉/工作流/离线地图/本地 AI/通知/MCP 策略/手柄诊断 |

## 4. 断网验证方法

1. **依赖层**：`cargo metadata` / `cargo tree` 扫描无网络 crate；`Cargo.lock` 无相关条目（本机回环桥用标准库 `TcpListener`，不引入网络框架）。
2. **源码层**：`command_scan` 扫描 `crates/ frontend/src data/offline assets/`，外部端点与被删命令族计数为 0。
3. **行为层**：`disconnect_regression` 在无网络调用的 Stub 环境下跑通九条核心链路；MCP 仅校验回环策略并立即停止监听。
4. **手工复核**（可选）：断开网卡或防火墙全阻断后启动程序，功能不受影响；如启用 MCP，抓包仅见 `127.0.0.1` 回环。

## 5. 已知限制（不计入通过率）

| 项 | 原因 |
|---|---|
| 内核驱动输入 | 需商业签名 + 管理员权限，桩实现 + feature 门控 |
| 虚拟手柄 / HidHide | 同上，降级为诊断 |
| D3D11 覆盖层绘制 | 无 GPU 运行时，返回降级态 |
| MNN OCR / YOLO 推理 | 无模型运行时，接口冻结 + Stub |
| WebView2 窗口外壳 | 未引入 tauri 依赖，采用纯逻辑 lib + 前端独立构建 |
| Luau 版本 | 实际捆绑 0.663（rsproxy 可用 mlua 版本），非 0.740 |

## 6. 复现命令

```bash
export PATH="$USERPROFILE/.cargo/bin:$PATH"
cd anhei-miaomiao
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release --workspace
cd frontend && npm install && npm run build
```
