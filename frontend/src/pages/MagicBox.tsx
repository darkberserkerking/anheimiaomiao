import { useCallback, useEffect, useMemo, useState } from 'react';

import {
  magicBoxFeatures,
  magicBoxStart,
  magicBoxStatus,
  magicBoxStop,
  workflowList,
  type MagicBoxFeature,
  type MagicBoxTransmuteStatus,
  type WorkflowSummary,
} from '../api/bridge';
import {
  MENU_TOGGLES,
  WHEEL_PAGES,
  WHEEL_SLOTS,
  assignSlot,
  assignedCount,
  clearSlot,
  defaultWheelPages,
  featureBadge,
  featureSummary,
  formatMagicProgress,
  loadWheelPages,
  progressPercent,
  wheelPageLabel,
} from './magicBoxModel';

const BUTTON =
  'rounded-lg border border-line bg-surface px-3 py-1.5 text-[12.5px] text-[#4a5262] disabled:opacity-40';

const DEFAULT_SLOTS = [true, true, false, true, false, true];

/** 魔盒助手：内置功能卡 + 自动嬗变（本地状态机，支持演练槽位）。 */
export default function MagicBox() {
  const [features, setFeatures] = useState<MagicBoxFeature[]>([]);
  const [status, setStatus] = useState<MagicBoxTransmuteStatus | null>(null);
  const [skipOccupancy, setSkipOccupancy] = useState(false);
  const [maxSlots, setMaxSlots] = useState(6);
  const [retryLimit, setRetryLimit] = useState(2);
  const [dryRun, setDryRun] = useState(true);
  const [slots, setSlots] = useState<boolean[]>(() => [...DEFAULT_SLOTS]);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');
  const [tab, setTab] = useState<'builtin' | 'workflow'>('builtin');
  const [workflows, setWorkflows] = useState<WorkflowSummary[]>([]);
  const [callKey] = useState('F9');
  const [menus, setMenus] = useState<Record<string, boolean>>(() =>
    Object.fromEntries(MENU_TOGGLES.map((item) => [item.id, true])),
  );
  const [wheelPages, setWheelPages] = useState(() => {
    try {
      return loadWheelPages(localStorage.getItem('anhei.magicbox.wheel'));
    } catch {
      return defaultWheelPages();
    }
  });
  const [wheelPage, setWheelPage] = useState(0);
  const [selectedSlot, setSelectedSlot] = useState(0);

  const refresh = useCallback(async () => {
    try {
      const value = await magicBoxStatus();
      setStatus(value);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, []);

  useEffect(() => {
    void magicBoxFeatures()
      .then((value) => setFeatures(value.features ?? []))
      .catch((caught) => setError(caught instanceof Error ? caught.message : String(caught)));
    void refresh();
  }, [refresh]);

  useEffect(() => {
    const timer = window.setInterval(() => {
      void refresh();
    }, 800);
    return () => window.clearInterval(timer);
  }, [refresh]);

  useEffect(() => {
    try {
      localStorage.setItem('anhei.magicbox.wheel', JSON.stringify(wheelPages));
    } catch {
      // 隐私模式忽略
    }
  }, [wheelPages]);

  useEffect(() => {
    if (tab !== 'workflow') return;
    void workflowList()
      .then((value) => setWorkflows(value.workflows ?? []))
      .catch(() => undefined);
  }, [tab]);

  useEffect(() => {
    setSlots((current) => {
      const next = [...current];
      while (next.length < maxSlots) next.push(false);
      next.length = maxSlots;
      return next;
    });
  }, [maxSlots]);

  const running = status?.running ?? false;

  const start = useCallback(async () => {
    if (!dryRun && !window.confirm('真实自动嬗变会按识别到的槽位坐标点击背包，确认继续？')) return;
    try {
      const result = await magicBoxStart({
        dryRun,
        skipOccupancyRecognition: skipOccupancy,
        maxSlots,
        retryLimit,
        simulateSlots: dryRun ? slots.slice(0, maxSlots) : undefined,
        confirm: dryRun ? undefined : true,
      });
      if (!result.ok) {
        setError(result.error ?? '启动失败');
        return;
      }
      setError('');
      setNotice(
        `自动嬗变已启动（${dryRun ? '演练：使用下方槽位模拟' : '真实识别待接入，将读取视觉槽位'}）`,
      );
      await refresh();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [dryRun, maxSlots, refresh, retryLimit, skipOccupancy, slots]);

  const stop = useCallback(async () => {
    try {
      await magicBoxStop();
      setNotice('已请求停止自动嬗变');
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, []);

  const percent = useMemo(
    () => (status ? progressPercent({ processed: status.processed, total: status.total }) : 0),
    [status],
  );

  const featureName = (id: string | null): string => {
    if (!id) return '';
    return features.find((item) => item.id === id)?.name ?? id;
  };

  const assignToSelected = (featureId: string) => {
    setWheelPages((current) => assignSlot(current, wheelPage, selectedSlot, featureId));
  };

  const clearSelected = () => {
    setWheelPages((current) => clearSlot(current, wheelPage, selectedSlot));
  };

  const sectorPath = (index: number): string => {
    const cx = 100;
    const cy = 100;
    const radius = 86;
    const a0 = -90 + index * 45;
    const a1 = a0 + 45;
    const point = (angle: number) => {
      const rad = (angle * Math.PI) / 180;
      return [cx + radius * Math.cos(rad), cy + radius * Math.sin(rad)];
    };
    const [x0, y0] = point(a0);
    const [x1, y1] = point(a1);
    return `M ${cx} ${cy} L ${x0.toFixed(2)} ${y0.toFixed(2)} A ${radius} ${radius} 0 0 1 ${x1.toFixed(2)} ${y1.toFixed(2)} Z`;
  };

  return (
    <section className="mx-auto max-w-5xl space-y-4 p-6">
      <header className="flex flex-wrap items-center gap-2">
        <div>
          <h1 className="text-xl font-semibold text-ink">魔盒助手</h1>
          <p className="mt-1 text-[12px] text-sub">
            本地功能卡与自动嬗变状态机；轮盘拖拽、游戏内常驻菜单与呼出键后续打磨。无会员/云端入口。
          </p>
        </div>
        <span className="ml-auto rounded bg-[#eef1f6] px-2 py-0.5 text-[11px] text-sub">本地运行</span>
      </header>

      <div className="grid gap-4 lg:grid-cols-[290px_minmax(0,1fr)]">
        <section className="rounded-xl border border-line bg-surface p-3 shadow-card">
          <header className="flex flex-wrap items-center gap-2">
            <h2 className="text-[13px] font-semibold text-ink">轮盘</h2>
            <span className="text-[11.5px] text-sub">8 扇区 · 数字键 1-8（拖拽待接入，先点选指派）</span>
          </header>
          <svg viewBox="0 0 200 200" className="mx-auto mt-2 w-56" role="img" aria-label="魔盒轮盘">
            {Array.from({ length: WHEEL_SLOTS }, (_, index) => {
              const assigned = wheelPages[wheelPage]?.[index] ?? null;
              const active = selectedSlot === index;
              const mid = (-90 + index * 45 + 22.5) * (Math.PI / 180);
              const labelRadius = 56;
              const labelX = 100 + labelRadius * Math.cos(mid);
              const labelY = 100 + labelRadius * Math.sin(mid);
              return (
                <g key={index}>
                  <path
                    d={sectorPath(index)}
                    fill={assigned ? '#e8f7ef' : '#f2f4f7'}
                    stroke={active ? '#5E6AD2' : '#d6dae6'}
                    strokeWidth={active ? 2.5 : 1}
                    className="cursor-pointer"
                    onClick={() => setSelectedSlot(index)}
                  />
                  <text x={labelX} y={labelY} textAnchor="middle" fontSize="9.5" fill="#4a5262">
                    {assigned ? featureName(assigned).slice(0, 4) : `槽 ${index + 1}`}
                  </text>
                </g>
              );
            })}
            <circle cx="100" cy="100" r="34" fill="#ffffff" stroke="#d6dae6" />
            <text x="100" y="97" textAnchor="middle" fontSize="10" fill="#1F2329">魔盒助手</text>
            <text x="100" y="111" textAnchor="middle" fontSize="8.5" fill="#6f7478">数字键 1-8</text>
            <text x="100" y="122" textAnchor="middle" fontSize="8" fill="#6f7478">{wheelPageLabel(wheelPage)}</text>
          </svg>
          <div className="mt-1 flex items-center justify-center gap-1">
            {Array.from({ length: WHEEL_PAGES }, (_, index) => (
              <button
                key={index}
                type="button"
                aria-label={`第 ${index + 1} 页`}
                className={`h-2 w-2 rounded-full ${index === wheelPage ? 'bg-accent' : 'bg-[#d6dae6]'}`}
                onClick={() => setWheelPage(index)}
              />
            ))}
          </div>
          <p className="mt-2 text-[11.5px] text-sub">
            第 {selectedSlot + 1} 扇区 · 本页已指派 {assignedCount(wheelPages, wheelPage)}/8
          </p>
          <p className="mt-1 text-[11.5px] text-sub">选中扇区后，点右侧功能卡的“指派到此扇区”。</p>
          <button type="button" className={`${BUTTON} mt-2`} onClick={() => clearSelected()}>
            清除当前扇区
          </button>
        </section>

        <section className="rounded-xl border border-line bg-surface p-3 shadow-card">
        <header className="flex flex-wrap items-center gap-2">
          <h2 className="text-[13px] font-semibold text-ink">功能库</h2>
          <div className="flex items-center gap-1">
            <button
              type="button"
              className={`rounded px-2 py-0.5 text-[11.5px] ${
                tab === 'builtin' ? 'bg-accent text-white' : 'border border-line text-sub'
              }`}
              onClick={() => setTab('builtin')}
            >
              内置功能
            </button>
            <button
              type="button"
              className={`rounded px-2 py-0.5 text-[11.5px] ${
                tab === 'workflow' ? 'bg-accent text-white' : 'border border-line text-sub'
              }`}
              onClick={() => setTab('workflow')}
            >
              工作流
            </button>
          </div>
          <span className="text-[11.5px] text-sub">{featureSummary(features.length)}</span>
          <span className="ml-auto text-[11.5px] text-sub">呼出键：{callKey}（录制待接入）</span>
        </header>
        <div className="mt-2 flex flex-wrap items-center gap-2 text-[11.5px] text-sub">
          游戏内常驻菜单：
          {MENU_TOGGLES.map((item) => (
            <label key={item.id} className="flex items-center gap-1">
              <input
                type="checkbox"
                checked={menus[item.id] ?? false}
                onChange={(event) =>
                  setMenus((current) => ({ ...current, [item.id]: event.target.checked }))
                }
              />
              {item.label}
            </label>
          ))}
          <span>（联动待接入）</span>
        </div>
        {tab === 'workflow' ? (
          <div className="mt-2 space-y-1">
            {workflows.length === 0 ? (
              <p className="text-[12px] text-sub">暂无工作流；可在「工作流」页新建。</p>
            ) : (
              workflows.map((workflow) => (
                <div key={workflow.name} className="flex items-center gap-2 rounded-lg border border-line px-2 py-1 text-[12px]">
                  <span className="text-ink">{workflow.name}</span>
                  <span className="text-sub">{workflow.nodes} 节点</span>
                  <span className="ml-auto text-[11px] text-sub">复用工作流页运行</span>
                </div>
              ))
            )}
          </div>
        ) : null}
        <div className={`mt-2 grid gap-2 sm:grid-cols-2 lg:grid-cols-3 ${tab === 'builtin' ? '' : 'hidden'}`}>
          {features.map((feature) => {
            const badge = featureBadge(feature.status);
            return (
              <div key={feature.id} className="rounded-lg border border-line px-2 py-2">
                <div className="flex items-center gap-2">
                  <span className="text-[12.5px] text-ink">{feature.name}</span>
                  <span className={`ml-auto rounded px-1.5 py-0.5 text-[10.5px] ${badge.className}`}>
                    {badge.label}
                  </span>
                </div>
                <p className="mt-1 text-[11px] text-sub">{feature.hint}</p>
                <button
                  type="button"
                  className="mt-1 text-[10.5px] text-accent"
                  onClick={() => assignToSelected(feature.id)}
                >
                  指派到此扇区
                </button>
              </div>
            );
          })}
          {features.length === 0 ? <p className="text-[12px] text-sub">未连接到本地桥。</p> : null}
        </div>
        </section>
      </div>

      <section className="rounded-xl border border-line bg-surface p-3 shadow-card">
        <header className="flex flex-wrap items-center gap-2">
          <h2 className="text-[13px] font-semibold text-ink">自动嬗变</h2>
          <span
            className={`rounded px-2 py-0.5 text-[11px] ${
              running ? 'bg-[#e8f7ef] text-[#1f8a57]' : 'bg-[#eef1f6] text-sub'
            }`}
          >
            {running ? '运行中' : status?.done ? '已完成' : '待运行'}
          </span>
          <div className="ml-auto flex flex-wrap items-center gap-2 text-[12px]">
            <label className="flex items-center gap-1 text-sub">
              <input
                type="checkbox"
                checked={dryRun}
                onChange={(event) => setDryRun(event.target.checked)}
                disabled={running}
              />
              演练（用下方槽位模拟）
            </label>
            <label className="flex items-center gap-1 text-sub">
              <input
                type="checkbox"
                checked={skipOccupancy}
                onChange={(event) => setSkipOccupancy(event.target.checked)}
                disabled={running}
              />
              跳过背包占用识别
            </label>
            <label className="flex items-center gap-1 text-sub">
              槽位
              <select
                className="rounded border border-line bg-surface px-1.5 py-0.5"
                value={maxSlots}
                onChange={(event) => setMaxSlots(Number(event.target.value))}
                disabled={running}
              >
                {[3, 4, 5, 6, 8, 10, 12].map((value) => (
                  <option key={value} value={value}>
                    {value}
                  </option>
                ))}
              </select>
            </label>
            <label className="flex items-center gap-1 text-sub">
              重试
              <select
                className="rounded border border-line bg-surface px-1.5 py-0.5"
                value={retryLimit}
                onChange={(event) => setRetryLimit(Number(event.target.value))}
                disabled={running}
              >
                {[0, 1, 2, 3, 5].map((value) => (
                  <option key={value} value={value}>
                    {value}
                  </option>
                ))}
              </select>
            </label>
            <button type="button" className={BUTTON} onClick={() => void start()} disabled={running}>
              开始自动嬗变
            </button>
            <button type="button" className={BUTTON} onClick={() => void stop()} disabled={!running}>
              停止
            </button>
          </div>
        </header>

        <div className="mt-3">
          <p className="text-[11.5px] text-sub">演练槽位（勾选=有物品；仅演练模式使用）：</p>
          <div className="mt-1 flex flex-wrap gap-2">
            {slots.map((occupied, index) => (
              <label key={index} className="flex items-center gap-1 rounded border border-line px-2 py-1 text-[11.5px]">
                <input
                  type="checkbox"
                  checked={occupied}
                  disabled={running}
                  onChange={(event) =>
                    setSlots((current) =>
                      current.map((item, position) => (position === index ? event.target.checked : item)),
                    )
                  }
                />
                槽位 {index + 1}
              </label>
            ))}
          </div>
        </div>

        <div className="mt-3">
          <div className="flex items-center justify-between text-[12px] text-sub">
            <span>{status ? formatMagicProgress(status) : '—'}</span>
            <span>{percent}%</span>
          </div>
          <div className="mt-1 h-2 overflow-hidden rounded-full bg-[#eef1f6]">
            <div className="h-full rounded-full bg-accent transition-all" style={{ width: `${percent}%` }} />
          </div>
          <p className="mt-1 text-[11.5px] text-sub">
            最近动作：{status?.lastStep || '—'}
            {status ? ` · 点击 ${status.clicks ?? 0} 次` : ''}
            {status?.error ? ` · 错误：${status.error}` : ''}
          </p>
        </div>
      </section>

      {error ? (
        <p className="rounded-lg border border-[#f3c9c9] bg-[#fdf1f1] p-2 text-[12px] text-[#c23b3b]">{error}</p>
      ) : null}
      {notice && !error ? (
        <p className="rounded-lg border border-[#bfe8d2] bg-[#f1fbf5] p-2 text-[12px] text-[#1f8a57]">{notice}</p>
      ) : null}
    </section>
  );
}
