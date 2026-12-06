import test from 'node:test';
import assert from 'node:assert/strict';

import { clampScale, fitScale, stepScale } from '../src/pages/canvasModel.ts';

test('缩放夹取到 0.4–2.5', () => {
  assert.equal(clampScale(0.1), 0.4);
  assert.equal(clampScale(9), 2.5);
  assert.equal(clampScale(Number.NaN), 1);
  assert.equal(clampScale(1.2), 1.2);
});

test('适应窗口缩放', () => {
  assert.equal(fitScale({ width: 400, height: 300 }, { width: 800, height: 600 }, 0), 2);
  assert.equal(fitScale({ width: 4000, height: 3000 }, { width: 800, height: 600 }, 0), 0.4);
  assert.equal(fitScale({ width: 0, height: 0 }, { width: 800, height: 600 }, 48), 2.5);
});

test('步进缩放', () => {
  assert.equal(stepScale(1, 1), 1.15);
  assert.equal(stepScale(1, -1), 0.85);
  assert.equal(stepScale(2.4, 1), 2.5);
});
