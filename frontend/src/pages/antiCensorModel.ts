/** 反和谐页的纯展示逻辑（Node 内建 test 可测）。 */

/** 计划状态标签。 */
export function planStatusLabel(ready: boolean, existsCount: number): string {
  if (ready) return `可执行（${existsCount} 个现有文件）`;
  return '不可执行（缺少现有目标文件或未填写参数）';
}

/** 计划摘要。 */
export function summarizePlan(plan: {
  ready: boolean;
  items: Array<{ exists: boolean }>;
  warnings: string[];
}): string {
  const exists = plan.items.filter((item) => item.exists).length;
  const head = planStatusLabel(plan.ready, exists);
  return plan.warnings.length > 0 ? `${head} · ${plan.warnings.join('；')}` : head;
}

/** 备份时间格式化。 */
export function formatBackupTime(atMs: number): string {
  if (!Number.isFinite(atMs) || atMs <= 0) return '—';
  return new Date(atMs).toLocaleString('zh-CN');
}
