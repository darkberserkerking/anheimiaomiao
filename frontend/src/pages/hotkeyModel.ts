/** 全局热键动作（与桥端白名单一致，只做本地安全动作）。 */
export const HOTKEY_ACTIONS: Array<{ action: string; label: string }> = [
  { action: 'all-stop', label: '全部急停（宏/工作流/连点器）' },
  { action: 'macro-stop', label: '停止宏方案' },
  { action: 'workflow-stop', label: '停止工作流' },
  { action: 'clicker-stop', label: '停止连点器' },
  { action: 'compass-toggle', label: '自动罗盘启停' },
];

export function actionLabel(action: string): string {
  return HOTKEY_ACTIONS.find((item) => item.action === action)?.label ?? action;
}

export interface HotkeyEventLike {
  key: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

const MODIFIER_KEYS = new Set(['Control', 'Alt', 'Shift', 'Meta', 'OS', 'Win']);

/** 把主键名规范化为桥端可解析的名称；不支持返回 null。 */
export function normalizeMainKey(key: string): string | null {
  const upper = key.toUpperCase();
  if (upper.length === 1 && /[A-Z0-9]/.test(upper)) return upper;
  if (/^F([1-9]|1[0-2])$/.test(upper)) return upper;
  switch (upper) {
    case ' ':
    case 'SPACE':
    case 'SPACEBAR':
      return 'SPACE';
    case 'TAB':
      return 'TAB';
    case 'ESCAPE':
    case 'ESC':
      return 'ESC';
    case 'ENTER':
    case 'RETURN':
      return 'ENTER';
    case 'HOME':
    case 'END':
    case 'DELETE':
    case 'DEL':
    case 'PAGEUP':
    case 'PAGEDOWN':
    case 'UP':
    case 'DOWN':
    case 'LEFT':
    case 'RIGHT':
    case 'ARROWUP':
    case 'ARROWDOWN':
    case 'ARROWLEFT':
    case 'ARROWRIGHT':
    case 'BACKSPACE':
      return upper === 'ARROWUP'
        ? 'UP'
        : upper === 'ARROWDOWN'
          ? 'DOWN'
          : upper === 'ARROWLEFT'
            ? 'LEFT'
            : upper === 'ARROWRIGHT'
              ? 'RIGHT'
              : upper === 'DEL'
                ? 'DELETE'
                : upper;
    default:
      return null;
  }
}

/** 组合键 → 文本（CTRL+ALT+SHIFT+WIN 固定顺序）；仅修饰键或未知键返回 null。 */
export function formatHotkey(event: HotkeyEventLike): string | null {
  if (MODIFIER_KEYS.has(event.key)) return null;
  const main = normalizeMainKey(event.key);
  if (!main) return null;
  const parts: string[] = [];
  if (event.ctrlKey) parts.push('CTRL');
  if (event.altKey) parts.push('ALT');
  if (event.shiftKey) parts.push('SHIFT');
  if (event.metaKey) parts.push('WIN');
  parts.push(main);
  return parts.join('+');
}
