import { useCallback, useEffect, useMemo, useState } from 'react';

import {
  compassStart,
  compassStatus,
  compassStop,
  helltideStart,
  helltideStatus,
  helltideStop,
  mapData,
  mapLocalize,
  mapNavWalk,
  mapNavWalkStatus,
  mapNavWalkStop,
  mapPath,
  mapSearch,
  mapWalk,
  mapWalkStatus,
  mapWalkStop,
  overlayBeacon,
  overlayBeaconHide,
  type CompassStatus,
  type HelltideStatus,
  type MapData,
  type MapLocalizeResult,
  type MapNavStatus,
  type BeaconStatus,
  type MapPoint,
  type MapSearchResult,
  type MapWalkStatus,
} from '../api/bridge';
import { compassActionLabel, formatCompassStatus } from './compassModel';
import { formatHelltideProgress, helltidePercent } from './helltideModel';
import { beaconSummary, formatLocalize, formatNavStatus, hexToRgba, pathSummary, poiColor, scalePoint } from './mapModel';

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
  const [compassColor, setCompassColor] = useState('#FF3B30');
  const [compassTolerance, setCompassTolerance] = useState(40);
  const [compassStep, setCompassStep] = useState(80);
  const [compassDryRun, setCompassDryRun] = useState(true);
  const [compassFocus, setCompassFocus] = useState('');
  const [compassHud, setCompassHud] = useState(true);
  const [compass, setCompass] = useState<CompassStatus | null>(null);
  const [compassNotice, setCompassNotice] = useState('');
  const [walkScreen, setWalkScreen] = useState({ x: 300, y: 150, scale: 1 });
  const [walkDryRun, setWalkDryRun] = useState(true);
  const [walk, setWalk] = useState<MapWalkStatus | null>(null);
  const [walkNotice, setWalkNotice] = useState('');
  const [hellTowers, setHellTowers] = useState(2);
  const [hellAether, setHellAether] = useState(1);
  const [hellOfferings, setHellOfferings] = useState(1);
  const [helltide, setHelltide] = useState<HelltideStatus | null>(null);
  const [hellNotice, setHellNotice] = useState('');
  const [locColor, setLocColor] = useState('#FFD700');
  const [locResult, setLocResult] = useState<MapLocalizeResult | null>(null);
  const [navUseVision, setNavUseVision] = useState(true);
  const [arrivalRadius, setArrivalRadius] = useState(40);
  const [nav, setNav] = useState<MapNavStatus | null>(null);
  const [navNotice, setNavNotice] = useState('');
  const [guideTab, setGuideTab] = useState<'map' | 'arrow'>('map');
  const [walkMode, setWalkMode] = useState<'click' | 'hold'>('click');
  const [beaconColorWorm, setBeaconColorWorm] = useState('#FFD700');
  const [beaconColorHell, setBeaconColorHell] = useState('#FF3B30');
  const [beaconAngleWorm, setBeaconAngleWorm] = useState(45);
  const [beaconAngleHell, setBeaconAngleHell] = useState(135);
  const [beaconDistanceWorm, setBeaconDistanceWorm] = useState(60);
  const [beaconDistanceHell, setBeaconDistanceHell] = useState(80);
  const [beaconStatus, setBeaconStatus] = useState<BeaconStatus[]>([]);
  const [beaconNotice, setBeaconNotice] = useState('');

  useEffect(() => {
    void mapData()
      .then((value) => {
        setData(value);
        setVisibleKinds(value.kinds ?? []);
      })
      .catch((caught) => setError(caught instanceof Error ? caught.message : String(caught)));
  }, []);

  useEffect(() => {
    const timer = window.setInterval(() => {
      void compassStatus()
        .then((value) => setCompass(value))
        .catch(() => undefined);
    }, 900);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    const timer = window.setInterval(() => {
      void mapWalkStatus()
        .then((value) => setWalk(value))
        .catch(() => undefined);
    }, 900);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    const timer = window.setInterval(() => {
      void helltideStatus()
        .then((value) => setHelltide(value))
        .catch(() => undefined);
    }, 900);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    const timer = window.setInterval(() => {
      void mapNavWalkStatus()
        .then((value) => setNav(value))
        .catch(() => undefined);
    }, 900);
    return () => window.clearInterval(timer);
  }, []);

  const locatePlayer = useCallback(async () => {
    try {
      const value = await mapLocalize({
        markerColor: locColor,
        tolerance: 40,
        screen: walkScreen,
      });
      if (!value.ok) {
        setError(value.error ?? '定位失败');
        return;
      }
      setError('');
      setLocResult(value);
      setNavNotice(formatLocalize(value));
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [locColor, walkScreen]);

  const startNav = useCallback(async () => {
    if (!target) {
      setError('先搜索并选择一个带坐标的目标（POI）');
      return;
    }
    try {
      const value = await mapNavWalk({
        from: start,
        to: target,
        screen: walkScreen,
        arrivalRadius,
        useVision: navUseVision,
        markerColor: locColor,
        dryRun: true,
        intervalMs: 120,
      });
      if (!value.ok) {
        setError(value.error ?? '启动导航失败');
        return;
      }
      setError('');
      setNavNotice(`导航演练已启动：${value.total ?? 0} 个路点${navUseVision ? '（视觉定位）' : ''}`);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [arrivalRadius, locColor, navUseVision, start, target, walkScreen]);

  const stopNav = useCallback(async () => {
    try {
      await mapNavWalkStop();
      setNavNotice('已请求停止导航');
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, []);

  const showBeacons = useCallback(async () => {
    try {
      const worm = await overlayBeacon({
        slot: 'worm',
        angleDeg: beaconAngleWorm,
        distance: beaconDistanceWorm,
        color: hexToRgba(beaconColorWorm),
        hideWithin: 5,
      });
      if (!worm.ok) {
        setError(worm.error ?? '蠕虫信标显示失败');
        return;
      }
      const hell = await overlayBeacon({
        slot: 'helltide',
        angleDeg: beaconAngleHell,
        distance: beaconDistanceHell,
        color: hexToRgba(beaconColorHell),
        hideWithin: 5,
      });
      if (!hell.ok) {
        setError(hell.error ?? '狂潮宝箱信标显示失败');
        return;
      }
      setError('');
      setBeaconStatus(hell.beacons ?? []);
      setBeaconNotice(`信标已更新：${beaconSummary(hell.beacons ?? [])}`);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [beaconAngleHell, beaconAngleWorm, beaconColorHell, beaconColorWorm, beaconDistanceHell, beaconDistanceWorm]);

  const hideBeacons = useCallback(async () => {
    try {
      const value = await overlayBeaconHide();
      if (!value.ok) {
        setError(value.error ?? '隐藏信标失败');
        return;
      }
      setError('');
      setBeaconStatus(value.beacons ?? []);
      setBeaconNotice('信标已隐藏');
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, []);

  const startHelltide = useCallback(async () => {
    try {
      const value = await helltideStart({
        towers: hellTowers,
        aether: hellAether,
        offerings: hellOfferings,
        dryRun: true,
      });
      if (!value.ok) {
        setError(value.error ?? '启动地狱狂潮托管失败');
        return;
      }
      setError('');
      setHellNotice(`地狱狂潮演练开始：${value.total ?? 0} 个步骤`);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [hellAether, hellOfferings, hellTowers]);

  const stopHelltide = useCallback(async () => {
    try {
      await helltideStop();
      setHellNotice('已请求停止地狱狂潮托管');
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, []);

  const startWalk = useCallback(async () => {
    if (!target) {
      setError('先搜索并选择一个带坐标的目标（POI）');
      return;
    }
    if (!walkDryRun && !window.confirm('确认真实点击行走？会在屏幕上按路径点击移动。')) return;
    try {
      const value = await mapWalk({
        from: start,
        to: target,
        screen: walkScreen,
        dryRun: walkDryRun,
        confirm: walkDryRun ? undefined : true,
        intervalMs: walkDryRun ? 120 : 350,
      });
      if (!value.ok) {
        setError(value.error ?? '启动点击行走失败');
        return;
      }
      setError('');
      setWalkNotice(`点击行走已启动：${value.total ?? 0} 个路点（${walkDryRun ? '演练' : '真实点击'}）`);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [start, target, walkDryRun, walkScreen]);

  const stopWalk = useCallback(async () => {
    try {
      await mapWalkStop();
      setWalkNotice('已请求停止点击行走');
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, []);

  const startCompass = useCallback(async () => {
    try {
      const result = await compassStart({
        color: compassColor,
        tolerance: compassTolerance,
        stepPx: compassStep,
        dryRun: compassDryRun,
        focusTitleContains: compassFocus.trim() || undefined,
        hud: compassHud,
      });
      if (!result.ok) {
        setError(result.error ?? '启动自动罗盘失败');
        return;
      }
      setError('');
      setCompassNotice(result.dryRun ? '自动罗盘已启动（演练，不注入真实移动）' : '自动罗盘已启动（真实移动）');
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [compassColor, compassDryRun, compassFocus, compassHud, compassStep, compassTolerance]);

  const stopCompass = useCallback(async () => {
    try {
      await compassStop();
      setCompassNotice('已请求停止自动罗盘');
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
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

      <div className="flex flex-wrap items-center gap-2 rounded-xl border border-line bg-surface p-1 text-[12.5px]">
        <button
          type="button"
          className={`rounded px-3 py-1 ${guideTab === 'map' ? 'bg-accent text-white' : 'text-sub'}`}
          onClick={() => setGuideTab('map')}
        >
          地图指引
        </button>
        <button
          type="button"
          className={`rounded px-3 py-1 ${guideTab === 'arrow' ? 'bg-accent text-white' : 'text-sub'}`}
          onClick={() => setGuideTab('arrow')}
        >
          箭头指引
        </button>
        <span className="text-[11.5px] text-sub">两者可独立运行/同时开启；这里只切换视图。</span>
      </div>

      <div className={`flex flex-wrap items-center gap-2 rounded-xl border border-line bg-surface px-3 py-2 text-[12px] ${guideTab === 'map' ? '' : 'hidden'}`}>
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

      <div className={`grid gap-4 lg:grid-cols-[1fr_280px] ${guideTab === 'map' ? '' : 'hidden'}`}>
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

      <section className={`rounded-xl border border-line bg-surface p-3 shadow-card ${guideTab === 'arrow' ? '' : 'hidden'}`}>
        <header className="flex flex-wrap items-center gap-2">
          <h2 className="text-[13px] font-semibold text-ink">地狱狂潮托管（演练）</h2>
          <span
            className={`rounded px-2 py-0.5 text-[11px] ${
              helltide?.running ? 'bg-[#e8f7ef] text-[#1f8a57]' : 'bg-[#eef1f6] text-sub'
            }`}
          >
            {helltide?.running ? '托管中' : helltide?.done ? '已完成' : '待运行'}
          </span>
          <span className="text-[11.5px] text-sub">
            回活动中心 → 清魂塔 → 采集以太 → 选择供奉；真实托管需活动识别/宏方案绑定，暂只演练。
          </span>
        </header>
        <div className="mt-2 flex flex-wrap items-center gap-2 text-[12px]">
          <label className="flex items-center gap-1 text-sub">
            魂塔
            <input
              type="number"
              min={1}
              max={8}
              className="w-16 rounded border border-line bg-surface px-1.5 py-0.5"
              value={hellTowers}
              onChange={(event) => setHellTowers(Number(event.target.value) || 1)}
              disabled={helltide?.running ?? false}
            />
          </label>
          <label className="flex items-center gap-1 text-sub">
            以太
            <input
              type="number"
              min={0}
              max={8}
              className="w-16 rounded border border-line bg-surface px-1.5 py-0.5"
              value={hellAether}
              onChange={(event) => setHellAether(Number(event.target.value) || 0)}
              disabled={helltide?.running ?? false}
            />
          </label>
          <label className="flex items-center gap-1 text-sub">
            供奉
            <input
              type="number"
              min={0}
              max={4}
              className="w-16 rounded border border-line bg-surface px-1.5 py-0.5"
              value={hellOfferings}
              onChange={(event) => setHellOfferings(Number(event.target.value) || 0)}
              disabled={helltide?.running ?? false}
            />
          </label>
          <button type="button" className={BUTTON} onClick={() => void startHelltide()} disabled={helltide?.running ?? false}>
            开始演练
          </button>
          <button type="button" className={BUTTON} onClick={() => void stopHelltide()} disabled={!(helltide?.running ?? false)}>
            停止
          </button>
        </div>
        <div className="mt-2">
          <div className="flex items-center justify-between text-[12px] text-sub">
            <span>
              {helltide
                ? formatHelltideProgress({
                    cursor: helltide.cursor,
                    total: helltide.total,
                    wave: helltide.wave,
                    towers: helltide.towers,
                    aether: helltide.aether,
                    offerings: helltide.offerings,
                    lastAction: helltide.lastAction,
                  })
                : '—'}
            </span>
            <span>{helltide ? helltidePercent(helltide) : 0}%</span>
          </div>
          <div className="mt-1 h-2 overflow-hidden rounded-full bg-[#eef1f6]">
            <div
              className="h-full rounded-full bg-accent transition-all"
              style={{ width: `${helltide ? helltidePercent(helltide) : 0}%` }}
            />
          </div>
          <p className="mt-1 text-[11.5px] text-sub">
            {hellNotice || '波次/步骤胶囊与热键启停复用罗盘与热键设置。'}
          </p>
        </div>
      </section>

      <section className={`rounded-xl border border-line bg-surface p-3 shadow-card ${guideTab === 'map' ? '' : 'hidden'}`}>
        <header className="flex flex-wrap items-center gap-2">
          <h2 className="text-[13px] font-semibold text-ink">信标</h2>
          <span className="text-[11.5px] text-sub">
            蠕虫 / 地狱狂潮宝箱方向箭头（叠加层显示，需覆盖层可用）；距离≤5 码自动收起。
          </span>
        </header>
        <div className="mt-2 grid gap-2 text-[12px] sm:grid-cols-2">
          <div className="rounded-lg border border-line px-2 py-1.5">
            <div className="flex items-center gap-2">
              <input
                type="checkbox"
                checked
                readOnly
                aria-label="蠕虫信标"
              />
              <span className="text-ink">蠕虫</span>
            </div>
            <div className="mt-1 flex flex-wrap items-center gap-1.5 text-sub">
              <span>颜色</span>
              <input className="w-20 rounded border border-line bg-surface px-1 py-0.5 font-mono" value={beaconColorWorm} onChange={(event) => setBeaconColorWorm(event.target.value)} />
              <span>角度</span>
              <input type="number" className="w-16 rounded border border-line bg-surface px-1 py-0.5" value={beaconAngleWorm} onChange={(event) => setBeaconAngleWorm(Number(event.target.value) || 0)} />
              <span>距离</span>
              <input type="number" className="w-16 rounded border border-line bg-surface px-1 py-0.5" value={beaconDistanceWorm} onChange={(event) => setBeaconDistanceWorm(Number(event.target.value) || 0)} />
            </div>
          </div>
          <div className="rounded-lg border border-line px-2 py-1.5">
            <div className="flex items-center gap-2">
              <input type="checkbox" checked readOnly aria-label="地狱狂潮宝箱信标" />
              <span className="text-ink">地狱狂潮宝箱</span>
            </div>
            <div className="mt-1 flex flex-wrap items-center gap-1.5 text-sub">
              <span>颜色</span>
              <input className="w-20 rounded border border-line bg-surface px-1 py-0.5 font-mono" value={beaconColorHell} onChange={(event) => setBeaconColorHell(event.target.value)} />
              <span>角度</span>
              <input type="number" className="w-16 rounded border border-line bg-surface px-1 py-0.5" value={beaconAngleHell} onChange={(event) => setBeaconAngleHell(Number(event.target.value) || 0)} />
              <span>距离</span>
              <input type="number" className="w-16 rounded border border-line bg-surface px-1 py-0.5" value={beaconDistanceHell} onChange={(event) => setBeaconDistanceHell(Number(event.target.value) || 0)} />
            </div>
          </div>
        </div>
        <div className="mt-2 flex flex-wrap items-center gap-2">
          <button type="button" className={BUTTON} onClick={() => void showBeacons()}>
            显示/更新信标
          </button>
          <button type="button" className={BUTTON} onClick={() => void hideBeacons()}>
            隐藏信标
          </button>
          <span className="text-[11.5px] text-sub">
            当前：{beaconSummary(beaconStatus)}
            {beaconNotice ? ` · ${beaconNotice}` : ''}
          </span>
        </div>
      </section>

      <section className={`rounded-xl border border-line bg-surface p-3 shadow-card ${guideTab === 'map' ? '' : 'hidden'}`}>
        <header className="flex flex-wrap items-center gap-2">
          <h2 className="text-[13px] font-semibold text-ink">人物定位与导航（到站/重规划）</h2>
          <span
            className={`rounded px-2 py-0.5 text-[11px] ${
              nav?.running ? 'bg-[#e8f7ef] text-[#1f8a57]' : 'bg-[#eef1f6] text-sub'
            }`}
          >
            {nav?.running ? '导航中' : nav?.arrived ? '已到达' : nav?.done ? '已结束' : '待运行'}
          </span>
          <span className="text-[11.5px] text-sub">
            颜色标记定位（需地图校准）+ 到站半径停止 + 卡住重规划；默认演练。
          </span>
        </header>
        <div className="mt-2 flex flex-wrap items-center gap-2 text-[12px]">
          <label className="flex items-center gap-1 text-sub">
            人物标记色
            <input
              className="w-24 rounded border border-line bg-surface px-1.5 py-0.5 font-mono"
              value={locColor}
              onChange={(event) => setLocColor(event.target.value)}
            />
          </label>
          <button type="button" className={BUTTON} onClick={() => void locatePlayer()}>
            定位人物
          </button>
          <label className="flex items-center gap-1 text-sub">
            <input
              type="checkbox"
              checked={navUseVision}
              onChange={(event) => setNavUseVision(event.target.checked)}
            />
            视觉定位
          </label>
          <label className="flex items-center gap-1 text-sub">
            到站半径
            <input
              type="number"
              min={4}
              max={300}
              className="w-16 rounded border border-line bg-surface px-1.5 py-0.5"
              value={arrivalRadius}
              onChange={(event) => setArrivalRadius(Number(event.target.value) || 40)}
            />
          </label>
          <button type="button" className={BUTTON} onClick={() => void startNav()} disabled={nav?.running ?? false}>
            开始导航（演练）
          </button>
          <button type="button" className={BUTTON} onClick={() => void stopNav()} disabled={!(nav?.running ?? false)}>
            停止
          </button>
        </div>
        <p className="mt-2 text-[11.5px] text-sub">
          定位结果：{locResult ? formatLocalize(locResult) : '—'}
        </p>
        <p className="mt-1 text-[11.5px] text-sub">
          状态：
          {nav
            ? formatNavStatus({
                distance: nav.distance,
                replans: nav.replans,
                markerFound: nav.markerFound,
                lastAction: nav.lastAction,
              })
            : '—'}
          {nav?.error ? ` · 错误：${nav.error}` : ''}
          {navNotice ? ` · ${navNotice}` : ''}
        </p>
        <p className="mt-1 text-[11.5px] text-sub">
          校准入参使用「点击行走」的屏幕映射；定位失败时请调整标记颜色/区域/映射。
        </p>
      </section>

      <section className={`rounded-xl border border-line bg-surface p-3 shadow-card ${guideTab === 'map' ? '' : 'hidden'}`}>
        <header className="flex flex-wrap items-center gap-2">
          <h2 className="text-[13px] font-semibold text-ink">点击行走</h2>
          <span
            className={`rounded px-2 py-0.5 text-[11px] ${
              walk?.running ? 'bg-[#e8f7ef] text-[#1f8a57]' : 'bg-[#eef1f6] text-sub'
            }`}
          >
            {walk?.running ? '行走中' : walk?.done ? '已完成' : '待运行'}
          </span>
          <span className="text-[11.5px] text-sub">
            按 A* 路径把世界坐标映射为屏幕点逐步点击；人物定位/卡住重规划待接入，默认演练。
          </span>
        </header>
        <div className="mt-2 flex flex-wrap items-center gap-2 text-[12px]">
          <span className="text-sub">屏幕映射 x/y/缩放</span>
          <input
            type="number"
            className="w-16 rounded border border-line bg-surface px-1.5 py-0.5"
            value={walkScreen.x}
            onChange={(event) => setWalkScreen((current) => ({ ...current, x: Number(event.target.value) || 0 }))}
            disabled={walk?.running ?? false}
          />
          <input
            type="number"
            className="w-16 rounded border border-line bg-surface px-1.5 py-0.5"
            value={walkScreen.y}
            onChange={(event) => setWalkScreen((current) => ({ ...current, y: Number(event.target.value) || 0 }))}
            disabled={walk?.running ?? false}
          />
          <input
            type="number"
            step="0.1"
            className="w-16 rounded border border-line bg-surface px-1.5 py-0.5"
            value={walkScreen.scale}
            onChange={(event) => setWalkScreen((current) => ({ ...current, scale: Number(event.target.value) || 1 }))}
            disabled={walk?.running ?? false}
          />
          <label className="flex items-center gap-1 text-sub">
            <input
              type="checkbox"
              checked={walkDryRun}
              onChange={(event) => setWalkDryRun(event.target.checked)}
              disabled={walk?.running ?? false}
            />
            演练
          </label>
          <label className="flex items-center gap-1 text-sub">
            行走方式
            <select
              className="rounded border border-line bg-surface px-1.5 py-0.5"
              value={walkMode}
              onChange={(event) => setWalkMode(event.target.value as 'click' | 'hold')}
              disabled={walk?.running ?? false}
            >
              <option value="click">连点</option>
              <option value="hold">按住（待接入）</option>
            </select>
          </label>
          <button type="button" className={BUTTON} onClick={() => void startWalk()} disabled={walk?.running ?? false}>
            开始点击行走
          </button>
          <button type="button" className={BUTTON} onClick={() => void stopWalk()} disabled={!(walk?.running ?? false)}>
            停止
          </button>
        </div>
        <p className="mt-2 text-[11.5px] text-sub">
          状态：{walk ? `${walk.cursor}/${walk.total} · ${walk.lastAction || '—'}` : '—'}
          {walk?.error ? ` · 错误：${walk.error}` : ''}
          {walkNotice ? ` · ${walkNotice}` : ''}
        </p>
      </section>

      <section className={`rounded-xl border border-line bg-surface p-3 shadow-card ${guideTab === 'arrow' ? '' : 'hidden'}`}>
        <header className="flex flex-wrap items-center gap-2">
          <h2 className="text-[13px] font-semibold text-ink">自动罗盘（箭头跟随）</h2>
          <span
            className={`rounded px-2 py-0.5 text-[11px] ${
              compass?.running ? 'bg-[#e8f7ef] text-[#1f8a57]' : 'bg-[#eef1f6] text-sub'
            }`}
          >
            {compass?.running ? '运行中' : compass?.arrived ? '已到达' : '待运行'}
          </span>
          <span className="text-[11.5px] text-sub">
            箭头颜色需与游戏内罗盘指引一致；真实移动执行方式待实机确认，默认演练。
          </span>
        </header>
        <div className="mt-2 flex flex-wrap items-center gap-2 text-[12px]">
          <label className="flex items-center gap-1 text-sub">
            箭头颜色
            <input
              className="w-24 rounded border border-line bg-surface px-1.5 py-0.5 font-mono"
              value={compassColor}
              onChange={(event) => setCompassColor(event.target.value)}
              disabled={compass?.running ?? false}
            />
          </label>
          <label className="flex items-center gap-1 text-sub">
            容差
            <input
              type="number"
              min={0}
              max={255}
              className="w-16 rounded border border-line bg-surface px-1.5 py-0.5"
              value={compassTolerance}
              onChange={(event) => setCompassTolerance(Number(event.target.value))}
              disabled={compass?.running ?? false}
            />
          </label>
          <label className="flex items-center gap-1 text-sub">
            步长
            <input
              type="number"
              min={4}
              max={800}
              className="w-20 rounded border border-line bg-surface px-1.5 py-0.5"
              value={compassStep}
              onChange={(event) => setCompassStep(Number(event.target.value))}
              disabled={compass?.running ?? false}
            />
          </label>
          <label className="flex items-center gap-1 text-sub">
            <input
              type="checkbox"
              checked={compassDryRun}
              onChange={(event) => setCompassDryRun(event.target.checked)}
              disabled={compass?.running ?? false}
            />
            演练
          </label>
          <label className="flex items-center gap-1 text-sub">
            切出暂停标题
            <input
              className="w-32 rounded border border-line bg-surface px-1.5 py-0.5"
              value={compassFocus}
              onChange={(event) => setCompassFocus(event.target.value)}
              placeholder="如 Diablo IV（留空不暂停）"
              disabled={compass?.running ?? false}
            />
          </label>
          <label className="flex items-center gap-1 text-sub">
            <input
              type="checkbox"
              checked={compassHud}
              onChange={(event) => setCompassHud(event.target.checked)}
              disabled={compass?.running ?? false}
            />
            HUD 状态卡
          </label>
          <button type="button" className={BUTTON} onClick={() => void startCompass()} disabled={compass?.running ?? false}>
            启动罗盘
          </button>
          <button type="button" className={BUTTON} onClick={() => void stopCompass()} disabled={!(compass?.running ?? false)}>
            停止
          </button>
        </div>
        <p className="mt-2 text-[11.5px] text-sub">
          状态：
          {compass
            ? formatCompassStatus({
                found: compass.found,
                action: compass.action,
                angle: compass.angle,
                distance: compass.distance,
                frames: compass.frames,
              })
            : '—'}
          {compass?.error ? ` · 错误：${compass.error}` : ''}
          {compass?.action ? ` · 动作：${compassActionLabel(compass.action)}` : ''}
          {compass?.paused ? ' · 已暂停（前台窗口不匹配）' : ''}
        </p>
        <p className="mt-1 text-[11.5px] text-sub">
          热键启停：在设置页把动作「自动罗盘启停」绑定按键（需先在本次会话启动过一次以保存颜色配置）。
          地狱狂潮步骤托管（回中心/清塔/采集/供奉）与波次胶囊待后续接入。
        </p>
        {compassNotice ? <p className="mt-1 text-[11.5px] text-[#1f8a57]">{compassNotice}</p> : null}
      </section>

      {error ? (
        <p className="rounded-lg border border-[#f3c9c9] bg-[#fdf1f1] p-2 text-[12px] text-[#c23b3b]">{error}</p>
      ) : null}
    </section>
  );
}
