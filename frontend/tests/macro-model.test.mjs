import test from 'node:test';
import assert from 'node:assert/strict';

import {
  AUTO_ABILITIES,
  COMBO_EMPTY_HINT,
  OUTPUT_MODES,
  SKILL_SLOT_COUNT,
  TRIGGER_MODES,
  abilityBadge,
  comboSummary,
  schemeExportFileName,
  slotLabel,
} from '../src/pages/macroModel.ts';

test('自动能力为 6 项', () => {
  assert.equal(AUTO_ABILITIES.length, 6);
  assert.equal(AUTO_ABILITIES[0].name, '自动喝药');
  assert.equal(AUTO_ABILITIES[5].id, 'auto_move');
});

test('技能槽数量与标签', () => {
  assert.equal(SKILL_SLOT_COUNT, 6);
  assert.equal(slotLabel(0, ['旋风斩']), '旋风斩');
  assert.equal(slotLabel(2, ['旋风斩', '战吼']), '技能槽 3（空）');
});

test('自动能力徽标', () => {
  assert.deepEqual(abilityBadge(true), { label: '开启', className: 'bg-[#e8f7ef] text-[#1f8a57]' });
  assert.deepEqual(abilityBadge(false), { label: '关闭', className: 'bg-[#eef1f6] text-[#6f7478]' });
});

test('连招循环摘要与空态提示', () => {
  assert.equal(comboSummary([{ enabled: true }, { enabled: false }, {}], true), '2/3 步启用 · 拟人节奏开');
  assert.match(COMBO_EMPTY_HINT, /拖入技能生成连招循环步骤条/);
});

test('触发/输出方式选项（手柄/G HUB 禁用）', () => {
  assert.equal(TRIGGER_MODES.length, 2);
  assert.equal(OUTPUT_MODES[0].label, '标准输入');
  assert.equal(OUTPUT_MODES.filter((item) => item.disabled).length, 2);
});

test('宏方案导出文件名', () => {
  assert.equal(schemeExportFileName('旋风 斩'), '旋风-斩.json');
  assert.equal(schemeExportFileName(''), 'macro-scheme.json');
});
