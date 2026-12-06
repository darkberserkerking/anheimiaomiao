import test from 'node:test';
import assert from 'node:assert/strict';

import {
  actionLabel,
  formatHotkey,
  HOTKEY_ACTIONS,
  normalizeMainKey,
} from '../src/pages/hotkeyModel.ts';

function event(key, modifiers = {}) {
  return {
    key,
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    metaKey: false,
    ...modifiers,
  };
}

test('组合键按 CTRL/ALT/SHIFT/WIN 固定顺序格式化', () => {
  assert.equal(formatHotkey(event('F12', { ctrlKey: true })), 'CTRL+F12');
  assert.equal(
    formatHotkey(event('F1', { shiftKey: true, ctrlKey: true })),
    'CTRL+SHIFT+F1',
  );
  assert.equal(formatHotkey(event('d', { altKey: true })), 'ALT+D');
  assert.equal(formatHotkey(event('q', { metaKey: true })), 'WIN+Q');
});

test('仅修饰键或未知主键返回 null', () => {
  assert.equal(formatHotkey(event('Control', { ctrlKey: true })), null);
  assert.equal(formatHotkey(event('Shift', { shiftKey: true })), null);
  assert.equal(formatHotkey(event('Mouse1')), null);
  assert.equal(formatHotkey(event('F13')), null);
});

test('主键规范化覆盖空格/转义/方向键', () => {
  assert.equal(normalizeMainKey(' '), 'SPACE');
  assert.equal(normalizeMainKey('Escape'), 'ESC');
  assert.equal(normalizeMainKey('ArrowUp'), 'UP');
  assert.equal(normalizeMainKey('F8'), 'F8');
  assert.equal(normalizeMainKey('1'), '1');
  assert.equal(normalizeMainKey('NO_SUCH_KEY'), null);
});

test('动作标签与桥端白名单一致', () => {
  assert.deepEqual(
    HOTKEY_ACTIONS.map((item) => item.action),
    ['all-stop', 'macro-stop', 'workflow-stop', 'clicker-stop', 'compass-toggle'],
  );
  assert.equal(actionLabel('all-stop'), '全部急停（宏/工作流/连点器）');
  assert.equal(actionLabel('unknown'), 'unknown');
});
