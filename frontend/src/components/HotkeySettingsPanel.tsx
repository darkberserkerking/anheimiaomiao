import { useCallback, useEffect, useState } from 'react';

import {
  hotkeyList,
  hotkeyRegister,
  hotkeyUnregister,
  type HotkeyEntry,
} from '../api/bridge';
import { actionLabel, formatHotkey, HOTKEY_ACTIONS } from '../pages/hotkeyModel';

const BUTTON =
  'rounded-lg border border-line bg-surface px-3 py-1.5 text-[12.5px] text-[#4a5262] disabled:opacity-40';

/** 全局热键设置：录制/手动填写组合键，注册到桥端；只允许本地安全动作。 */
export default function HotkeySettingsPanel() {
  const [entries, setEntries] = useState<HotkeyEntry[]>([]);
  const [action, setAction] = useState(HOTKEY_ACTIONS[0].action);
  const [draft, setDraft] = useState('');
  const [recording, setRecording] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');

  const refresh = useCallback(async () => {
    try {
      const result = await hotkeyList();
      setEntries(result.hotkeys ?? []);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const register = useCallback(async () => {
    if (!draft.trim()) {
      setError('请先录制或填写组合键，例如 CTRL+ALT+F12');
      return;
    }
    setBusy(true);
    try {
      const result = await hotkeyRegister(draft.trim(), action);
      if (!result.ok) {
        setError(result.error ?? '注册失败');
        return;
      }
      setError('');
      setNotice(`已注册 ${draft.trim()} → ${actionLabel(action)}`);
      await refresh();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setBusy(false);
    }
  }, [action, draft, refresh]);

  const unregister = useCallback(
    async (id: number) => {
      try {
        const result = await hotkeyUnregister(id);
        if (!result.ok) {
          setError(result.error ?? '注销失败');
          return;
        }
        setNotice(result.removed ? '已注销热键' : '该热键已不存在');
        await refresh();
      } catch (caught) {
        setError(caught instanceof Error ? caught.message : String(caught));
      }
    },
    [refresh],
  );

  const capture = useCallback((event: React.KeyboardEvent<HTMLDivElement>) => {
    if (!recording) return;
    event.preventDefault();
    const text = formatHotkey({
      key: event.key,
      ctrlKey: event.ctrlKey,
      altKey: event.altKey,
      shiftKey: event.shiftKey,
      metaKey: event.metaKey,
    });
    if (!text) return;
    setDraft(text);
    setRecording(false);
    setError('');
  }, [recording]);

  return (
    <section className="rounded-lg border border-line bg-surface p-4">
      <header className="flex flex-wrap items-center gap-2">
        <h2 className="text-[15px] font-semibold text-ink">全局热键</h2>
        <span className="text-[12px] text-sub">仅绑定本地安全动作（停止/急停），不含任意脚本执行</span>
      </header>

      <div className="mt-3 flex flex-wrap items-center gap-2">
        <select
          className="rounded-lg border border-line bg-surface px-2 py-1.5 text-[12.5px]"
          value={action}
          onChange={(event) => setAction(event.target.value)}
        >
          {HOTKEY_ACTIONS.map((item) => (
            <option key={item.action} value={item.action}>
              {item.label}（{item.action}）
            </option>
          ))}
        </select>
        <input
          className="w-56 rounded-lg border border-line bg-surface px-2 py-1.5 text-[12.5px]"
          value={draft}
          placeholder="录制或输入，如 CTRL+ALT+F12"
          onChange={(event) => setDraft(event.target.value)}
          onFocus={() => setRecording(false)}
        />
        <div
          role="button"
          tabIndex={0}
          onKeyDown={capture}
          onClick={() => setRecording(true)}
          className={`rounded-lg border px-3 py-1.5 text-[12.5px] ${
            recording
              ? 'border-accent bg-accent text-white'
              : 'border-line bg-surface text-[#4a5262]'
          }`}
        >
          {recording ? '请按下组合键…' : '录制'}
        </div>
        <button type="button" className={BUTTON} onClick={() => void register()} disabled={busy}>
          注册热键
        </button>
      </div>

      <p className="mt-2 text-[11.5px] text-sub">
        提示：组合键需含至少一个修饰键（CTRL/ALT/SHIFT/WIN）与非鼠标主键；已被其他程序占用的组合会明确报错。
        全局急停的默认组合仍为 CTRL+F12（由桥的 all-stop 动作承担）。
      </p>

      <div className="mt-3 space-y-1.5">
        {entries.length === 0 ? (
          <p className="text-[12px] text-sub">还没有注册热键。</p>
        ) : (
          entries.map((entry) => (
            <div key={entry.id} className="flex items-center gap-2 rounded-lg border border-line px-2 py-1.5">
              <span className="font-mono text-[12px] text-ink">{entry.hotkey}</span>
              <span className="text-[11.5px] text-sub">→ {actionLabel(entry.action)}</span>
              <button type="button" className="ml-auto text-[11.5px] text-[#c23b3b]" onClick={() => void unregister(entry.id)}>
                注销
              </button>
            </div>
          ))
        )}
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
