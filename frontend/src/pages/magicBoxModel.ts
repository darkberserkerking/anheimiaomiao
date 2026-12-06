/** 魔盒助手页的纯展示逻辑（Node 内建 test 可测）。 */

/** 处理进度摘要。 */
export function formatMagicProgress(status: {
  processed: number;
  total: number;
  failed: number;
  skipped: number;
}): string {
  return `${status.processed}/${status.total} 已处理 · 失败 ${status.failed} · 跳过 ${status.skipped}`;
}

/** 进度条百分比（0–100）。 */
export function progressPercent(status: { processed: number; total: number }): number {
  if (status.total <= 0) return 0;
  const percent = Math.round((status.processed / status.total) * 100);
  return Math.max(0, Math.min(100, percent));
}

/** 功能卡状态标签与色调。 */
export function featureBadge(status: string): { label: string; className: string } {
  if (status === 'ready') {
    return { label: '可用', className: 'bg-[#e8f7ef] text-[#1f8a57]' };
  }
  return { label: '待接入', className: 'bg-[#eef1f6] text-[#6f7478]' };
}

/** 游戏内常驻菜单开关（本地预置，实际联动待接入）。 */
export const MENU_TOGGLES: Array<{ id: string; label: string }> = [
  { id: 'magic-box', label: '魔盒界面' },
  { id: 'blacksmith', label: '铁匠界面' },
  { id: 'occultist', label: '秘术师界面' },
];

/** 功能库摘要。 */
export function featureSummary(count: number, reserved = 18): string {
  return `已内置 ${count} 项 / 预留位 ${Math.max(0, reserved - count)} 项`;
}
