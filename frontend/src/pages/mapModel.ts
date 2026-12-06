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
