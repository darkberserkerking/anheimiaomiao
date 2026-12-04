# AOCI 索引集成说明

本仓库集成了 [AOCI](https://github.com/aoci-spec/aoci-code)（AI-Oriented Cognition Infrastructure）的
**Volumes v1** 索引：把「每个文件负责什么、改它要连带看什么、对外承诺了什么、有什么绝不能搞错」
写成一份随代码入库、可 diff、可评审、可回滚的纯文本地图。

目标不是替代读源码，而是让 agent 与人在动手前先建立系统级认知，少走「全局搜索 → 重新理解」的弯路。

## 1. 规范摘要

| 概念 | 含义 |
|---|---|
| Root（`aoci.txt`） | 声明当前认知集合包含哪些卷；未声明的卷不属于该集合 |
| Meta（`aoci.meta.txt`） | 标签字典、FRAS 撰写契约、S 配额 |
| Code（`aoci.code.txt`） | 代码、测试、配置、文档、前端资产的条目 |
| 对象身份 | `code:<相对路径>`，例如 `code:crates/anhei-miaomiao-store/src/json_store.rs` |
| 段根 | `===/<repository>/===` 中的 `/<repository>` 是占位符，代表持有索引的检出根，不是真实路径 |

每个条目由四段组成：

- **F（Function）**：这个对象的核心职责。
- **R（Relations）**：修改它时必须一并查看的对象，用 `code:路径` 引用。
- **A（API）**：外部可依赖的接口、命令、格式或可观测契约。
- **S（Non-obvious constraints）**：无法从代码结构推断、但一旦搞错就会出问题的信息。
  S 不是摘要：写「必须怎样」「绝不能怎样」，不重复 F/R/A。

S 有配额，按标签中的重要性档位收敛信息密度：

| 重要性 C | S 字符上限 |
|---|---|
| 9–8 | 600 |
| 7–4 | 200 |
| 3–1 | 50 |

标签是紧凑坐标 `A+B+C+[D]+E`：A 架构层、B 功能域、C 重要性（9→1）、D 可选轴（本仓库未声明，禁用）、
E 规模（`L`>400 行 / `M` 200–400 / `S` 100–200 / `T`<100）。例如 `PR9S` 读作
「Persistence · ReliabilityRecovery · 最高重要性 · 小规模」。

## 2. 本仓库的布局

```text
aoci.txt              Root：声明 meta 与 code 两个卷
aoci.meta.txt         Meta：code 标签字典、FRAS 契约、配额
aoci.code.txt         Code：按目录段组织的 90+ 条目
.aoci/config.json     托管范围、排除规则、账本开关
.aoci/baseline.json   基线：每个受管文件与条目的指纹（入库）
.aoci/ledger.jsonl    本机审计日志（不入库）
crates/anhei-miaomiao-aoci/   索引内核与 anhei-aoci 命令行
```

索引**不得**加入 `.gitignore`：清单来自工作树，被忽略的资产会被静默跳过，索引就永远补不齐。
反之，`.aoci/ledger.jsonl` 属于本机审计，必须忽略。

## 3. 配置

`.aoci/config.json`（省略字段使用内置默认值）：

| 字段 | 作用 |
|---|---|
| `includeGlobs` | 非空时，只有命中任一 glob 的文件进入托管范围 |
| `excludeDirs` | 任意层级跳过的目录名（`target`、`node_modules` 等） |
| `excludeRootDirs` | 只在仓库根跳过的目录名 |
| `excludeFiles` / `excludeExts` | 按文件名 glob / 扩展名排除 |
| `lineEndingTolerance` | 为 `true` 时仅 CRLF↔LF 变化不算 `stale` |
| `ledgerEnabled` | 是否追加 `.aoci/ledger.jsonl` |

点目录（含 `.aoci` 自身）一律不进入索引；含 NUL 字节的二进制文件会被跳过。

⚠️ 修改 `includeGlobs` 会改变托管范围：范围变大后先 `scaffold` 补条目，再 `verify`，最后 `scan` 重建基线。

## 4. 命令

```bash
# 查看状态（条目数 / 受管文件数 / 漂移摘要）
cargo run -p anhei-miaomiao-aoci -- status

# 全量校验：结构、字典、配额、所有权、关系、基线
cargo run -p anhei-miaomiao-aoci -- verify
cargo run -p anhei-miaomiao-aoci -- verify --strict   # 警告也算失败
cargo run -p anhei-miaomiao-aoci -- verify --json

# 排查与阅读
cargo run -p anhei-miaomiao-aoci -- show code:crates/anhei-miaomiao-macro/src/scheduler.rs
cargo run -p anhei-miaomiao-aoci -- search 急停
cargo run -p anhei-miaomiao-aoci -- entries
cargo run -p anhei-miaomiao-aoci -- inventory

# 新增文件后生成待填写草稿
cargo run -p anhei-miaomiao-aoci -- scaffold --out .aoci/drafts/new.json

# 治理写入
cargo run -p anhei-miaomiao-aoci -- apply --file .aoci/drafts/new.json \
  --expect-sha256 "$(cargo run -q -p anhei-miaomiao-aoci -- status --json | python -c 'import json,sys;print(json.load(sys.stdin)["indexSha256"])')"

# 首次接入或整体重建基线
cargo run -p anhei-miaomiao-aoci -- scan

# 规范化排序（幂等）
cargo run -p anhei-miaomiao-aoci -- format
```

退出码：`0` 通过；`1` 有结构错误或被拒绝写入；`2` 参数/环境错误。

## 5. 日常更新流程

1. **动手前先读**：`verify` 确认索引可用，再 `show` / 直接读 `aoci.code.txt` 相关段。
2. **改代码**。
3. **看漂移**：`verify` 会报 `stale`（文件变了）与 `missing`（新文件没条目）。
4. **补条目**：`scaffold` 出草稿，填 F/R/A/S；`apply` 提交。
5. **提交前**：`verify` 必须无错误；`cargo test -p anhei-miaomiao-aoci` 会打开真实仓库复核一次。

`apply` 的语义是 fail closed：

- `--expect-sha256` 与当前索引不一致 → `stopped`，索引字节不变（CAS）。
- 条目指向的文件不在托管范围 → `stopped`，报 `entry-file-missing`。
- 删除仍在磁盘上的对象条目 → `stopped`，报 `remove-live-object`。
- 标签不在字典、S 超配额 → `stopped`，报 `unknown-tag` / `s-quota-exceeded`。

写入顺序固定为 **CAS → 结构校验 → 原子写 → 推进基线 → 追加账本**；任一前置检查失败都不会落盘。

若改动**不改变语义**（例如给 README 补一条命令示例、调整空行或注释），条目无需改写，
直接 `scan` 刷新基线即可；只要 F/R/A/S 的语义发生变化，就必须先改条目再 `apply`，
不能靠 `scan` 把语义漂移「洗白」。

## 6. 与现有约束的兼容性

- **零网络**：索引内核只做文件与文本处理，不引入 HTTP/TLS/加密依赖；`cargo test` 中有断言守住这条线。
- **不改变运行时**：`anhei-miaomiao-aoci` 是独立 crate，不被 `anhei-miaomiao-lib` 依赖，命令、事件、启动与
  宏引擎行为完全不变。
- **不新增外部依赖**：SHA-256 在 crate 内实现，只复用 workspace 已有的 `serde` / `serde_json`。
- **原子写与锁语义**与 `anhei-miaomiao-store` 保持一致（同目录临时文件 + fsync + rename；Windows 先删目标）。
- **测试门禁**：`crates/anhei-miaomiao-aoci/src/lib.rs` 的 `repository_index_is_structurally_valid`
  会断言索引条目数等于受管文件数、且没有结构性错误。

## 7. 集成方案与取舍

| 方案 | 做法 | 优点 | 代价/影响 |
|---|---|---|---|
| A. 官方 `aoci` CLI + MCP（推荐用于长期） | 安装 Go 二进制，`aoci init --agent <host>` + `aoci scan`，宿主通过 stdio MCP 读取索引 | 完整治理（锁、事务、恢复、UI 面板、数据库认知、Overview 分块） | 需要额外二进制与宿主配置；版本变更要跟；本机当前未安装 |
| B. 仓库内嵌内核（**本次采用**） | `crates/anhei-miaomiao-aoci` 实现规范子集 + `anhei-aoci` CLI | 零新增依赖、`cargo test` 可门禁、完全离线、与仓库同版本演进 | 不提供 MCP/事务恢复/数据库认知；锁为进程内+CAS，不含跨进程锁 |
| C. 仅手写索引 + 文档约定 | 只提交三个卷文件，靠人 review | 成本最低 | 无校验，条目与文件很快失配，索引退化为过期文档 |

选择 B 的原因：本仓库是零网络、可离线构建的 Rust workspace，引入 Go 二进制与宿主 MCP 配置会破坏
「克隆即可构建」的体验；而 AOCI 的核心价值（FRAS + 标签 + 基线校验）并不依赖官方二进制。
两者可以叠加：日后若需要 MCP 与面板，安装官方 CLI 后指向同一组卷文件即可，条目格式完全兼容
（Volumes v1、`object-fras-v2`、`meta-v1`）。

### 若后续接入官方 CLI

```bash
# 1. 安装 aoci（见上游 README 的 make build 或 release 产物）
# 2. 本仓库已有 aoci.txt / aoci.meta.txt / aoci.code.txt，可直接建基线
aoci --repo . scan
aoci --repo . verify --json
# 3. 按宿主写入 MCP 配置（示例：Codex / Claude Code）
aoci --repo . init --agent claude
```

注意：官方 `init` 可能会重写卷头或生成自己的 `.aoci` 状态；执行前先提交当前索引，便于对比与回滚。
本仓库的 `anhei-aoci` 与官方工具读写同一格式，但**不要同时运行两套 apply**。

## 8. Agent 使用约定

- 任务开始：先 `verify`，再读 `aoci.code.txt` 中与任务相关的段；R 指向的对象要一并看。
- 任务结束（代码与测试稳定后）：对受影响的条目执行 `apply`，让索引回到 `aligned`；不要手改索引后跳过校验。
- S 字段只写**不可推断且能防止错误**的信息；不要把函数签名或实现步骤抄进索引。
- 新增文件必须补条目，否则 `verify` 报 `missing`、`cargo test` 失败。
