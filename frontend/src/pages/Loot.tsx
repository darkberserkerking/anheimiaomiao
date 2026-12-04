import { useMemo, useState } from 'react';

/** 战利品筛选：本地规则演示，与后端 loot_filter 的默认规则保持一致。 */

type Item = { id: string; name: string; level: number; affixes: string[] };
type Decision = '保留' | '出售' | '丢弃';

const CATALOG = [
  '暴击几率',
  '暴击伤害',
  '攻击速度',
  '易伤伤害',
  '冷却缩减',
  '最大生命',
  '护甲',
  '全抗性',
];

const SAMPLE: Item[] = [
  { id: 'a', name: '余烬之环', level: 72, affixes: ['暴击几率', '暴击伤害'] },
  { id: 'b', name: '霜冠', level: 61, affixes: ['攻击速度'] },
  { id: 'c', name: '灰烬之刃', level: 45, affixes: ['最大生命', '护甲'] },
  { id: 'd', name: '虚空项链', level: 80, affixes: ['暴击几率', '暴击伤害', '易伤伤害'] },
];

function classify(item: Item): { decision: Decision; rule: string } {
  if (item.level >= 60 && item.affixes.includes('暴击几率') && item.affixes.includes('暴击伤害')) {
    return { decision: '保留', rule: '双暴保留' };
  }
  if (item.level >= 50 && item.affixes.includes('攻击速度')) {
    return { decision: '出售', rule: '高速出售' };
  }
  return { decision: '丢弃', rule: '默认' };
}

const TONE: Record<Decision, string> = {
  保留: 'text-[#2fb673] border-[#bfe8d2]',
  出售: 'text-[#e8963a] border-[#f0d3a8]',
  丢弃: 'text-sub border-line',
};

export default function Loot() {
  const [minLevel, setMinLevel] = useState(50);
  const rows = useMemo(
    () =>
      SAMPLE.map((item) => ({ item, ...classify(item) })).filter((row) => row.item.level >= minLevel),
    [minLevel],
  );
  const summary = useMemo(() => {
    const table = { 保留: 0, 出售: 0, 丢弃: 0 } as Record<Decision, number>;
    for (const row of rows) table[row.decision] += 1;
    return table;
  }, [rows]);

  return (
    <section className="space-y-4 p-6">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-lg font-semibold">战利品筛选</h1>
          <p className="text-xs text-sub">离线词缀库 · 本地规则判定，不联网</p>
        </div>
        <label className="flex items-center gap-2 text-xs text-sub">
          最低装等
          <input
            type="range"
            min={1}
            max={90}
            value={minLevel}
            onChange={(event) => setMinLevel(Number(event.target.value))}
            className="accent-[#5b6cff]"
          />
          <span className="w-8 text-right text-ink">{minLevel}</span>
        </label>
      </header>

      <div className="flex gap-2 text-xs">
        <span className="rounded border border-[#bfe8d2] px-2 py-1 text-[#2fb673]">保留 {summary.保留}</span>
        <span className="rounded border border-[#f0d3a8] px-2 py-1 text-[#e8963a]">出售 {summary.出售}</span>
        <span className="rounded border border-line px-2 py-1 text-sub">丢弃 {summary.丢弃}</span>
        <span className="ml-auto text-[#98a1b0]">词缀库 {CATALOG.length} 条</span>
      </div>

      <ul className="divide-y divide-[#eef1f6] rounded-xl border border-line">
        {rows.map(({ item, decision, rule }) => (
          <li key={item.id} className="flex items-center gap-3 p-3 text-sm">
            <span className={`rounded border px-2 py-0.5 text-xs ${TONE[decision]}`}>{decision}</span>
            <span className="flex-1">{item.name}</span>
            <span className="text-xs text-sub">装等 {item.level}</span>
            <span className="text-xs text-[#98a1b0]">{item.affixes.join(' / ')}</span>
            <span className="text-xs text-[#98a1b0]">{rule}</span>
          </li>
        ))}
        {rows.length === 0 && <li className="p-4 text-sm text-sub">没有满足条件的装备</li>}
      </ul>
    </section>
  );
}
