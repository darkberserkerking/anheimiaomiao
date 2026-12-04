import { useEffect, useMemo, useState } from 'react';

import { capture, shots, shotUrl, type ShotItem } from '../api/bridge';
import { useToast } from '../ui/Toast';

/** 轻量工具页集合：伤害对比、消息通知、截图/录屏、巅峰盘。 */

const AFFIXES = ['暴击几率', '暴击伤害', '攻击速度', '易伤伤害', '全抗性'];

export function DamageCompare() {
  const [before, setBefore] = useState<Record<string, number>>({ 暴击几率: 4, 暴击伤害: 20 });
  const [after, setAfter] = useState<Record<string, number>>({ 暴击几率: 5, 暴击伤害: 26 });

  const summary = useMemo(() => {
    const sum = (table: Record<string, number>) =>
      Object.values(table).reduce((total, value) => total + (Number.isFinite(value) ? value : 0), 0);
    const beforeScore = sum(before);
    const afterScore = sum(after);
    const delta = beforeScore <= 0 ? (afterScore > 0 ? 100 : 0) : ((afterScore - beforeScore) / beforeScore) * 100;
    const verdict =
      delta >= 10 ? '明显提升' : delta > 0 ? '小幅提升' : delta <= -10 ? '明显下降' : delta < 0 ? '小幅下降' : '基本持平';
    return { beforeScore, afterScore, delta, verdict };
  }, [after, before]);

  const edit = (table: Record<string, number>, setter: (next: Record<string, number>) => void, key: string, value: number) =>
    setter({ ...table, [key]: value });

  return (
    <section className="space-y-4 p-6">
      <header>
        <h1 className="text-lg font-semibold">装备伤害对比</h1>
        <p className="text-xs text-sub">本地规则计算，不调用远端服务</p>
      </header>

      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        {(
          [
            ['换装前', before, setBefore],
            ['换装后', after, setAfter],
          ] as Array<[string, Record<string, number>, (next: Record<string, number>) => void]>
        ).map(([title, table, setter]) => (
          <div key={title} className="space-y-2 rounded-xl border border-line p-3">
            <p className="text-sm text-[#4a5262]">{title}</p>
            {AFFIXES.map((affix) => (
              <label key={affix} className="flex items-center gap-2 text-xs text-sub">
                <span className="w-20">{affix}</span>
                <input
                  type="number"
                  value={table[affix] ?? 0}
                  onChange={(event) => edit(table, setter, affix, Number(event.target.value))}
                  className="w-full rounded border border-line bg-surface px-2 py-1 text-sm text-ink"
                />
              </label>
            ))}
          </div>
        ))}
      </div>

      <div className="rounded-xl border border-line p-3 text-sm">
        <p>
          评分 {summary.beforeScore.toFixed(1)} → {summary.afterScore.toFixed(1)}，
          变化 <strong className={summary.delta >= 0 ? 'text-[#2fb673]' : 'text-[#e05252]'}>
            {summary.delta >= 0 ? '+' : ''}
            {summary.delta.toFixed(1)}%
          </strong>
        </p>
        <p className="mt-1 text-sub">结论：{summary.verdict}</p>
      </div>
    </section>
  );
}

export function NotifyPanel() {
  const [title, setTitle] = useState('暗黑喵喵');
  const [body, setBody] = useState('运行完成');
  const [log, setLog] = useState<string[]>([]);

  const send = () => {
    setLog((previous) => [`[system] ${title}: ${body}`, ...previous].slice(0, 5));
  };

  return (
    <section className="mx-auto max-w-2xl space-y-4 p-6">
      <header>
        <h1 className="text-lg font-semibold">消息通知</h1>
        <p className="text-xs text-sub">仅系统原生通知通道，无第三方推送</p>
      </header>
      <input
        value={title}
        onChange={(event) => setTitle(event.target.value)}
        className="w-full rounded-lg border border-line bg-surface px-3 py-2 text-sm"
      />
      <textarea
        value={body}
        onChange={(event) => setBody(event.target.value)}
        rows={3}
        className="w-full rounded-lg border border-line bg-surface px-3 py-2 text-sm"
      />
      <button type="button" onClick={send} className="rounded-lg bg-accent px-3 py-1.5 text-sm text-neutral-950">
        发送通知
      </button>
      <ul className="space-y-1 text-xs text-sub">
        {log.map((line, index) => (
          <li key={`${line}-${index}`} className="rounded border border-line px-2 py-1 font-mono">
            {line}
          </li>
        ))}
      </ul>
    </section>
  );
}

