import test from 'node:test';
import assert from 'node:assert/strict';

import {
  MENU_TOGGLES,
  featureBadge,
  featureSummary,
  formatMagicProgress,
  progressPercent,
} from '../src/pages/magicBoxModel.ts';

test('处理进度摘要', () => {
  assert.equal(
    formatMagicProgress({ processed: 3, total: 6, failed: 1, skipped: 2 }),
    '3/6 已处理 · 失败 1 · 跳过 2',
  );
});

test('进度百分比夹取到 0–100', () => {
  assert.equal(progressPercent({ processed: 3, total: 6 }), 50);
  assert.equal(progressPercent({ processed: 0, total: 0 }), 0);
  assert.equal(progressPercent({ processed: 9, total: 6 }), 100);
});

test('功能状态标签', () => {
  assert.deepEqual(featureBadge('ready'), { label: '可用', className: 'bg-[#e8f7ef] text-[#1f8a57]' });
  assert.deepEqual(featureBadge('planned'), { label: '待接入', className: 'bg-[#eef1f6] text-[#6f7478]' });
});

test('常驻菜单与功能库摘要', () => {
  assert.equal(MENU_TOGGLES.length, 3);
  assert.equal(MENU_TOGGLES[0].label, '魔盒界面');
  assert.equal(featureSummary(13), '已内置 13 项 / 预留位 5 项');
  assert.equal(featureSummary(20), '已内置 20 项 / 预留位 0 项');
});
