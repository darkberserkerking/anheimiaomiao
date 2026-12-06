import { useEffect, useMemo, useState } from 'react';

import {
  macroRun,
  macroStatus,
  macroStop,
  type MacroProgress,
  type MacroScheme,
  type MacroStep,
} from '../api/bridge';
import MacroSchemePanel from '../components/MacroSchemePanel';
import RecorderPanel from '../components/RecorderPanel';
import {
  AUTO_ABILITIES,
  DEFAULT_SKILL_NAMES,
  OUTPUT_MODES,
  SKILL_SLOT_COUNT,
  TRIGGER_MODES,
  abilityBadge,
  slotLabel,
} from './macroModel';
import { useToast } from '../ui/Toast';

/**
 * 按键宏：把步骤编译成桥接的宏计划并真实执行（SendInput）。
 * 运行中轮询进度，支持随时停止；校验错误在本地先拦一次。
 */

type Row =
  | { id: string; type: 'key'; key: string; holdMs: number }
  | { id: string; type: 'click'; x: number; y: number; clicks: number; intervalMs: number }
  | { id: string; type: 'wait'; ms: number };

const KEYS = ['Q', 'W', 'E', 'R', '1', '2', '3', '4', 'SPACE', 'TAB'];

const newRow = (type: Row['type']): Row => {
  const id = `${type}-${Date.now()}-${Math.random().toString(16).slice(2, 6)}`;
  if (type === 'key') return { id, type, key: 'Q', holdMs: 80 };
  if (type === 'click') return { id, type, x: 960, y: 540, clicks: 1, intervalMs: 100 };
  return { id, type, ms: 200 };
};

