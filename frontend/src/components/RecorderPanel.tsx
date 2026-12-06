import { useCallback, useEffect, useState } from 'react';

import {
  recordClear,
  recordExport,
  recordSave,
  recordStart,
  recordStatus,
  recordStop,
  type MacroScheme,
  type RecordExport,
  type RecordStatus,
} from '../api/bridge';
import { exportSummary, recorderSummary } from '../pages/recorderModel';

const BUTTON =
  'rounded-lg border border-line bg-surface px-3 py-1.5 text-[12.5px] text-[#4a5262] disabled:opacity-40';

interface RecorderPanelProps {
  onScheme: (scheme: MacroScheme) => void;
}

/** 键鼠录制面板：开始/停止、导出为宏方案、保存录制；默认不录鼠标左键。 */
export default function RecorderPanel({ onScheme }: RecorderPanelProps) {
  const [status, setStatus] = useState<RecordStatus | null>(null);
  const [name, setName] = useState('my-recording');
  const [allowLeftMouse, setAllowLeftMouse] = useState(false);
  const [exported, setExported] = useState<RecordExport | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');

  const refresh = useCallback(async () => {
    try {
      const value = await recordStatus();
      setStatus(value);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    const timer = window.setInterval(() => {
      void refresh();
    }, 800);
    return () => window.clearInterval(timer);
  }, [refresh]);

  const start = useCallback(async () => {
    setBusy(true);
    try {
      const result = await recordStart(allowLeftMouse);
      if (!result.ok) {
        setError(result.error ?? '开始录制失败');
        return;
      }
      setError('');
      setNotice('开始录制：请操作游戏/窗口，完成后点“停止录制”。');
      await refresh();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setBusy(false);
    }
  }, [allowLeftMouse, refresh]);

  const stop = useCallback(async () => {
    try {
      const result = await recordStop();
      setNotice(result.wasRecording ? '已停止录制' : '当前没有在录制');
      await refresh();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [refresh]);

  const exportNow = useCallback(async () => {
    try {
      const result = await recordExport(name);
      if (!result.ok) {
        setError(result.error ?? '导出失败');
        return;
      }
      setExported(result);
      setError('');
      setNotice(exportSummary(result));
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [name]);

  const save = useCallback(async () => {
    try {
      const result = await recordSave(name);
      if (!result.ok) {
        setError(result.error ?? '保存失败');
        return;
      }
      setError('');
      setNotice(`已保存录制：${result.path ?? name}`);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [name]);

  const clear = useCallback(async () => {
    try {
      await recordClear();
      setExported(null);
      setNotice('已清空当前录制缓冲');
      await refresh();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [refresh]);

  const applyToScheme = useCallback(() => {
    if (!exported) return;
    onScheme(exported.scheme);
    setNotice('已把录制结果载入到上方宏方案（未保存，记得点保存）');
  }, [exported, onScheme]);

  const recording = status?.recording ?? false;

  return (
    <section className="rounded-xl border border-line bg-surface p-4 shadow-card">
      <header className="flex flex-wrap items-center gap-2">
        <h2 className="text-[15px] font-semibold text-ink">键鼠录制（低级钩子）</h2>
        <span
          className={`rounded px-2 py-0.5 text-[11px] ${
            recording ? 'bg-[#fdf1f1] text-[#c23b3b]' : 'bg-[#eef1f6] text-sub'
          }`}
        >
          {recording ? '录制中' : '未录制'}
        </span>
        <span className="ml-auto text-[12px] text-sub">{status ? recorderSummary(status) : '—'}</span>
      </header>

      <div className="mt-3 flex flex-wrap items-center gap-2">
        <button type="button" className={BUTTON} onClick={() => void start()} disabled={recording || busy}>
          开始录制
        </button>
        <button type="button" className={BUTTON} onClick={() => void stop()} disabled={!recording}>
          停止录制
        </button>
        <label className="flex items-center gap-1 text-[12px] text-sub">
          <input
            type="checkbox"
            checked={allowLeftMouse}
            onChange={(event) => setAllowLeftMouse(event.target.checked)}
            disabled={recording}
          />
          录制鼠标左键（默认关闭）
        </label>
        <span className="mx-1 h-5 w-px bg-slate-300" />
        <input
          className="w-40 rounded-lg border border-line bg-surface px-2 py-1.5 text-[12.5px]"
          value={name}
          onChange={(event) => setName(event.target.value)}
          placeholder="录制/方案名称"
        />
        <button type="button" className={BUTTON} onClick={() => void exportNow()}>
          导出为宏方案
        </button>
        <button type="button" className={BUTTON} onClick={() => void save()}>
          保存录制
        </button>
        <button type="button" className={BUTTON} onClick={() => void clear()}>
          清空缓冲
        </button>
      </div>

      {exported ? (
        <div className="mt-2 flex flex-wrap items-center gap-2 rounded-lg border border-line px-2 py-1.5 text-[12px]">
          <span className="text-sub">{exportSummary(exported)}</span>
          <button type="button" className={BUTTON} onClick={applyToScheme}>
            载入到宏方案
          </button>
        </div>
      ) : null}

      <p className="mt-2 text-[11.5px] text-sub">
        默认过滤程序自身注入的事件与鼠标左键；真实键鼠捕获需在非沙箱/桌面环境人工验证。
      </p>

      {error ? (
        <p className="mt-2 rounded-lg border border-[#f3c9c9] bg-[#fdf1f1] p-2 text-[12px] text-[#c23b3b]">{error}</p>
      ) : null}
      {notice && !error ? (
        <p className="mt-2 rounded-lg border border-[#bfe8d2] bg-[#f1fbf5] p-2 text-[12px] text-[#1f8a57]">{notice}</p>
      ) : null}
    </section>
  );
}
