import test from 'node:test';
import assert from 'node:assert/strict';

import { exportSummary, formatDuration, recorderSummary } from '../src/pages/recorderModel.ts';

test('时长格式化', () => {
  assert.equal(formatDuration(0), '0ms');
  assert.equal(formatDuration(-5), '0ms');
  assert.equal(formatDuration(850), '850ms');
  assert.equal(formatDuration(2300), '2.3s');
  assert.equal(formatDuration(Number.NaN), '0ms');
});

test('录制状态摘要', () => {
  assert.equal(recorderSummary({ recording: true, events: 12, durationMs: 1500 }), '录制中 · 12 个事件 · 1.5s');
  assert.equal(recorderSummary({ recording: false, events: 0, durationMs: 0 }), '未录制 · 0 个事件 · 0ms');
});

test('导出摘要包含忽略统计与方案步骤', () => {
  assert.equal(
    exportSummary({
      events: [{}, {}, {}],
      ignoredMouse: 2,
      ignoredKeys: 1,
      scheme: { rotationSteps: [{}, {}] },
    }),
    '事件 3 个 → 宏步骤 2 个（忽略鼠标 2、未知键 1）',
  );
  assert.equal(
    exportSummary({ events: [], ignoredMouse: 0, ignoredKeys: 0 }),
    '事件 0 个 → 宏步骤 0 个（忽略鼠标 0、未知键 0）',
  );
});