export function CapturePanel() {
  const toast = useToast();
  const [items, setItems] = useState<ShotItem[]>([]);
  const [active, setActive] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const refresh = async () => {
    try {
      const value = await shots();
      if (value.ok) {
        setItems(value.shots);
        if (!active && value.shots.length > 0) setActive(value.shots[0].name);
      }
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    }
  };

  useEffect(() => {
    void refresh();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const take = async () => {
    setBusy(true);
    setError(null);
    try {
      const value = await capture();
      if (value.ok && value.name) {
        setActive(value.name);
        await refresh();
        toast.push('截图已保存', 'success');
      } else {
        const message = value.error ?? '截图失败';
        setError(message);
        toast.push(message, 'error');
      }
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="px-7 py-6">
      <h1 className="text-[19px] font-semibold text-ink">截图 / 录屏</h1>
      <p className="mt-1 text-[12px] text-sub">真实 GDI 抓屏，保存为 BMP 到本机临时目录；不上传</p>

      <div className="mt-4 flex items-center gap-3">
        <button
          type="button"
          disabled={busy}
          onClick={() => void take()}
          className="rounded-lg bg-accent px-4 py-2 text-sm text-white disabled:opacity-50"
        >
          {busy ? '抓取中…' : '截取屏幕'}
        </button>
        <button
          type="button"
          onClick={() => void refresh()}
          className="rounded-lg border border-line bg-surface px-3 py-2 text-sm text-sub"
        >
          刷新列表
        </button>
        <span className="text-[12px] text-sub">共 {items.length} 张</span>
      </div>

      {error && (
        <p className="mt-3 rounded-lg border border-[#f3c9c9] bg-[#fdf1f1] p-2.5 text-[12px] text-[#c23b3b]">{error}</p>
      )}

      <div className="mt-4 grid grid-cols-1 gap-4 lg:grid-cols-[1fr_260px]">
        <div className="rounded-xl border border-line bg-surface p-2 shadow-card">
          {active ? (
            <img src={shotUrl(active)} alt={active} className="w-full rounded-lg border border-line" />
          ) : (
            <p className="p-6 text-center text-[12.5px] text-sub">还没有截图，点「截取屏幕」生成一张</p>
          )}
        </div>
        <ul className="max-h-[420px] space-y-1 overflow-auto">
          {items.map((item) => (
            <li key={item.name}>
              <button
                type="button"
                onClick={() => setActive(item.name)}
                className={`flex w-full items-center gap-2 rounded-lg border px-2 py-1.5 text-left text-[12px] ${
                  active === item.name ? 'border-accent/60 bg-[#f5f6ff]' : 'border-line bg-surface'
                }`}
              >
                <img src={shotUrl(item.name)} alt={item.name} className="h-10 w-16 rounded border border-line object-cover" />
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-ink">{item.name}</span>
                  <span className="block text-[11px] text-sub">{(item.bytes / 1024 / 1024).toFixed(2)} MB</span>
                </span>
              </button>
            </li>
          ))}
          {items.length === 0 && <li className="text-[12px] text-sub">暂无截图</li>}
        </ul>
      </div>
    </section>
  );
}

export function ParagonPanel() {
  const nodes = [
    { id: 'start', name: '起始节点', depth: 0, cost: 1 },
    { id: 'crit', name: '暴击强化', depth: 1, cost: 1 },
    { id: 'life', name: '生命强化', depth: 1, cost: 1 },
    { id: 'glyph', name: '雕文插槽', depth: 2, cost: 2 },
  ];
  const [spent, setSpent] = useState<string[]>([]);
  const remaining = 5 - spent.reduce((total, id) => total + (nodes.find((node) => node.id === id)?.cost ?? 0), 0);

  const next = nodes
    .filter((node) => !spent.includes(node.id) && node.cost <= remaining)
    .sort((left, right) => left.depth - right.depth || left.cost - right.cost)[0];

  return (
    <section className="mx-auto max-w-2xl space-y-4 p-6">
      <header>
        <h1 className="text-lg font-semibold">自动巅峰盘</h1>
        <p className="text-xs text-sub">预算内按深度优先推荐下一个节点</p>
      </header>
      <p className="text-sm text-[#4a5262]">剩余点数：{remaining}</p>
      <ul className="space-y-2">
        {nodes.map((node) => {
          const done = spent.includes(node.id);
          return (
            <li key={node.id} className="flex items-center gap-3 rounded-lg border border-line p-2 text-sm">
              <span className={done ? 'text-[#2fb673]' : 'text-[#4a5262]'}>{node.name}</span>
              <span className="text-xs text-sub">深度 {node.depth} · 花费 {node.cost}</span>
              <button
                type="button"
                disabled={done || node.cost > remaining}
                onClick={() => setSpent((previous) => [...previous, node.id])}
                className="ml-auto rounded border border-line px-2 py-0.5 text-xs disabled:opacity-40"
              >
                {done ? '已点亮' : '点亮'}
              </button>
            </li>
          );
        })}
      </ul>
      <p className="text-xs text-sub">
        推荐下一个：{next ? `${next.name}（花费 ${next.cost}）` : '已无可用节点'}
      </p>
    </section>
  );
}
