import { useState } from 'react';

import StatusHud from '../components/StatusHud';
import WindowControls from '../components/WindowControls';

interface MapRegion {
  id: string;
  name: string;
  x: number;
  y: number;
}

const REGIONS: MapRegion[] = [
  { id: 'r1', name: '原创区域·北境', x: 120, y: 90 },
  { id: 'r2', name: '原创区域·荒原', x: 260, y: 160 },
  { id: 'r3', name: '原创区域·港湾', x: 180, y: 240 },
];

/** 世界地图：常驻开放，无任何权限判断分支；不发请求。 */
export default function WorldMap() {
  const [mapVisible, setMapVisible] = useState(true);
  const [wheelVisible, setWheelVisible] = useState(false);
  const [featureVisible, setFeatureVisible] = useState(true);
  const gameRunning = false;

  return (
    <main className="min-h-screen bg-slate-950 p-6 text-slate-100">
      <header className="mb-4 flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold">暗黑喵喵 · 世界地图</h1>
          <p className="mt-1 text-sm text-slate-400">本地离线地图，面板常驻开放。</p>
        </div>
        <WindowControls
          wheelVisible={wheelVisible}
          featureVisible={featureVisible}
          mapVisible={mapVisible}
          onToggleWheel={() => setWheelVisible((value) => !value)}
          onToggleFeatureBar={() => setFeatureVisible((value) => !value)}
          onToggleMap={() => setMapVisible((value) => !value)}
        />
      </header>
      <div className="grid gap-4 lg:grid-cols-[1fr_240px]">
        <section className="relative min-h-[360px] rounded-lg border border-slate-700 bg-slate-900">
          {mapVisible ? (
            <>
              <svg className="h-full w-full" viewBox="0 0 400 320" aria-label="世界地图">
                <rect width="400" height="320" fill="#12141a" />
                <path d="M40 220 Q120 120 220 180 T360 100" stroke="#334155" fill="none" strokeWidth="2" />
                {REGIONS.map((region) => (
                  <g key={region.id}>
                    <circle cx={region.x} cy={region.y} r="6" fill="#ffb347" />
                    <text x={region.x + 10} y={region.y + 4} fill="#e2e8f0" fontSize="11">
                      {region.name}
                    </text>
                  </g>
                ))}
              </svg>
              <p className="absolute bottom-3 left-3 text-xs text-slate-500">
                地图面板无权限门槛，始终可开。
              </p>
            </>
          ) : (
            <p className="p-6 text-sm text-slate-400">地图已收起，点击“地图 打开”即可恢复。</p>
          )}
        </section>
        <StatusHud
          gameRunning={gameRunning}
          overlayState="standby"
          wheelVisible={wheelVisible}
          mapVisible={mapVisible}
        />
      </div>
    </main>
  );
}
