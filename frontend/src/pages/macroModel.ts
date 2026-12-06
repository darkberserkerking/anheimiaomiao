/** 按键宏页面模型（Node 内建 test 可测）。 */

export const AUTO_ABILITIES: Array<{ id: string; name: string; hint: string }> = [
  { id: 'auto_potion', name: '自动喝药', hint: '阈值/冷却参数待接入' },
  { id: 'auto_dodge', name: '自动闪避', hint: '触发条件待接入' },
  { id: 'auto_pickup', name: '自动拾取', hint: '白名单待接入' },
  { id: 'auto_interact', name: '自动交互', hint: '交互规则待接入' },
  { id: 'auto_aim', name: '自动瞄准', hint: '瞄准方式待接入' },
  { id: 'auto_move', name: '自动移动', hint: '移动步长待接入' },
];

export const SKILL_SLOT_COUNT = 6;

export const DEFAULT_SKILL_NAMES: string[] = ['旋风斩', '战吼', '', '', '', ''];

/** 自动能力状态徽标。 */
export function abilityBadge(enabled: boolean): { label: string; className: string } {
  return enabled
    ? { label: '开启', className: 'bg-[#e8f7ef] text-[#1f8a57]' }
    : { label: '关闭', className: 'bg-[#eef1f6] text-[#6f7478]' };
}

/** 技能槽名称（空槽显示占位）。 */
export function slotLabel(index: number, names: string[]): string {
  const name = names[index]?.trim();
  return name && name.length > 0 ? name : `技能槽 ${index + 1}（空）`;
}

export const TRIGGER_MODES: Array<{ value: string; label: string }> = [
  { value: 'hold', label: '按住' },
  { value: 'toggle', label: '点击' },
];

export const OUTPUT_MODES: Array<{ value: string; label: string; disabled?: boolean }> = [
  { value: 'standard', label: '标准输入' },
  { value: 'gamepad', label: '手柄（待接入）', disabled: true },
  { value: 'ghub', label: 'G HUB（待接入）', disabled: true },
];

export const COMBO_EMPTY_HINT = '拖入技能生成连招循环步骤条（当前可先点“+ 步骤”）';

/** 连招循环摘要。 */
export function comboSummary(
  steps: Array<{ enabled?: boolean }>,
  humanize: boolean,
): string {
  const enabled = steps.filter((step) => step.enabled !== false).length;
  const rhythm = humanize ? '拟人节奏开' : '拟人节奏关';
  return `${enabled}/${steps.length} 步启用 · ${rhythm}`;
}

/** 宏方案导出文件名。 */
export function schemeExportFileName(name: string): string {
  const safe = name
    .trim()
    .replace(/[\\/:*?"<>|\s]+/g, '-')
    .replace(/-+/g, '-')
    .replace(/^-|-$/g, '');
  return `${safe || 'macro-scheme'}.json`;
}
