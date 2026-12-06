/** 地狱狂潮托管的纯展示逻辑（Node 内建 test 可测）。 */

/** 进度摘要：步骤/波次/塔/以太/供奉。 */
export function formatHelltideProgress(status: {
  cursor: number;
  total: number;
  wave: number;
  towers: number;
  aether: number;
  offerings: number;
  lastAction: string;
}): string {
  const wave = status.wave > 0 ? ` · 波次 ${status.wave}` : '';
  return `${status.cursor}/${status.total}${wave} · 塔 ${status.towers} · 以太 ${status.aether} · 供奉 ${status.offerings} · ${status.lastAction || '—'}`;
}

/** 进度百分比（0–100）。 */
export function helltidePercent(status: { cursor: number; total: number }): number {
  if (status.total <= 0) return 0;
  return Math.max(0, Math.min(100, Math.round((status.cursor / status.total) * 100)));
}
