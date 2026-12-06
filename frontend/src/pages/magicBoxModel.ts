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

export const WHEEL_SLOTS = 8;
export const WHEEL_PAGES = 3;

export type WheelPages = Array<Array<string | null>>;

/** 默认 3 页 × 8 扇区，全部空。 */
export function defaultWheelPages(): WheelPages {
  return Array.from({ length: WHEEL_PAGES }, () => Array.from({ length: WHEEL_SLOTS }, () => null));
}

/** 从 localStorage 文本恢复轮盘指派；非法数据回退默认。 */
export function loadWheelPages(raw: string | null): WheelPages {
  if (!raw) return defaultWheelPages();
  try {
    const parsed = JSON.parse(raw) as unknown;
    if (!Array.isArray(parsed) || parsed.length !== WHEEL_PAGES) return defaultWheelPages();
    return parsed.map((page) => {
      if (!Array.isArray(page) || page.length !== WHEEL_SLOTS) {
        return Array.from({ length: WHEEL_SLOTS }, () => null);
      }
      return page.map((item) => (typeof item === 'string' && item.length > 0 ? item : null));
    });
  } catch {
    return defaultWheelPages();
  }
}

/** 指派功能到指定页/扇区。 */
export function assignSlot(
  pages: WheelPages,
  page: number,
  slot: number,
  featureId: string,
): WheelPages {
  if (page < 0 || page >= WHEEL_PAGES || slot < 0 || slot >= WHEEL_SLOTS) return pages;
  return pages.map((row, rowIndex) =>
    rowIndex === page ? row.map((item, slotIndex) => (slotIndex === slot ? featureId : item)) : row,
  );
}

/** 清除指定页/扇区。 */
export function clearSlot(pages: WheelPages, page: number, slot: number): WheelPages {
  if (page < 0 || page >= WHEEL_PAGES || slot < 0 || slot >= WHEEL_SLOTS) return pages;
  return pages.map((row, rowIndex) =>
    rowIndex === page ? row.map((item, slotIndex) => (slotIndex === slot ? null : item)) : row,
  );
}

/** 当前页已指派数量。 */
export function assignedCount(pages: WheelPages, page: number): number {
  return pages[page]?.filter((item) => item !== null).length ?? 0;
}

/** 页码标签。 */
export function wheelPageLabel(page: number, total = WHEEL_PAGES): string {
  return `第 ${page + 1}/${total} 页`;
}
