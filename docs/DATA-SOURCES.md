# 游戏数据来源与字段契约（Diablo IV · d2core.com/d4）

> 目的：把「程序里用到的每一个游戏数值」都追溯到可核对的一手页面，并明确哪些数据**站点没给**、哪些**随版本变化**。
> 版本基准：**3.3.0 / S16「泰瑞尔之谋」**（站点更新说明日期 2026-12-02）。核对日期：2026-12-04。

## 1. 站点可查证范围（实测结论）

| 分类 | 路径 | 服务端渲染 | 可机读 | 备注 |
|---|---|---|---|---|
| 词缀 | `/d4/data/affix` | ✅ | ✅ | 有职业/部位筛选；值以区间显示；共 67 条（野蛮人+头盔） |
| 赫拉迪姆词缀 | `/d4/data/horadricAffix?version=s16` | ✅ | ✅ | 按「部位-套装」组织；共 57 条（野蛮人） |
| 暗金 | `/d4/data/uniqueItem` | ❌ | ❌ | 页面显示「正在加载资料…」，数据由客户端异步加载 |
| 技能 | `/d4/data/skill` | ❌ | ❌ | 未选职业时「共计 0 条数据」；需交互筛选 |
| 威能 | `/d4/data/legendary` | ❌ | ❌ | 与暗金同类的客户端渲染页 |
| Boss 掉落 | `/bbs/post?id=c25002a9…` | 帖子 | ❌ | 社区帖，非结构化，随版本改动 |
| 世界事件 | 首页实时倒计时 | 动态 | ❌ | 只显示当前剩余时间，没有公开时间表 |

> 结论：**词缀与赫拉迪姆词缀可以做到「字段级可核对」；技能/暗金/掉落/事件时间表只能人工核对或标注未覆盖。**

## 2. 程序需要的数据清单（字段级）

### 2.1 词缀（`data/offline/affixes.json`）

| 字段 | 含义 | 站点对应 | 可查证内容 | 不确定性 |
|---|---|---|---|---|
| `id` | 本地稳定标识 | 站点无 id | 由名称派生（`affix.cooldown_reduction`） | 站点改中文名时需人工映射 |
| `name` | 中文词缀名 | 词缀库条目标题 | 例：`冷却时间缩减`、`资源生成`、`荆棘` | 译名随补丁微调 |
| `unit` | 数值单位 | 页面符号 | `%` → `percent`；`+N` → `flat`；`+N 至技能` → `rank`；`%[x]` → `percent_multiplicative` | `%[x]` 与 `%` 不能相加，必须分单位 |
| `minValue/maxValue` | 区间 | `[981 - 1225]` 形式 | 原样抄录 | **随物品强度缩放**；本文件是「野蛮人+头盔」上下文 |
| `affixType` | 分类 | 页面分区标题 | `普通` / `嬗变` / `回火` / `通用` | 分类归属需按页面分区确认 |
| `slots` | 可用部位 | 筛选器部位 | `helmet` 等 | 站点按筛选返回，跨部位需逐次查询 |
| `confidence` | 可信度 | — | `verified`=页面直接读到；`partial`=名称确认、数值待核；`unverified`=占位 | 见第 4 节 |
| `sourceUrl` | 出处 | — | 具体页面 URL | — |

已核对样本（页面原文区间 → 文件值）：`护甲值 [981-1225]`、`冷却时间缩减 [5.0-8.0]%`、`生命上限 [1226-1450]`、`全元素抗性 [325-400]`、`资源生成 [11.0-15.0]%`、`荆棘 [1221-1526]`、`资源上限 [15-20]`。

### 2.2 赫拉迪姆词缀（S16 新增，`data/offline/d4-horadric-affixes-s16.json`）

| 字段 | 含义 | 站点对应 | 不确定性 |
|---|---|---|---|
| `setId` | 套装名 | 页面分组标题（屠戮/生存/掌控/精进手段/狂战士炼狱/…） | S16 专属，S17 可能重做 |
| `slot` | `weapon` / `armor` / `jewelry` | 条目前缀（武器-/护甲-/首饰-） | 首饰条目未收录样本 |
| `unit` | `percent` / `flat` / `rank` | 页面符号 | 同词缀在不同套装可能是不同单位 |
| `minValue/maxValue` | 区间 | `+[7.0 – 10.0]` | 仅 6 条样本，剩余 51 条未录 |

已核对样本：武器-屠戮「对精英的伤害 7.0–10.0」、武器-生存「全属性 6.0–8.0」、武器-掌控「+1 至所有技能」、护甲-生存「护甲值 7.5–10.0」、护甲-精进手段「金币掉落率 85–100」、护甲-狂战士炼狱「狂暴状态下的移动速度 20–24」。

### 2.3 暗金（`data/offline/unique-items.json`）

| 字段 | 站点对应 | 状态 |
|---|---|---|
| `uniqueItems[].id/name/slot/rarity` | `/d4/data/uniqueItem` | **未覆盖**：前端渲染，抓不到；当前 5 条为占位（`confidence: unverified`） |
| 固有词缀、威能文本 | 同上 | 未覆盖；不得据此做筛选判定 |

### 2.4 技能（宏按键语义）

| 字段 | 站点对应 | 状态 |
|---|---|---|
| 技能名、标签、冷却、幸运一击、等级成长 | `/d4/data/skill` | **未覆盖**：需按职业筛选且为客户端渲染 |
| 宏里的 `Q/W/E/R` 槽位 | 站点无「键位」概念 | 键位是本工具本地映射，不是游戏事实 |

