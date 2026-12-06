import { useCallback, useEffect, useMemo, useState } from 'react';

import {
  macroSchemeDelete,
  macroSchemeGet,
  macroSchemeList,
  macroSchemeRun,
  macroSchemeSave,
  macroSchemeStatus,
  macroSchemeStop,
  type MacroRotationStep,
  type MacroScheme,
  type MacroSchemeStatus,
  type MacroSchemeSummary,
  type MacroTimedAction,
} from '../api/bridge';

function emptyScheme(): MacroScheme {
  return {
    id: 'scheme-local',
    name: '我的方案',
    enabled: true,
    rotationSteps: [],
    timedActions: [],
    skillSlot: { key: 'Q' },
    trigger: { key: 'M4', mode: 'click' },
  };
}

function newStep(index: number): MacroRotationStep {
  return {
    id: `r${Date.now()}-${index}`,
    action: 'tap',
    key: 'Q',
    delayMs: 500,
    enabled: true,
  };
}

function newTimed(index: number): MacroTimedAction {
  return {
    id: `t${Date.now()}-${index}`,
    atMs: 1000,
    action: 'tap',
    key: '1',
    enabled: true,
  };
}

import { schemeExportFileName } from '../pages/macroModel';
const BUTTON =
  'rounded-lg border border-line bg-surface px-3 py-1.5 text-[12.5px] text-[#4a5262] disabled:opacity-40';

interface MacroSchemePanelProps {
  incoming?: { scheme: MacroScheme; token: number } | null;
  onRequestRecord?: () => void;
}

