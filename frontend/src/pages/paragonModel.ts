/** 自动巅峰盘页的纯展示逻辑（Node 内建 test 可测）。 */

/** 节点填充色：起始绿、雕文紫、已规划蓝、普通灰。 */
export function nodeColor(kind: string, planned: boolean): string {
  if (kind === 'start') return '#1F8A57';
  if (planned) return '#5E6AD2';
  if (kind === 'glyph') return '#8B5CF6';
  return '#9AA4B2';
}

/** 规划摘要。 */
export function planSummary(plan: {
  steps: unknown[];
  totalCost: number;
  remainingBudget: number;
  reason: string;
}): string {
  return `${plan.steps.length} 个节点 · 花费 ${plan.totalCost} · 剩余预算 ${plan.remainingBudget} · ${plan.reason}`;
}

/** 执行状态摘要。 */
export function formatParagonProgress(status: {
  cursor: number;
  total: number;
  spent: number;
  lastStep: string;
  done: boolean;
}): string {
  return `${status.cursor}/${status.total} · 已花费 ${status.spent} · ${status.lastStep || '—'}${status.done ? ' · 完成' : ''}`;
}
