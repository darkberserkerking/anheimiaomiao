import test from 'node:test';
import assert from 'node:assert/strict';

import {
  AUTO_ABILITIES,
  SKILL_SLOT_COUNT,
  abilityBadge,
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