### 2.5 掉落与世界事件

| 数据 | 站点对应 | 状态与处理 |
|---|---|---|
| Boss 掉落表 | 社区帖 `bbs/post?id=c25002a9…` | 未结构化；**不落库**，仅文档记录入口 |
| 世界事件时间表 | 首页实时倒计时 | 未公开；`world-events-schedule.json` 的 anchor/周期为本地配置（`confidence: partial`） |
| 巅峰盘节点顺序 | `/d4/planner` 交互生成 | 无独立数据页；`paragon.rs` 使用本地示例节点，**不代表真实盘面** |

## 3. 统一数据契约（所有面向游戏事实的 JSON）

```jsonc
{
  "schemaVersion": 2,
  "game": "diablo4",
  "gameVersion": "3.3.0",
  "season": "S16",
  "locale": "zh-CN",
  "retrievedAt": "2026-12-04",
  "source": {
    "site": "d2core.com",
    "category": "affix",
    "url": "https://www.d2core.com/d4/data/affix",
    "query": "职业=野蛮人 · 部位=头盔",
    "method": "人工核对页面文本"
  },
  "valueModel": { "type": "item-power-scaled", "note": "值随物品强度缩放" },
  "affixes": [
    {
      "id": "affix.armor", "name": "护甲值",
      "unit": "flat", "minValue": 981, "maxValue": 1225,
      "affixType": "normal", "slots": ["helmet"],
      "confidence": "verified",
      "sourceUrl": "https://www.d2core.com/d4/data/affix"
    }
  ]
}
```

强制规则（由 `tools/check_data_contract.py` 与 `tests/integration/data_contract.rs` 双重校验）：

1. 顶层必须有 `game / gameVersion / season / retrievedAt / source`，`source` 必须含 `site/category/url/method`。
2. 每条数据必须有 `id / name / confidence / sourceUrl`。
3. `minValue <= maxValue`，且必须是数字。
4. `confidence` 只允许 `verified / partial / unverified`。
5. `unverified` 条目**不得**参与自动判定（当前只有 `affix.crit_damage`）。

## 4. 可信度与不确定性

| 级别 | 判定标准 | 当前条目 |
|---|---|---|
| `verified` | 在来源页面直接读到该区间 | 词缀 7 条；赫拉迪姆 6 条 |
| `partial` | 名称确认但数值取自相近上下文，或分类归属待核 | 攻击速度、暴击几率（取自「嬗变」分区）；事件时间表；附魔权重 |
| `unverified` | 站点未展示或为占位 | 暴击伤害；暗金 5 条 |

**必须标注的三类不确定性**

1. **物品强度缩放**：词缀区间随物品强度/等级变化；同一词缀在低装等与 800+ 装等区间不同。当前记录的是「野蛮人+头盔」筛选上下文，**不能直接用于其它部位**。
2. **版本漂移**：3.3.0 于 2026-12-02 上线；S16 的赫拉迪姆词缀在下一赛季可能重做。文件用 `gameVersion/season` 锁定，更新需整份替换而非逐条改。
3. **单位混用**：`%`（加算）与 `%[x]`（乘算）在页面上是两种写法，程序内必须分 `percent` 与 `percent_multiplicative`，禁止相加。

## 5. 与代码的对应关系

| 代码位置 | 使用的数据 | 缺失时的行为 |
|---|---|---|
| `application/loot_filter.rs` | `affixes.json`（内嵌） | 词缀不在目录 → 记入 `unknown_affixes` 提示 |
| `application/tts_stream.rs` | 词缀中文名 | 名称不匹配 → 归类为空，不误判 |
| `application/damage_compare.rs` | 调用方传入的词缀值 | 不做站点查询 |
| `application/paragon.rs` | 本地示例节点 | 明确不是真实盘面 |
| `application/world_events_application.rs` | `world-events-schedule.json` | 缺失 → 内置兜底 + 警告 |
| `application/magic_box.rs` | 内置脚本清单 | 缺失 → 显示「未下发」 |

## 6. 更新流程（复核一个新补丁）

```bash
# 1. 打开对应页面，确认顶部版本号（例：3.3.0）
# 2. 选定筛选条件（职业/部位/赛季），抄录区间到文件，标 confidence
# 3. 校验契约与区间自洽
python tools/check_data_contract.py
cargo test --workspace --test data_contract

# 4. 若改了词缀名称，同步 assets/loot/affixes.json（两处必须一致）
```

**禁止事项**：不批量抓取站点数据、不复制页面描述文本、不把站点当作运行时依赖。本文件只保存**事实性数值与名称**，用于离线工具的规则基准。

## 6.1 站点未覆盖数据的替代方案

| 缺失数据 | 替代方案 | 风险 |
|---|---|---|
| 技能数值 | 由用户在本地维护 `skills.json`（同契约），或直接不做技能级判定 | 无权威来源，只能自用 |
| 暗金词缀 | 打开页面人工录入少量本命暗金 | 录入成本高、易过期 |
| Boss 掉落 | 不落库，功能条只给「查询入口」链接 | 无法做掉落预测 |
| 事件时间表 | 本地手工配置 anchor/周期，按实际观察校准 | 赛季更新后需重校 |
| 巅峰节点 | 不做自动规划，改为「按用户导入的盘面点」 | 功能弱化但不误导 |
