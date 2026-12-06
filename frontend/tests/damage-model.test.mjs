import test from 'node:test';
import assert from 'node:assert/strict';

import {
  affixSummary,
  describeResult,
  formatDelta,
  parseAffixValue,
  verdictTone,
} from '../src/pages/damageModel.ts';

test('变化百分比格式化带符号', () => {
  assert.equal(formatDelta(20), '+20.0%');
  assert.equal(formatDelta(-5.25), '-5.3%');
  assert.equal(formatDelta(0), '0%');
  assert.equal(formatDelta(undefined), '—');
});

test('结论色调：提升绿、下降红、持平中性', () => {
  assert.equal(verdictTone('明显提升'), 'text-[#1f8a57]');
  assert.equal(verdictTone('小幅下降'), 'text-[#c23b3b]');
  assert.equal(verdictTone('持平'), 'text-[#6f7478]');
  assert.equal(verdictTone(undefined), 'text-sub');
});

test('词缀数值解析限制范围', () => {
  assert.equal(parseAffixValue('12.5'), 12.5);
  assert.equal(parseAffixValue('abc'), 0);
  assert.equal(parseAffixValue('-5'), -5);
  assert.equal(parseAffixValue('99999999'), 1_000_000);
});

test('词缀摘要包含单位与空状态', () => {
  assert.equal(affixSummary([]), '无词条');
  assert.equal(
    affixSummary([
      { id: 'r1', name: '暴击伤害', value: 12, unit: 'percent', conditional: false },
      { id: 'r2', name: '', value: 1000, unit: 'flat', conditional: false },
    ]),
    '暴击伤害 12% / r2 1000',
  );
});

test('计算过程摘要', () => {
  assert.equal(
    describeResult({ beforeScore: 10, afterScore: 12, deltaPercent: 20, verdict: '明显提升' }),
    '10 → 12（+20.0%）· 明显提升',
  );
  assert.match(
    describeResult({
      beforeScore: 0,
      afterScore: 5,
      deltaPercent: 100,
      verdict: '明显提升',
      ignoredConditional: [{ name: '条件增伤' }],
    }),
    /条件词条未计入：条件增伤/,
  );
});
