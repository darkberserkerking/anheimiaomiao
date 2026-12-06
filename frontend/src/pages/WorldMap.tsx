import { useCallback, useEffect, useMemo, useState } from 'react';

import {
  mapData,
  mapPath,
  mapSearch,
  type MapData,
  type MapPoint,
  type MapSearchResult,
} from '../api/bridge';
import { pathSummary, poiColor, scalePoint } from './mapModel';

const BUTTON =
  'rounded-lg border border-line bg-surface px-3 py-1.5 text-[12.5px] text-[#4a5262] disabled:opacity-40';
const VIEWPORT = { width: 820, height: 520 };

const KIND_LABELS: Record<string, string> = {
  altar: '圣坛',
  chest: '宝箱',
  event: '事件',
  vendor: '商人',
};

/** 地图导航：离线地图数据、图层、搜索、A* 寻路预览（人物定位/点击行走待接入）。 */
export default function WorldMap() {
  const [data, setData] = useState<MapData | null>(null);
  const [visibleKinds, setVisibleKinds] = useState<string[]>([]);
  const [query, setQuery] = useState('');
  const [results, setResults] = useState<MapSearchResult[]>([]);
  const [target, setTarget] = useState<MapPoint | null>(null);
  const [targetName, setTargetName] = useState('');
  const [start, setStart] = useState<MapPoint>({ x: 40, y: 40 });
  const [path, setPath] = useState<MapPoint[]>([]);
  const [pathInfo, setPathInfo] = useState('');
  const [error, setError] = useState('');

  useEffect(() => {
    void mapData()
      .then((value) => {
        setData(value);
        setVisibleKinds(value.kinds ?? []);
      })
      .catch((caught) => setError(caught instanceof Error ? caught.message : String(caught)));
  }, []);

  const bounds = useMemo(() => data?.bounds ?? { width: 800, height: 600 }, [data?.bounds]);

  const toggleKind = useCallback((kind: string) => {
    setVisibleKinds((current) =>
      current.includes(kind) ? current.filter((item) => item !== kind) : [...current, kind],
    );
  }, []);

  const runSearch = useCallback(async () => {
    if (!query.trim()) {
      setResults([]);
      return;
    }
    try {
      const value = await mapSearch(query.trim());
      setResults(value.results ?? []);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [query]);

  const pick = useCallback(
    (result: MapSearchResult) => {
      if (typeof result.x === 'number' && typeof result.y === 'number') {
        setTarget({ x: result.x, y: result.y });
        setTargetName(result.name);
        setPath([]);
        setPathInfo('');
      } else {
        setTargetName(result.name);
        setPath([]);
        setPathInfo('该条目没有坐标（地名/区域），无法直接寻路。');
      }
    },
    [],
  );

  const findPath = useCallback(async () => {
    if (!target) {
      setError('先搜索并选择一个带坐标的目标（POI）');
      return;
    }
    try {
      const value = await mapPath({ from: start, to: target });
      if (!value.ok || !value.path) {
        setError(value.error ?? '寻路失败');
        return;
      }
      setError('');
      setPath(value.path);
      setPathInfo(pathSummary(value));
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [start, target]);

  const visiblePois = useMemo(
    () => (data?.pois ?? []).filter((poi) => visibleKinds.includes(poi.kind)),
    [data?.pois, visibleKinds],
  );

  return (
    <section className="mx-auto max-w-6xl space-y-4 p-6">
      <header className="flex flex-wrap items-center gap-2">
        <div>
          <h1 className="text-xl font-semibold text-ink">地图 · 自动寻路</h1>
          <p className="mt-1 text-[12px] text-sub">
            离线地图数据（区域/兴趣点/巡游路线）+ 本地 A* 路径预览；人物实时定位与点击行走待接入。
          </p>
        </div>
        <span className="ml-auto rounded bg-[#eef1f6] px-2 py-0.5 text-[11px] text-sub">
          {data ? `${data.pois.length} 兴趣点 / ${data.namesCount} 地名` : '加载中…'}
        </span>
      </header>

      <div className="flex flex-wrap items-center gap-2 rounded-xl border border-line bg-surface px-3 py-2 text-[12px]">
        <input
          className="w-56 rounded border border-line bg-surface px-2 py-1"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter') void runSearch();
          }}
          placeholder="搜索地名/兴趣点（如 霜谷、点位）"
        />
        <button type="button" className={BUTTON} onClick={() => void runSearch()}>
          搜索
        </button>
        <span className="mx-1 h-5 w-px bg-slate-300" />
        <span className="text-sub">起点</span>
        <input
          type="number"
          className="w-20 rounded border border-line bg-surface px-2 py-1"
          value={start.x}
          onChange={(event) => setStart((current) => ({ ...current, x: Number(event.target.value) || 0 }))}
        />
        <input
          type="number"
          className="w-20 rounded border border-line bg-surface px-2 py-1"
          value={start.y}
          onChange={(event) => setStart((current) => ({ ...current, y: Number(event.target.value) || 0 }))}
        />
        <button
          type="button"
          className={BUTTON}
          onClick={() => setStart({ x: Math.round(bounds.width / 2), y: Math.round(bounds.height / 2) })}
        >
          起点用中心
        </button>
        <button type="button" className={BUTTON} onClick={() => void findPath()}>
          寻路
        </button>
        <span className="text-sub">{pathInfo || '—'}</span>
      </div>

      <div className="grid gap-4 lg:grid-cols-[1fr_280px]">
        <div className="rounded-xl border border-line bg-surface p-3">
          <svg
            className="w-full rounded-lg border border-line bg-[#f7f8fa]"
            viewBox={`0 0 ${VIEWPORT.width} ${VIEWPORT.height}`}
            role="img"
            aria-label="离线地图"
          >
            <defs>
              <pattern id="map-grid" width="40" height="40" patternUnits="userSpaceOnUse">
                <path d="M 40 0 L 0 0 0 40" fill="none" stroke="#e6e8eb" strokeWidth="1" />
              </pattern>
            </defs>
            <rect width={VIEWPORT.width} height={VIEWPORT.height} fill="url(#map-grid)" />
            {(data?.routes ?? []).map((route) => (
              <polyline
                key={route.id}
                points={route.points
                  .map((point) => scalePoint(point, bounds, VIEWPORT))
                  .map((point) => `${point.x},${point.y}`)
                  .join(' ')}
                fill="none"
                stroke="#c9d2e3"
                strokeWidth="2"
                strokeDasharray="6 4"
              />
            ))}
            {visiblePois.map((poi) => {
              const point = scalePoint(poi, bounds, VIEWPORT);
              return (
                <circle
                  key={poi.id}
                  cx={point.x}
                  cy={point.y}
                  r={4}
                  fill={poiColor(poi.kind)}
                  opacity={0.85}
                >
                  <title>{`${poi.name}（${KIND_LABELS[poi.kind] ?? poi.kind}）`}</title>
                </circle>
              );
            })}
            {path.length >= 2 ? (
              <polyline
                points={path
                  .map((point) => scalePoint(point, bounds, VIEWPORT))
                  .map((point) => `${point.x},${point.y}`)
                  .join(' ')}
                fill="none"
                stroke="#5E6AD2"
                strokeWidth="2.5"
              />
            ) : null}
            {target ? (
              <circle
                cx={scalePoint(target, bounds, VIEWPORT).x}
                cy={scalePoint(target, bounds, VIEWPORT).y}
                r={7}
                fill="none"
                stroke="#c23b3b"
                strokeWidth="2"
              />
            ) : null}
            <circle
              cx={scalePoint(start, bounds, VIEWPORT).x}
              cy={scalePoint(start, bounds, VIEWPORT).y}
              r={5}
              fill="#1f8a57"
            />
          </svg>
          <p className="mt-2 text-[11.5px] text-sub">
            绿点=起点（模拟人物位置）· 红圈=目标 · 蓝线=规划路径 · 虚线=离线巡游路线
          </p>
        </div>

        <aside className="space-y-3">
          <section className="rounded-xl border border-line bg-surface p-3">
            <h2 className="text-[13px] font-semibold text-ink">图层</h2>
            <div className="mt-2 flex flex-wrap gap-1.5">
              {(data?.kinds ?? []).map((kind) => (
                <button
                  key={kind}
                  type="button"
                  onClick={() => toggleKind(kind)}
                  className={`rounded border px-2 py-0.5 text-[11.5px] ${
                    visibleKinds.includes(kind)
                      ? 'border-accent text-accent'
                      : 'border-line text-sub'
                  }`}
                >
                  {KIND_LABELS[kind] ?? kind}
                </button>
              ))}
            </div>
          </section>

          <section className="rounded-xl border border-line bg-surface p-3">
            <h2 className="text-[13px] font-semibold text-ink">搜索结果</h2>
            <div className="mt-2 max-h-64 space-y-1 overflow-auto">
              {results.length === 0 ? <p className="text-[12px] text-sub">输入关键字后点搜索。</p> : null}
              {results.map((result) => (
                <button
                  key={`${result.type}-${result.id}`}
                  type="button"
                  className="flex w-full items-center gap-2 rounded border border-line px-2 py-1 text-left text-[12px] hover:border-accent"
                  onClick={() => pick(result)}
                >
                  <span className="text-sub">{result.type}</span>
                  <span className="text-ink">{result.name}</span>
                  {result.region ? <span className="ml-auto text-[11px] text-sub">{result.region}</span> : null}
                </button>
              ))}
            </div>
            <p className="mt-2 text-[11.5px] text-sub">
              目标：{targetName || '—'}
              {target ? `（${Math.round(target.x)}, ${Math.round(target.y)}）` : ''}
            </p>
          </section>

          <section className="rounded-xl border border-line bg-surface p-3 text-[11.5px] text-sub">
            <p>· 大地图缩放/平移、人物实时定位、点击行走与到站停止将在后续接入。</p>
            <p className="mt-1">· 自动罗盘（箭头跟随/地狱狂潮托管）复用本页的寻路与图层设置。</p>
          </section>
        </aside>
      </div>

      {error ? (
        <p className="rounded-lg border border-[#f3c9c9] bg-[#fdf1f1] p-2 text-[12px] text-[#c23b3b]">{error}</p>
      ) : null}
    </section>
  );
}
