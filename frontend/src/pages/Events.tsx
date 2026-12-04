import { useEffect, useMemo, useState } from 'react';

import { state as bridgeState, type BridgeEvent } from '../api/bridge';

/** 世界事件提醒：优先使用离线数据包中的真实时间表，本地时钟计算倒计时。 */

const FALLBACK: BridgeEvent[] = [
  { id: 'event.world_boss', name: '世界首领', periodMs: 3_600_000, offsetMs: 0, durationMs: 900_000 },
  { id: 'event.legion', name: '军团集结', periodMs: 1_800_000, offsetMs: 600_000, durationMs: 600_000 },
  { id: 'event.helltide', name: '地狱狂潮', periodMs: 4_500_000, offsetMs: 1_200_000, durationMs: 3_600_000 },
];

const FALLBACK_ANCHOR = 1_700_000_000_000;

function countdown(event: BridgeEvent, anchor: number, now: number) {
  if (event.periodMs === 0) return { active: false, remaining: 0 };
  const base = anchor + event.offsetMs;
  const start = now < base ? base : base + Math.floor((now - base) / event.periodMs) * event.periodMs;
  if (now >= start && now < start + event.durationMs) {
    return { active: true, remaining: start + event.durationMs - now };
  }
  if (now < start) return { active: false, remaining: start - now };
  return { active: false, remaining: start + event.periodMs - now };
}

function format(ms: number) {
  const total = Math.max(0, Math.floor(ms / 1000));
  const h = String(Math.floor(total / 3600)).padStart(2, '0');
  const m = String(Math.floor((total % 3600) / 60)).padStart(2, '0');
  const s = String(total % 60).padStart(2, '0');
  return `${h}:${m}:${s}`;
}

export default function Events() {
  const [now, setNow] = useState(() => Date.now());
  const [events, setEvents] = useState<BridgeEvent[]>(FALLBACK);
  const [anchor, setAnchor] = useState(FALLBACK_ANCHOR);
  const [source, setSource] = useState('内置事件表');

  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    void bridgeState()
      .then((value) => {
        if (value.ok && value.events.length > 0) {
          setEvents(value.events);
          setAnchor(value.anchorMs);
          setSource(`离线数据：${value.names} 地名 / ${value.pois} POI / ${value.events.length} 事件`);
        } else {
          setSource('离线数据缺失，已使用内置事件表');
        }
      })
      .catch(() => setSource('本地桥未连接，显示内置事件表'));
    return () => window.clearInterval(timer);
  }, []);

  const rows = useMemo(
    () =>
      events
        .map((event) => ({ event, ...countdown(event, anchor, now) }))
        .sort((left, right) => Number(right.active) - Number(left.active) || left.remaining - right.remaining),
    [anchor, events, now],
  );

  return (
    <section className="px-7 py-6">
      <h1 className="text-[19px] font-semibold text-ink">世界事件提醒</h1>
      <p className="mt-1 text-[12px] text-sub">
        按本地系统时间计算，不联网对时；时间表来自 data/offline/world-events-schedule.json
      </p>
      <p className="mt-1 text-[11.5px] text-[#98a1b0]">{source}</p>

      <ul className="mt-4 space-y-2">
        {rows.map(({ event, active, remaining }) => (
          <li
            key={event.id}
            className={`flex items-center gap-3 rounded-xl border bg-surface p-3 shadow-card ${
              active ? 'border-[#f0c98a]' : 'border-line'
            }`}
          >
            <span className={`text-[13.5px] ${active ? 'text-[#e8963a]' : 'text-ink'}`}>{event.name}</span>
            <span
              className={`rounded px-2 py-0.5 text-[11px] ${
                active ? 'bg-[#fff1dc] text-[#c47a1e]' : 'bg-[#f1f4f8] text-sub'
              }`}
            >
              {active ? '进行中' : '未开始'}
            </span>
            <span className="ml-auto font-mono text-[14px] text-ink">{format(remaining)}</span>
            <span className="text-[11.5px] text-sub">{active ? '距离结束' : '距离开始'}</span>
          </li>
        ))}
        {rows.length === 0 && <li className="text-[12.5px] text-sub">没有可用事件数据</li>}
      </ul>

      <p className="mt-4 text-[11.5px] text-[#98a1b0]">提醒通过系统原生通知发出；本页不发起任何外部网络请求。</p>
    </section>
  );
}
