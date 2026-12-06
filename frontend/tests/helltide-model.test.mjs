import test from 'node:test';
import assert from 'node:assert/strict';

import { formatHelltideProgress, helltidePercent } from '../src/pages/helltideModel.ts';

test('地狱狂潮进度摘要', () => {
  assert.equal(
    formatHelltideProgress({
      cursor: 2,
      total: 5,
      wave: 1,
      towers: 1,
      aether: 0,
      offerings: 0,
      lastAction: '清理魂塔 1',
    }),
    '2/5 · 波次 1 · 塔 1 · 以太 0 · 供奉 0 · 清理魂塔 1',
  );
  assert.match(
    formatHelltideProgress({
      cursor: 5,
      total: 5,
      wave: 0,
      towers: 2,
      aether: 1,
      offerings: 1,
      lastAction: '完成',
    }),
    /5\/5 · 塔 2 · 以太 1 · 供奉 1 · 完成/,
  );
});

test('百分比夹取', () => {
  assert.equal(helltidePercent({ cursor: 2, total: 5 }), 40);
  assert.equal(helltidePercent({ cursor: 0, total: 0 }), 0);
  assert.equal(helltidePercent({ cursor: 9, total: 5 }), 100);
});
