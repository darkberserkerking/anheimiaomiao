/** 工作流画布视口模型（Node 内建 test 可测）。 */

export const MIN_SCALE = 0.4;
export const MAX_SCALE = 2.5;

/** 缩放夹取。 */
export function clampScale(scale: number): number {
  if (!Number.isFinite(scale)) return 1;
  return Math.max(MIN_SCALE, Math.min(MAX_SCALE, scale));
}

/** 适应窗口缩放：按内容边界与视口尺寸计算（含内边距）。 */
export function fitScale(
  bounds: { width: number; height: number },
  viewport: { width: number; height: number },
  padding = 48,
): number {
  const width = Math.max(1, bounds.width + padding * 2);
  const height = Math.max(1, bounds.height + padding * 2);
  return clampScale(Math.min(viewport.width / width, viewport.height / height));
}

/** 步进缩放（+ / −）。 */
export function stepScale(scale: number, direction: 1 | -1): number {
  return clampScale(scale + direction * 0.15);
}
