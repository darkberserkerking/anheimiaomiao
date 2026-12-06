/** 自动罗盘页的纯展示逻辑（Node 内建 test 可测）。 */

/** 动作 → 中文标签。 */
export function compassActionLabel(action: string): string {
  switch (action) {
    case 'search':
      return '搜索箭头';
    case 'advance':
      return '前进';
    case 'turn-left':
      return '左转';
    case 'turn-right':
      return '右转';
    case 'escape':
      return '卡住脱困';
    case 'arrived':
      return '已到达';
    case 'wait':
      return '等待';
    default:
      return action || '—';
  }
}

/** 状态摘要。 */
export function formatCompassStatus(status: {
  found: boolean;
  action: string;
  angle: number;
  distance: number;
  frames: number;
}): string {
  const found = status.found ? '已识别箭头' : '未识别箭头';
  const angle = Math.round(status.angle);
  const distance = Math.round(status.distance);
  return `${found} · ${compassActionLabel(status.action)} · 角度 ${angle}° · 距离 ${distance}px · ${status.frames} 帧`;
}
