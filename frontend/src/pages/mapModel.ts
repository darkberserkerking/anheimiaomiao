/** 地图页的纯展示逻辑（Node 内建 test 可测）。 */

export interface MapPointLike {
  x: number;
  y: number;
}

/** 兴趣点颜色（原创配色，不复制原版视觉）。 */
export function poiColor(kind: string): string {
  switch (kind) {
    case 'altar':
      return '#5E6AD2';
    case 'chest':
      return '#C58A2B';
    case 'event':
      return '#1F8A57';
    case 'vendor':
      return '#8B5CF6';
    default:
      return '#6F7478';
  }
}

/** 世界坐标 → SVG 视口坐标。 */
export function scalePoint(
  point: MapPointLike,
  bounds: { width: number; height: number },
  viewport: { width: number; height: number },
): { x: number; y: number } {
  const width = Math.max(1, bounds.width);
  const height = Math.max(1, bounds.height);
  return {
    x: (point.x / width) * viewport.width,
    y: (point.y / height) * viewport.height,
  };
}

/** 寻路结果摘要。 */
export function pathSummary(result: {
  ok: boolean;
  points?: number;
  length?: number;
  error?: string;
}): string {
  if (!result.ok) return `寻路失败：${result.error ?? '未知原因'}`;
  const points = result.points ?? 0;
  const length = Math.round((result.length ?? 0) * 10) / 10;
  return `${points} 个路点 · 约 ${length} 像素`;
}

/** 人物定位结果摘要。 */
export function formatLocalize(result: {
  found: boolean;
  screen?: { x: number; y: number };
  world?: { x: number; y: number };
  pixels?: number;
  reason?: string;
}): string {
  if (!result.found) return `未找到人物标记${result.reason ? `：${result.reason}` : ''}`;
  const screen = result.screen ? `${Math.round(result.screen.x)},${Math.round(result.screen.y)}` : '—';
  const world = result.world
    ? `${Math.round(result.world.x)},${Math.round(result.world.y)}`
    : '—';
  return `屏幕(${screen}) → 世界(${world}) · ${result.pixels ?? 0} 像素`;
}

/** 导航状态摘要。 */
export function formatNavStatus(status: {
  distance: number;
  replans: number;
  markerFound: boolean;
  lastAction: string;
}): string {
  const marker = status.markerFound ? '标记已识别' : '等待标记';
  return `${marker} · 距离 ${Math.round(status.distance)}px · 重规划 ${status.replans} · ${status.lastAction || '—'}`;
}

/** #RRGGBB → RGBA 数组（信标颜色）。非法输入回退金色。 */
export function hexToRgba(hex: string): [number, number, number, number] {
  const text = hex.trim().replace(/^#/, '');
  if (!/^[0-9a-fA-F]{6}$/.test(text)) return [1, 0.84, 0, 1];
  return [
    parseInt(text.slice(0, 2), 16) / 255,
    parseInt(text.slice(2, 4), 16) / 255,
    parseInt(text.slice(4, 6), 16) / 255,
    1,
  ];
}

/** 信标状态摘要。 */
export function beaconSummary(beacons: Array<{ slot: string; distance?: number | null }>): string {
  if (beacons.length === 0) return '无信标';
  return beacons
    .map((beacon) =>
      beacon.distance === null || beacon.distance === undefined
        ? beacon.slot
        : `${beacon.slot} ${Math.round(beacon.distance)}码`,
    )
    .join(' · ');
}