/** 宏方案（时间线）：本地存储 + 按方案运行/停止/状态。 */
export default function MacroSchemePanel({ incoming, onRequestRecord }: MacroSchemePanelProps) {
  const [summaries, setSummaries] = useState<MacroSchemeSummary[]>([]);
  const [currentName, setCurrentName] = useState('');
  const [scheme, setScheme] = useState<MacroScheme>(emptyScheme);
  const [status, setStatus] = useState<MacroSchemeStatus | null>(null);
  const [mode, setMode] = useState<'compat' | 'turbo'>('compat');
  const [dryRun, setDryRun] = useState(true);
  const [advanced, setAdvanced] = useState('');
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');

  const refresh = useCallback(async () => {
    try {
      const result = await macroSchemeList();
      setSummaries(result.schemes ?? []);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, []);

  const load = useCallback(async (name: string) => {
    if (!name) return;
    try {
      const result = await macroSchemeGet(name);
      if (!result.ok) {
        setError(result.error ?? '读取方案失败');
        return;
      }
      setCurrentName(name);
      setScheme({ ...result.scheme, rotationSteps: result.scheme.rotationSteps ?? [], timedActions: result.scheme.timedActions ?? [] });
      setAdvanced(JSON.stringify(result.scheme, null, 2));
      setError('');
      setNotice(`已加载方案 ${name}`);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const incomingToken = incoming?.token;
  useEffect(() => {
    if (!incoming) return;
    const next = incoming.scheme;
    setScheme({
      ...next,
      rotationSteps: next.rotationSteps ?? [],
      timedActions: next.timedActions ?? [],
    });
    setAdvanced(JSON.stringify(next, null, 2));
    setNotice('已从录制导入方案（未保存，记得点保存）');
  }, [incoming, incomingToken]);

  useEffect(() => {
    const timer = window.setInterval(() => {
      void macroSchemeStatus()
        .then((value) => setStatus(value))
        .catch(() => undefined);
    }, 700);
    return () => window.clearInterval(timer);
  }, []);

  const rotationSteps = useMemo(() => scheme.rotationSteps ?? [], [scheme.rotationSteps]);
  const timedActions = useMemo(() => scheme.timedActions ?? [], [scheme.timedActions]);

  const updateStep = useCallback((index: number, patch: Partial<MacroRotationStep>) => {
    setScheme((current) => {
      const steps = [...(current.rotationSteps ?? [])];
      steps[index] = { ...steps[index], ...patch };
      return { ...current, rotationSteps: steps };
    });
  }, []);

  const updateTimed = useCallback((index: number, patch: Partial<MacroTimedAction>) => {
    setScheme((current) => {
      const actions = [...(current.timedActions ?? [])];
      actions[index] = { ...actions[index], ...patch };
      return { ...current, timedActions: actions };
    });
  }, []);

  const save = useCallback(async () => {
    let name = currentName;
    if (!name) {
      const raw = window.prompt('方案名称（字母/数字/下划线/短横线）', scheme.name || 'macro');
      if (!raw) return;
      name = raw.trim().replace(/[^A-Za-z0-9_-]/g, '-');
      if (!name) return;
    }
    try {
      const result = await macroSchemeSave(name, scheme);
      if (!result.ok) {
        setError(result.error ?? '保存失败');
        return;
      }
      setCurrentName(name);
      setNotice(`已保存 ${name}`);
      setError('');
      await refresh();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [currentName, refresh, scheme]);

  const remove = useCallback(async () => {
    if (!currentName) return;
    if (!window.confirm(`删除宏方案 ${currentName}？`)) return;
    try {
      const result = await macroSchemeDelete(currentName);
      setNotice(result.deleted ? `已删除 ${currentName}` : `未找到 ${currentName}`);
      setCurrentName('');
      setScheme(emptyScheme());
      await refresh();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [currentName, refresh]);

  const run = useCallback(async () => {
    try {
      const result = await macroSchemeRun({ scheme, mode, dryRun });
      if (!result.ok) {
        setError(result.error ?? '启动失败');
        return;
      }
      setError('');
      setNotice(
        `已启动（${result.mode ?? mode}${result.dryRun ? '，演练模式不注入真实输入' : '，真实输入'}）`,
      );
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [dryRun, mode, scheme]);

  const stop = useCallback(async () => {
    try {
      await macroSchemeStop();
      setNotice('已请求停止');
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, []);

  const applyAdvanced = useCallback(() => {
    try {
      const parsed: unknown = JSON.parse(advanced);
      if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
        setError('方案 JSON 必须是对象');
        return;
      }
      const next = parsed as MacroScheme;
      setScheme({
        ...next,
        rotationSteps: next.rotationSteps ?? [],
        timedActions: next.timedActions ?? [],
      });
      setError('');
      setNotice('已应用 JSON 方案（未保存）');
    } catch (caught) {
      setError(`方案 JSON 解析失败：${caught instanceof Error ? caught.message : String(caught)}`);
    }
  }, [advanced]);

  const running = status?.running ?? false;

  const exportScheme = () => {
    try {
      const blob = new Blob([`${JSON.stringify(scheme, null, 2)}\n`], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const link = document.createElement('a');
      link.href = url;
      link.download = schemeExportFileName(currentName || scheme.name || 'macro-scheme');
      link.click();
      URL.revokeObjectURL(url);
      setNotice('已导出方案 JSON');
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  };

  return (
    <section className="rounded-xl border border-line bg-surface p-4 shadow-card">
      <header className="flex flex-wrap items-center gap-2">
        <h2 className="text-[15px] font-semibold text-ink">宏方案（时间线）</h2>
        <span
          className={`rounded px-2 py-0.5 text-[11px] ${
            running ? 'bg-[#e8f7ef] text-[#1f8a57]' : 'bg-[#eef1f6] text-sub'
          }`}
        >
          {running ? `运行中 · ${status?.phase ?? ''}` : status?.phase ?? '待运行'}
        </span>
        <div className="ml-auto flex flex-wrap items-center gap-2">
          <select
            className="rounded-lg border border-line bg-surface px-2 py-1 text-[12.5px]"
            value={currentName}
            onChange={(event) => void load(event.target.value)}
          >
            <option value="">（未保存草稿）</option>
            {summaries.map((item) => (
              <option key={item.name} value={item.name}>
                {item.schemeName || item.name}（{item.rotationSteps} 步）
              </option>
            ))}
          </select>
          <button type="button" className={BUTTON} onClick={() => void save()}>
            保存
          </button>
          <button type="button" className={BUTTON} onClick={exportScheme}>
            导出
          </button>
          <button type="button" className={BUTTON} onClick={() => void remove()}>
            删除
          </button>
          <select
            className="rounded-lg border border-line bg-surface px-2 py-1 text-[12.5px]"
            value={mode}
            onChange={(event) => setMode(event.target.value as 'compat' | 'turbo')}
          >
            <option value="compat">兼容 8ms</option>
            <option value="turbo">极速 1ms</option>
          </select>
          <label className="flex items-center gap-1 text-[12px] text-sub">
            <input type="checkbox" checked={dryRun} onChange={(event) => setDryRun(event.target.checked)} />
            演练
          </label>
          <button type="button" className={BUTTON} onClick={() => void run()} disabled={running}>
            运行方案
          </button>
          <button type="button" className={BUTTON} onClick={() => void stop()} disabled={!running}>
            停止
          </button>
        </div>
      </header>

      <div className="mt-3 grid gap-3 lg:grid-cols-2">
        <div>
          <div className="flex items-center gap-2">
            <h3 className="text-[13px] font-semibold text-ink">连招循环</h3>
            <span
              className={`rounded px-2 py-0.5 text-[11px] ${
                scheme.enabled ? 'bg-[#e8f7ef] text-[#1f8a57]' : 'bg-[#eef1f6] text-sub'
              }`}
            >
              {scheme.enabled ? '已启用' : '待运行'}
            </span>
            <label className="flex items-center gap-1 text-[11.5px] text-sub">
              <input
                type="checkbox"
                checked={scheme.rotationTimingMode === 'human'}
                onChange={(event) =>
                  setScheme((current) => ({
                    ...current,
                    rotationTimingMode: event.target.checked ? 'human' : 'fixed',
                  }))
                }
              />
              拟人节奏
            </label>
            <button
              type="button"
              className={BUTTON}
              onClick={() => onRequestRecord?.()}
            >
              录制
            </button>
            <button
              type="button"
              className={BUTTON}
              onClick={() =>
                setScheme((current) => ({
                  ...current,
                  rotationSteps: [...(current.rotationSteps ?? []), newStep((current.rotationSteps ?? []).length)],
                }))
              }
            >
              + 步骤
            </button>
          </div>
          <div className="mt-2 space-y-1.5">
            {rotationSteps.map((step, index) => (
              <div key={step.id} className="flex flex-wrap items-center gap-1.5 rounded-lg border border-line px-2 py-1.5">
                <span className="w-4 text-[11px] text-sub">{index + 1}</span>
                <select
                  className="rounded border border-line bg-surface px-1.5 py-0.5 text-[12px]"
                  value={step.action}
                  onChange={(event) => updateStep(index, { action: event.target.value })}
                >
                  <option value="tap">单击</option>
                  <option value="down">按下</option>
                  <option value="up">抬起</option>
                  <option value="wait">等待</option>
                </select>
                <input
                  className="w-14 rounded border border-line bg-surface px-1.5 py-0.5 text-[12px]"
                  value={step.key}
                  onChange={(event) => updateStep(index, { key: event.target.value })}
                />
                <span className="text-[11px] text-sub">延迟</span>
                <input
                  type="number"
                  min={0}
                  max={60000}
                  className="w-16 rounded border border-line bg-surface px-1.5 py-0.5 text-[12px]"
                  value={step.delayMs}
                  onChange={(event) => updateStep(index, { delayMs: Number(event.target.value) })}
                />
                <label className="flex items-center gap-1 text-[11px] text-sub">
                  <input
                    type="checkbox"
                    checked={step.enabled}
                    onChange={(event) => updateStep(index, { enabled: event.target.checked })}
                  />
                  启用
                </label>
                <button
                  type="button"
                  className="text-[11px] text-sub disabled:opacity-30"
                  disabled={index === 0}
                  onClick={() =>
                    setScheme((current) => {
                      const steps = [...(current.rotationSteps ?? [])];
                      [steps[index - 1], steps[index]] = [steps[index], steps[index - 1]];
                      return { ...current, rotationSteps: steps };
                    })
                  }
                >
                  上移
                </button>
                <button
                  type="button"
                  className="text-[11px] text-sub disabled:opacity-30"
                  disabled={index === rotationSteps.length - 1}
                  onClick={() =>
                    setScheme((current) => {
                      const steps = [...(current.rotationSteps ?? [])];
                      [steps[index], steps[index + 1]] = [steps[index + 1], steps[index]];
                      return { ...current, rotationSteps: steps };
                    })
                  }
                >
                  下移
                </button>
                <button
                  type="button"
                  className="ml-auto text-[11px] text-[#c23b3b]"
                  onClick={() =>
                    setScheme((current) => ({
                      ...current,
                      rotationSteps: (current.rotationSteps ?? []).filter((_, item) => item !== index),
                    }))
                  }
                >
                  删除
                </button>
              </div>
            ))}
            {rotationSteps.length === 0 ? (
              <p className="text-[12px] text-sub">拖入技能生成连招循环步骤条（当前可先点“+ 步骤”）</p>
            ) : null}
          </div>
        </div>

        <div>
          <div className="flex items-center gap-2">
            <h3 className="text-[13px] font-semibold text-ink">定时动作 / 方案设置</h3>
            <button
              type="button"
              className={BUTTON}
              onClick={() =>
                setScheme((current) => ({
                  ...current,
                  timedActions: [...(current.timedActions ?? []), newTimed((current.timedActions ?? []).length)],
                }))
              }
            >
              + 定时
            </button>
          </div>
          <div className="mt-2 space-y-1.5">
            {timedActions.map((action, index) => (
              <div key={action.id} className="flex flex-wrap items-center gap-1.5 rounded-lg border border-line px-2 py-1.5">
                <input
                  type="number"
                  min={0}
                  className="w-20 rounded border border-line bg-surface px-1.5 py-0.5 text-[12px]"
                  value={action.atMs}
                  onChange={(event) => updateTimed(index, { atMs: Number(event.target.value) })}
                />
                <span className="text-[11px] text-sub">ms</span>
                <input
                  className="w-14 rounded border border-line bg-surface px-1.5 py-0.5 text-[12px]"
                  value={action.key}
                  onChange={(event) => updateTimed(index, { key: event.target.value })}
                />
                <label className="flex items-center gap-1 text-[11px] text-sub">
                  <input
                    type="checkbox"
                    checked={action.enabled}
                    onChange={(event) => updateTimed(index, { enabled: event.target.checked })}
                  />
                  启用
                </label>
                <button
                  type="button"
                  className="ml-auto text-[11px] text-[#c23b3b]"
                  onClick={() =>
                    setScheme((current) => ({
                      ...current,
                      timedActions: (current.timedActions ?? []).filter((_, item) => item !== index),
                    }))
                  }
                >
                  删除
                </button>
              </div>
            ))}
            <div className="flex flex-wrap items-center gap-2 rounded-lg border border-line px-2 py-1.5 text-[12px]">
              <span className="text-sub">方案名</span>
              <input
                className="w-40 rounded border border-line bg-surface px-1.5 py-0.5"
                value={scheme.name}
                onChange={(event) => setScheme((current) => ({ ...current, name: event.target.value }))}
              />
              <label className="flex items-center gap-1 text-sub">
                <input
                  type="checkbox"
                  checked={scheme.enabled}
                  onChange={(event) => setScheme((current) => ({ ...current, enabled: event.target.checked }))}
                />
                启用方案
              </label>
              <span className="text-sub">技能槽键</span>
              <input
                className="w-14 rounded border border-line bg-surface px-1.5 py-0.5"
                value={scheme.skillSlot?.key ?? ''}
                onChange={(event) =>
                  setScheme((current) => ({
                    ...current,
                    skillSlot: { ...(current.skillSlot ?? {}), key: event.target.value },
                  }))
                }
              />
            </div>
          </div>
          <details className="mt-2">
            <summary className="cursor-pointer text-[12px] text-sub">高级：整份方案 JSON</summary>
            <textarea
              className="mt-1 h-28 w-full rounded border border-line bg-[#fbfcfe] p-2 font-mono text-[11px]"
              value={advanced}
              onChange={(event) => setAdvanced(event.target.value)}
            />
            <div className="mt-1 flex items-center gap-2">
              <button type="button" className={BUTTON} onClick={applyAdvanced}>
                应用 JSON
              </button>
              <button
                type="button"
                className={BUTTON}
                onClick={() => setAdvanced(JSON.stringify(scheme, null, 2))}
              >
                导出到文本框
              </button>
            </div>
          </details>
        </div>
      </div>

      <div className="mt-3 grid gap-2 text-[12px] text-sub sm:grid-cols-4">
        <span>tick：{status?.ticks ?? 0}</span>
        <span>动作：{status?.actions ?? 0}</span>
        <span>最近：{status?.lastEntry ?? '—'}</span>
        <span className="truncate">错误：{status?.error ?? '—'}</span>
      </div>
      {error ? (
        <p className="mt-2 rounded-lg border border-[#f3c9c9] bg-[#fdf1f1] p-2 text-[12px] text-[#c23b3b]">{error}</p>
      ) : null}
      {notice && !error ? (
        <p className="mt-2 rounded-lg border border-[#bfe8d2] bg-[#f1fbf5] p-2 text-[12px] text-[#1f8a57]">{notice}</p>
      ) : null}
    </section>
  );
}
