import test from 'node:test';
import assert from 'node:assert/strict';

import { formatParagonProgress, nodeColor, planSummary } from '../src/pages/paragonModel.ts';

test('节点颜色优先级：起始 > 已规划 > 雕文 > 普通', () => {
  assert.equal(nodeColor('start', false), '#1F8A57');
  assert.equal(nodeColor('normal', true), '#5E6AD2');
  assert.equal(nodeColor('glyph', false), '#8B5CF6');
  assert.equal(nodeColor('normal', false), '#9AA4B2');
});

test('规划摘要', () => {
  assert.equal(
    planSummary({ steps: [1, 2, 3], totalCost: 5, remainingBudget: 15, reason: '预算/邻接限制' }),
    '3 个节点 · 花费 5 · 剩余预算 15 · 预算/邻接限制',
  );
});

test('执行状态摘要', () => {
  assert.equal(
    formatParagonProgress({ cursor: 3, total: 5, spent: 6, lastStep: '节点A', done: false }),
    '3/5 · 已花费 6 · 节点A',
  );
  assert.equal(
    formatParagonProgress({ cursor: 5, total: 5, spent: 9, lastStep: '完成', done: true }),
    '5/5 · 已花费 9 · 完成 · 完成',
  );
});
