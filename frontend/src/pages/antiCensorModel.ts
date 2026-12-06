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

/** 当前状态标签（已开启 = OverrideArchive 为 0）。 */
export function detectStatusLabel(detect: {
  enabled?: boolean;
  gameConfig?: { overrideArchive?: string | null } | null;
} | null): { label: string; enabled: boolean } {
  const enabled = detect?.enabled === true;
  return { label: enabled ? '已开启' : '已关闭', enabled };
}

/** 当前配置值展示。 */
export function currentValueText(detect: {
  battleNetConfig?: { launchArguments?: string | null } | null;
  gameConfig?: { overrideArchive?: string | null } | null;
} | null): string {
  const launch = detect?.battleNetConfig?.launchArguments;
  const override = detect?.gameConfig?.overrideArchive;
  const launchText = launch === null || launch === undefined ? '未设置' : launch || '（空）';
  const overrideText = override === null || override === undefined ? '未设置' : override;
  return `启动参数：${launchText} · OverrideArchive：${overrideText}`;
}