export default function MacroWorkbench() {
  const [imported, setImported] = useState<{ scheme: MacroScheme; token: number } | null>(null);
  const [rows, setRows] = useState<Row[]>([
    { id: 'k1', type: 'key', key: 'Q', holdMs: 80 },
    { id: 'k2', type: 'key', key: 'W', holdMs: 120 },
    { id: 'w1', type: 'wait', ms: 200 },
  ]);
  const [repeat, setRepeat] = useState(1);
  const [progress, setProgress] = useState<MacroProgress | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const toast = useToast();
  const [abilities, setAbilities] = useState<Record<string, boolean>>(() =>
    Object.fromEntries(AUTO_ABILITIES.map((ability) => [ability.id, false])),
  );
  const [skillNames, setSkillNames] = useState<string[]>(() => [...DEFAULT_SKILL_NAMES]);
  const [menuKey, setMenuKey] = useState('HOME');
  const [triggerKey, setTriggerKey] = useState('M4');
  const [triggerMode, setTriggerMode] = useState('hold');
  const [outputMode, setOutputMode] = useState('standard');
  const [processName, setProcessName] = useState('Diablo IV.exe');
  const [macroHud, setMacroHud] = useState(true);

  const running = progress?.running ?? false;

  const validation = useMemo(() => {
    if (rows.length === 0) return '至少需要一个步骤';
    if (rows.length > 200) return '步骤最多 200 个';
    if (repeat < 1 || repeat > 100) return '重复次数需在 1~100';
    for (const [index, row] of rows.entries()) {
      if (row.type === 'click') {
        if (row.x < 0 || row.y < 0) return `第 ${index + 1} 步坐标不能为负`;
        if (row.clicks < 1 || row.clicks > 200) return `第 ${index + 1} 步点击次数需在 1~200`;
        if (row.intervalMs < 10 || row.intervalMs > 5000)
          return `第 ${index + 1} 步间隔需在 10~5000ms`;
      }
      if (row.type === 'wait' && (row.ms < 0 || row.ms > 60000))
        return `第 ${index + 1} 步等待需在 0~60000ms`;
    }
    return null;
  }, [repeat, rows]);

  const total = rows.length * repeat;

  useEffect(() => {
    if (!running) return;
    const timer = window.setInterval(() => {
      void macroStatus()
        .then((value) => {
          setProgress(value);
          if (value.error) setError(value.error);
        })
        .catch(() => undefined);
    }, 300);
    return () => window.clearInterval(timer);
  }, [running]);

  const plan = (): MacroStep[] =>
    rows.map((row) => {
      if (row.type === 'key') return { type: 'key', key: row.key, holdMs: row.holdMs };
      if (row.type === 'click')
        return {
          type: 'click',
          x: row.x,
          y: row.y,
          clicks: row.clicks,
          intervalMs: row.intervalMs,
          button: 'left',
        };
      return { type: 'wait', ms: row.ms };
    });

  const start = async () => {
    setError(null);
    setNotice(null);
    if (validation) {
      setError(validation);
      return;
    }
    try {
      const result = await macroRun(plan(), repeat);
      if (!result.ok) {
        const message = result.error ?? '启动失败';
        setError(message);
        toast.push(message, 'error');
        return;
      }
      const message = `已启动，共 ${result.total ?? total} 个动作`;
      setNotice(message);
      toast.push(message, 'success');
      setProgress({
        running: true,
        finished: false,
        step: 0,
        done: 0,
        total: result.total ?? total,
        error: null,
      });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    }
  };

  const stop = async () => {
    try {
      await macroStop();
      setNotice('已请求停止');
      toast.push('已请求停止', 'info');
      const value = await macroStatus();
      setProgress(value);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    }
  };

  const percent =
    progress && progress.total > 0 ? Math.min(100, Math.round((progress.done / progress.total) * 100)) : 0;

  return (
    <section className="px-7 py-6">
      <header className="flex items-center">
        <div>
          <h1 className="text-[19px] font-semibold text-ink">按键宏</h1>
          <p className="mt-1 text-[12px] text-sub">
            步骤 → 真实 SendInput；运行中可随时停止（也可用 CTRL+F12 之外的桥停止按钮）
          </p>
        </div>
        <div className="ml-auto flex items-center gap-2">
          <button
            type="button"
            onClick={() => void start()}
            disabled={running}
            className="rounded-lg bg-accent px-4 py-2 text-sm text-white disabled:opacity-50"
          >
            开始执行
          </button>
          <button
            type="button"
            onClick={() => void stop()}
            disabled={!running}
            className="rounded-lg border border-[#f3c9c9] bg-[#fdf1f1] px-4 py-2 text-sm text-[#c23b3b] disabled:opacity-40"
          >
            停止
          </button>
        </div>
      </header>

      <div className="mt-4 grid gap-4 lg:grid-cols-[minmax(0,1fr)_320px]">
        <MacroSchemePanel
          incoming={imported}
          onRequestRecord={() =>
            document.getElementById('macro-recorder')?.scrollIntoView({ behavior: 'smooth' })
          }
        />

        <section className="rounded-xl border border-line bg-surface p-3 shadow-card">
          <h2 className="text-[13px] font-semibold text-ink">策略配置</h2>
          <div className="mt-2 space-y-2 text-[12px]">
            <label className="flex flex-wrap items-center gap-2 text-sub">
              <span className="w-24">游戏内菜单呼出键</span>
              <input
                className="flex-1 rounded border border-line bg-surface px-1.5 py-0.5"
                value={menuKey}
                onChange={(event) => setMenuKey(event.target.value)}
              />
            </label>
            <label className="flex flex-wrap items-center gap-2 text-sub">
              <span className="w-24">触发按键</span>
              <input
                className="flex-1 rounded border border-line bg-surface px-1.5 py-0.5"
                value={triggerKey}
                onChange={(event) => setTriggerKey(event.target.value)}
              />
            </label>
            <label className="flex flex-wrap items-center gap-2 text-sub">
              <span className="w-24">触发模式</span>
              <select
                className="rounded border border-line bg-surface px-1.5 py-0.5"
                value={triggerMode}
                onChange={(event) => setTriggerMode(event.target.value)}
              >
                {TRIGGER_MODES.map((item) => (
                  <option key={item.value} value={item.value}>
                    {item.label}
                  </option>
                ))}
              </select>
            </label>
            <label className="flex flex-wrap items-center gap-2 text-sub">
              <span className="w-24">输出方式</span>
              <select
                className="rounded border border-line bg-surface px-1.5 py-0.5"
                value={outputMode}
                onChange={(event) => setOutputMode(event.target.value)}
              >
                {OUTPUT_MODES.map((item) => (
                  <option key={item.value} value={item.value} disabled={item.disabled}>
                    {item.label}
                  </option>
                ))}
              </select>
            </label>
            <label className="flex flex-wrap items-center gap-2 text-sub">
              <span className="w-24">目标进程</span>
              <input
                className="flex-1 rounded border border-line bg-surface px-1.5 py-0.5"
                value={processName}
                onChange={(event) => setProcessName(event.target.value)}
              />
            </label>
            <label className="flex items-center gap-1 text-sub">
              <input
                type="checkbox"
                checked={macroHud}
                onChange={(event) => setMacroHud(event.target.checked)}
              />
              宏状态 HUD
            </label>
            <p className="text-[11px] text-sub">
              本卡为本地 UI 配置（后端执行参数/进程过滤联动待接入）；手柄/G HUB 需外部驱动。
            </p>
          </div>
        </section>
      </div>

      <div className="mt-4" id="macro-recorder">
        <RecorderPanel onScheme={(scheme) => setImported({ scheme, token: Date.now() })} />
      </div>

      <section className="mt-5 rounded-xl border border-line bg-surface p-3 shadow-card">
        <header className="flex flex-wrap items-center gap-2">
          <h2 className="text-[14px] font-semibold text-ink">自动能力</h2>
          <span className="text-[11.5px] text-sub">默认关闭；参数面板待接入，仅保存本地开关状态</span>
        </header>
        <div className="mt-2 grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
          {AUTO_ABILITIES.map((ability) => {
            const enabled = abilities[ability.id] ?? false;
            const badge = abilityBadge(enabled);
            return (
              <label key={ability.id} className="flex items-center gap-2 rounded-lg border border-line px-2 py-1.5">
                <input
                  type="checkbox"
                  checked={enabled}
                  onChange={(event) =>
                    setAbilities((current) => ({ ...current, [ability.id]: event.target.checked }))
                  }
                />
                <span className="text-[12.5px] text-ink">{ability.name}</span>
                <span className={`ml-auto rounded px-1.5 py-0.5 text-[10.5px] ${badge.className}`}>
                  {badge.label}
                </span>
              </label>
            );
          })}
        </div>
      </section>

      <section className="mt-4 rounded-xl border border-line bg-surface p-3 shadow-card">
        <header className="flex flex-wrap items-center gap-2">
          <h2 className="text-[14px] font-semibold text-ink">技能策略</h2>
          <span className="text-[11.5px] text-sub">6 个技能槽；点击槽位选技能 / 拖拽排序待接入</span>
        </header>
        <div className="mt-2 grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
          {Array.from({ length: SKILL_SLOT_COUNT }, (_, index) => (
            <div key={index} className="rounded-lg border border-line px-2 py-2">
              <div className="flex items-center gap-2">
                <span className="text-[11px] text-sub">#{index + 1}</span>
                <span className="text-[12px] text-sub">空闲</span>
              </div>
              <input
                className="mt-1 w-full rounded border border-line bg-surface px-1.5 py-0.5 text-[12px]"
                value={skillNames[index] ?? ''}
                onChange={(event) =>
                  setSkillNames((current) => current.map((item, position) => (position === index ? event.target.value : item)))
                }
                placeholder={slotLabel(index, [])}
              />
            </div>
          ))}
        </div>
      </section>

      <h2 className="mt-6 text-[15px] font-semibold text-ink">快速步骤（临时执行）</h2>
      <p className="mt-1 text-[12px] text-sub">见下方：步骤 → SendInput，适合临时连按；持久化请用上方宏方案。</p>

      <div className="mt-4 space-y-2">
        {rows.map((row, index) => (
          <div
            key={row.id}
            className="flex flex-wrap items-center gap-2 rounded-xl border border-line bg-surface px-3 py-2.5 shadow-card"
          >
            <span className="w-6 text-[12px] text-[#98a1b0]">{index + 1}</span>
            <select
              value={row.type}
              onChange={(event) => {
                const next = event.target.value as Row['type'];
                setRows((previous) => previous.map((item) => (item.id === row.id ? newRow(next) : item)));
              }}
              className="rounded-lg border border-line bg-surface px-2 py-1 text-[13px]"
            >
              <option value="key">按键</option>
              <option value="click">点击</option>
              <option value="wait">等待</option>
            </select>

            {row.type === 'key' && (
              <>
                <select
                  value={row.key}
                  onChange={(event) =>
                    setRows((previous) =>
                      previous.map((item) =>
                        item.id === row.id && item.type === 'key'
                          ? { ...item, key: event.target.value }
                          : item,
                      ),
                    )
                  }
                  className="rounded-lg border border-line bg-surface px-2 py-1 text-[13px]"
                >
                  {KEYS.map((key) => (
                    <option key={key} value={key}>
                      {key}
                    </option>
                  ))}
                </select>
                <span className="text-[12px] text-sub">按住</span>
                <input
                  type="number"
                  min={0}
                  max={5000}
                  step={10}
                  value={row.holdMs}
                  onChange={(event) =>
                    setRows((previous) =>
                      previous.map((item) =>
                        item.id === row.id && item.type === 'key'
                          ? { ...item, holdMs: Number(event.target.value) }
                          : item,
                      ),
                    )
                  }
                  className="w-20 rounded-lg border border-line bg-surface px-2 py-1 text-[13px]"
                />
                <span className="text-[12px] text-sub">ms</span>
              </>
            )}

            {row.type === 'click' && (
              <>
                <span className="text-[12px] text-sub">X</span>
                <input
                  type="number"
                  value={row.x}
                  onChange={(event) =>
                    setRows((previous) =>
                      previous.map((item) =>
                        item.id === row.id && item.type === 'click'
                          ? { ...item, x: Number(event.target.value) }
                          : item,
                      ),
                    )
                  }
                  className="w-20 rounded-lg border border-line bg-surface px-2 py-1 text-[13px]"
                />
                <span className="text-[12px] text-sub">Y</span>
                <input
                  type="number"
                  value={row.y}
                  onChange={(event) =>
                    setRows((previous) =>
                      previous.map((item) =>
                        item.id === row.id && item.type === 'click'
                          ? { ...item, y: Number(event.target.value) }
                          : item,
                      ),
                    )
                  }
                  className="w-20 rounded-lg border border-line bg-surface px-2 py-1 text-[13px]"
                />
                <span className="text-[12px] text-sub">次数</span>
                <input
                  type="number"
                  min={1}
                  max={200}
                  value={row.clicks}
                  onChange={(event) =>
                    setRows((previous) =>
                      previous.map((item) =>
                        item.id === row.id && item.type === 'click'
                          ? { ...item, clicks: Number(event.target.value) }
                          : item,
                      ),
                    )
                  }
                  className="w-16 rounded-lg border border-line bg-surface px-2 py-1 text-[13px]"
                />
                <span className="text-[12px] text-sub">间隔</span>
                <input
                  type="number"
                  min={10}
                  max={5000}
                  step={10}
                  value={row.intervalMs}
                  onChange={(event) =>
                    setRows((previous) =>
                      previous.map((item) =>
                        item.id === row.id && item.type === 'click'
                          ? { ...item, intervalMs: Number(event.target.value) }
                          : item,
                      ),
                    )
                  }
                  className="w-20 rounded-lg border border-line bg-surface px-2 py-1 text-[13px]"
                />
              </>
            )}

            {row.type === 'wait' && (
              <>
                <input
                  type="number"
                  min={0}
                  max={60000}
                  step={50}
                  value={row.ms}
                  onChange={(event) =>
                    setRows((previous) =>
                      previous.map((item) =>
                        item.id === row.id && item.type === 'wait'
                          ? { ...item, ms: Number(event.target.value) }
                          : item,
                      ),
                    )
                  }
                  className="w-24 rounded-lg border border-line bg-surface px-2 py-1 text-[13px]"
                />
                <span className="text-[12px] text-sub">ms</span>
              </>
            )}

            <div className="ml-auto flex items-center gap-2">
              <button
                type="button"
                disabled={index === 0 || running}
                onClick={() =>
                  setRows((previous) => {
                    const next = [...previous];
                    [next[index - 1], next[index]] = [next[index], next[index - 1]];
                    return next;
                  })
                }
                className="text-[12px] text-sub disabled:opacity-30"
              >
                上移
              </button>
              <button
                type="button"
                disabled={running}
                onClick={() => setRows((previous) => previous.filter((item) => item.id !== row.id))}
                className="text-[12px] text-[#c23b3b] disabled:opacity-30"
              >
                删除
              </button>
            </div>
          </div>
        ))}
      </div>

      <div className="mt-3 flex flex-wrap items-center gap-2">
        <button
          type="button"
          onClick={() => setRows((previous) => [...previous, newRow('key')])}
          disabled={running}
          className="rounded-lg border border-line bg-surface px-3 py-1.5 text-[12.5px] text-[#4a5262] disabled:opacity-40"
        >
          + 按键
        </button>
        <button
          type="button"
          onClick={() => setRows((previous) => [...previous, newRow('click')])}
          disabled={running}
          className="rounded-lg border border-line bg-surface px-3 py-1.5 text-[12.5px] text-[#4a5262] disabled:opacity-40"
        >
          + 点击
        </button>
        <button
          type="button"
          onClick={() => setRows((previous) => [...previous, newRow('wait')])}
          disabled={running}
          className="rounded-lg border border-line bg-surface px-3 py-1.5 text-[12.5px] text-[#4a5262] disabled:opacity-40"
        >
          + 等待
        </button>
        <label className="ml-2 flex items-center gap-2 text-[12.5px] text-sub">
          重复
          <input
            type="number"
            min={1}
            max={100}
            value={repeat}
            disabled={running}
            onChange={(event) => setRepeat(Number(event.target.value))}
            className="w-16 rounded-lg border border-line bg-surface px-2 py-1 text-[13px]"
          />
          次
        </label>
        <span className="ml-auto text-[12px] text-sub">共 {total} 个动作</span>
      </div>

      {(progress || running) && (
        <div className="mt-4 rounded-xl border border-line bg-surface p-3 shadow-card">
          <div className="flex items-center justify-between text-[12.5px] text-[#4a5262]">
            <span>
              {running ? `执行中：第 ${progress?.step ?? 0} 步` : progress?.finished ? '已完成' : '未运行'}
            </span>
            <span>
              {progress?.done ?? 0} / {progress?.total ?? total}
            </span>
          </div>
          <div className="mt-2 h-2 overflow-hidden rounded-full bg-[#eef1f6]">
            <div className="h-full rounded-full bg-accent transition-all" style={{ width: `${percent}%` }} />
          </div>
        </div>
      )}

      {validation && <p className="mt-3 text-[12px] text-[#c23b3b]">{validation}</p>}
      {error && (
        <p className="mt-3 rounded-lg border border-[#f3c9c9] bg-[#fdf1f1] p-2.5 text-[12px] text-[#c23b3b]">
          {error}
        </p>
      )}
      {notice && !error && (
        <p className="mt-3 rounded-lg border border-[#bfe8d2] bg-[#f1fbf5] p-2.5 text-[12px] text-[#1f8a57]">
          {notice}
        </p>
      )}
    </section>
  );
}
