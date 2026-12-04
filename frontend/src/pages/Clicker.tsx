import { useEffect, useRef, useState } from 'react';

import { capture, click, health, move, shotUrl, type CaptureResult } from '../api/bridge';
import { useToast } from '../ui/Toast';
import { playSound } from '../ui/sound';

/**
 * 鼠标连点器：先截图取点，再通过本地桥执行真实 SendInput 点击。
 * 未取点也可手填坐标；所有失败都会明确提示。
 */
export default function Clicker() {
  const [interval, setIntervalMs] = useState(100);
  const [clicks, setClicks] = useState(10);
  const [button, setButton] = useState('left');
  const [x, setX] = useState(960);
  const [y, setY] = useState(540);
  const [confirmed, setConfirmed] = useState(false);
  const [busy, setBusy] = useState(false);
  const [shot, setShot] = useState<CaptureResult | null>(null);
  const [screen, setScreen] = useState<{ width: number; height: number } | null>(null);
  const [result, setResult] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const imageRef = useRef<HTMLImageElement | null>(null);
  const toast = useToast();

  useEffect(() => {
    void health()
      .then((value) => setScreen(value.screen))
      .catch(() => undefined);
  }, []);

  const validation = (() => {
    if (interval < 10 || interval > 5000) return '间隔需在 10~5000ms';
    if (clicks < 1 || clicks > 200) return '次数需在 1~200';
    if (x < 0 || y < 0) return '坐标不能为负';
    if (screen && (x >= screen.width || y >= screen.height))
      return `坐标超出屏幕范围（${screen.width}×${screen.height}）`;
    if ((clicks - 1) * interval > 60_000) return '总时长不得超过 60 秒';
    return null;
  })();

  const grab = async () => {
    setBusy(true);
    setError(null);
    try {
      const value = await capture();
      if (value.ok) {
        setShot(value);
        if (value.width && value.height) setScreen({ width: value.width, height: value.height });
        toast.push('截图完成，点击图片取点', 'success');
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

  const pick = (event: React.MouseEvent<HTMLImageElement>) => {
    const image = imageRef.current;
    if (!image || !shot?.width || !shot?.height) return;
    const rect = image.getBoundingClientRect();
    const px = ((event.clientX - rect.left) / rect.width) * shot.width;
    const py = ((event.clientY - rect.top) / rect.height) * shot.height;
    setX(Math.round(px));
    setY(Math.round(py));
    setError(null);
  };

  const doMove = async () => {
    try {
      const value = await move(x, y);
      if (value.ok) {
        const message = `鼠标已移动到 (${x}, ${y})`;
        setResult(message);
        toast.push(message, 'success');
      } else {
        const message = value.error ?? '移动失败';
        setError(message);
        toast.push(message, 'error');
      }
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    }
  };

  const run = async () => {
    if (!confirmed) {
      const message = '请先勾选确认：将向屏幕发送真实鼠标点击';
      setError(message);
      toast.push(message, 'error');
      return;
    }
    if (validation) {
      setError(validation);
      toast.push(validation, 'error');
      return;
    }
    setBusy(true);
    setError(null);
    setResult(null);
    try {
      const value = await click({ x, y, clicks, intervalMs: interval, button });
      if (value.ok) {
        const message = `已发送 ${value.sent ?? 0} 次点击 → (${value.x}, ${value.y})`;
        setResult(message);
        toast.push(message, 'success');
        playSound('start');
      } else {
        const message = value.error ?? '点击失败';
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
      <h1 className="text-[19px] font-semibold text-ink">鼠标连点器</h1>
      <p className="mt-1 text-[12px] text-sub">
        通过本地桥调用系统 SendInput；先截图取点可避免手填坐标出错
      </p>

      <div className="mt-4 grid grid-cols-2 gap-3 sm:grid-cols-4">
        {(
          [
            ['间隔 ms', interval, setIntervalMs, 10, 10, 5000],
            ['次数', clicks, setClicks, 1, 1, 200],
            ['X 坐标', x, setX, 0, 1, 16384],
            ['Y 坐标', y, setY, 0, 1, 16384],
          ] as Array<[string, number, (value: number) => void, number, number, number]>
        ).map(([label, value, setter, min, step, max]) => (
          <label key={label} className="text-[12px] text-sub">
            {label}
            <input
              type="number"
              min={min}
              max={max}
              step={step}
              value={value}
              onChange={(event) => setter(Number(event.target.value))}
              className="mt-1 w-full rounded-lg border border-line bg-surface px-2.5 py-1.5 text-sm text-ink"
            />
          </label>
        ))}
      </div>

      <div className="mt-3 flex flex-wrap items-center gap-3 text-[12px] text-sub">
        鼠标键
        <select
          value={button}
          onChange={(event) => setButton(event.target.value)}
          className="rounded-lg border border-line bg-surface px-2 py-1 text-sm text-ink"
        >
          <option value="left">左键</option>
          <option value="right">右键</option>
          <option value="middle">中键</option>
        </select>
        <button
          type="button"
          onClick={() => void grab()}
          disabled={busy}
          className="rounded-lg border border-line bg-surface px-3 py-1 text-[12.5px] text-[#4a5262] disabled:opacity-40"
        >
          {busy ? '抓取中…' : '截图取点'}
        </button>
        <button
          type="button"
          onClick={() => void doMove()}
          className="rounded-lg border border-line bg-surface px-3 py-1 text-[12.5px] text-[#4a5262]"
        >
          移动到该点
        </button>
        <span>预计耗时 {(((clicks - 1) * interval) / 1000).toFixed(2)}s</span>
      </div>

      {shot?.name && (
        <div className="mt-3 rounded-xl border border-line bg-surface p-2 shadow-card">
          <p className="px-1 pb-1 text-[11.5px] text-sub">点击图片任意位置即可取点（按原始分辨率换算）</p>
          <img
            ref={imageRef}
            src={shotUrl(shot.name)}
            alt="屏幕截图"
            onClick={pick}
            className="w-full cursor-crosshair rounded-lg border border-line"
          />
          <p className="px-1 pt-1 text-[11.5px] text-sub">
            当前取点：({x}, {y}) · 截图 {shot.width}×{shot.height}
          </p>
        </div>
      )}

      <label className="mt-4 flex items-start gap-2 rounded-lg border border-[#f0d3a8] bg-[#fff8ec] p-3 text-[12px] text-[#8a6a2f]">
        <input
          type="checkbox"
          checked={confirmed}
          onChange={(event) => setConfirmed(event.target.checked)}
          className="mt-0.5 accent-[#e8963a]"
        />
        我确认：点击会真实作用在当前屏幕上，请先把鼠标位置留给目标窗口。
      </label>

      <div className="mt-4 flex items-center gap-3">
        <button
          type="button"
          disabled={busy}
          onClick={() => void run()}
          className="rounded-lg bg-accent px-4 py-2 text-sm text-white disabled:opacity-50"
        >
          {busy ? '执行中…' : '开始真实点击'}
        </button>
        <button
          type="button"
          onClick={() => {
            setResult(null);
            setError(null);
          }}
          className="rounded-lg border border-line px-4 py-2 text-sm text-sub"
        >
          清除
        </button>
      </div>

      {validation && <p className="mt-3 text-[12px] text-[#c23b3b]">{validation}</p>}
      {error && (
        <p className="mt-3 rounded-lg border border-[#f3c9c9] bg-[#fdf1f1] p-2.5 text-[12px] text-[#c23b3b]">{error}</p>
      )}
      {result && (
        <p className="mt-3 rounded-lg border border-[#bfe8d2] bg-[#f1fbf5] p-2.5 text-[12px] text-[#1f8a57]">{result}</p>
      )}
    </section>
  );
}
