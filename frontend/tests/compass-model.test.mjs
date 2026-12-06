import test from 'node:test';
import assert from 'node:assert/strict';

import { compassActionLabel, formatCompassStatus } from '../src/pages/compassModel.ts';

test('罗盘动作标签', () => {
  assert.equal(compassActionLabel('turn-left'), '左转');
  assert.equal(compassActionLabel('advance'), '前进');
  assert.equal(compassActionLabel('arrived'), '已到达');
  assert.equal(compassActionLabel(''), '—');
  assert.equal(compassActionLabel('unknown'), 'unknown');
});

test('罗盘状态摘要', () => {
  assert.equal(
    formatCompassStatus({ found: true, action: 'turn-right', angle: 24.8, distance: 447.2, frames: 6 }),
    '已识别箭头 · 右转 · 角度 25° · 距离 447px · 6 帧',
  );
  assert.equal(
    formatCompassStatus({ found: false, action: 'search', angle: 0, distance: 0, frames: 3 }),
    '未识别箭头 · 搜索箭头 · 角度 0° · 距离 0px · 3 帧',
  );
});
