import test from 'node:test';
import assert from 'node:assert/strict';

import {
  currentValueText,
  detectStatusLabel,
  formatBackupTime,
  planStatusLabel,
  summarizePlan,
} from '../src/pages/antiCensorModel.ts';

test('计划状态标签', () => {
  assert.equal(planStatusLabel(true, 2), '可执行（2 个现有文件）');
  assert.match(planStatusLabel(false, 0), /不可执行/);
});

test('计划摘要包含警告', () => {
  assert.equal(
    summarizePlan({ ready: true, items: [{ exists: true }, { exists: false }], warnings: [] }),
    '可执行（1 个现有文件）',
  );
  assert.match(
    summarizePlan({ ready: false, items: [], warnings: ['未选择游戏目录'] }),
    /不可执行.*未选择游戏目录/,
  );
});

test('备份时间格式化', () => {
  assert.equal(formatBackupTime(0), '—');
  assert.match(formatBackupTime(1796556983988), /2026/);
});

test('当前状态标签', () => {
  assert.deepEqual(detectStatusLabel({ enabled: true }), { label: '已开启', enabled: true });
  assert.deepEqual(detectStatusLabel({ enabled: false }), { label: '已关闭', enabled: false });
  assert.deepEqual(detectStatusLabel(null), { label: '已关闭', enabled: false });
});

test('当前配置值展示', () => {
  assert.equal(
    currentValueText({
      battleNetConfig: { launchArguments: '-launch' },
      gameConfig: { overrideArchive: '0' },
    }),
    '启动参数：-launch · OverrideArchive：0',
  );
  assert.match(currentValueText(null), /启动参数：未设置 · OverrideArchive：未设置/);
});
