/** 录制面板的纯展示逻辑（便于 Node 内建 test 单测）。 */

/** 毫秒 → 人类可读时长（如 0ms / 850ms / 2.3s）。 */
export function formatDuration(ms: number): string {
  if (!Number.isFinite(ms) || ms < 0) return '0ms';
  if (ms < 1000) return `${Math.round(ms)}ms`;
  const seconds = ms / 1000;
  return `${Math.round(seconds * 10) / 10}s`;
}

/** 录制状态摘要。 */
export function recorderSummary(status: {
  recording: boolean;
  events: number;
  durationMs: number;
}): string {
  const state = status.recording ? '录制中' : '未录制';
  return `${state} · ${status.events} 个事件 · ${formatDuration(status.durationMs)}`;
}

/** 导出结果摘要（含忽略统计）。 */
export function exportSummary(exported: {
  events: unknown[];
  ignoredMouse: number;
  ignoredKeys: number;
  scheme?: { rotationSteps?: unknown[] };
}): string {
  const steps = exported.scheme?.rotationSteps?.length ?? 0;
  return `事件 ${exported.events.length} 个 → 宏步骤 ${steps} 个（忽略鼠标 ${exported.ignoredMouse}、未知键 ${exported.ignoredKeys}）`;
}
