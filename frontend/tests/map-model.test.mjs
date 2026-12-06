import test from 'node:test';
import assert from 'node:assert/strict';

import {
  beaconSummary,
  formatLocalize,
  formatNavStatus,
  hexToRgba,
  pathSummary,
  poiColor,
  scalePoint,
} from '../src/pages/mapModel.ts';

test('兴趣点颜色按类型区分', () => {
  assert.equal(poiColor('altar'), '#5E6AD2');
  assert.equal(poiColor('chest'), '#C58A2B');
  assert.equal(poiColor('unknown'), '#6F7478');
});

test('世界坐标缩放到视口', () => {
  assert.deepEqual(scalePoint({ x: 400, y: 300 }, { width: 800, height: 600 }, { width: 400, height: 300 }), {
    x: 200,
    y: 150,
  });
  assert.deepEqual(scalePoint({ x: 0, y: 0 }, { width: 0, height: 0 }, { width: 400, height: 300 }), {
    x: 0,
    y: 0,
  });
});

test('寻路结果摘要', () => {
  assert.equal(pathSummary({ ok: true, points: 12, length: 345.67 }), '12 个路点 · 约 345.7 像素');
  assert.equal(pathSummary({ ok: false, error: '无可行路径' }), '寻路失败：无可行路径');
});

test('人物定位摘要', () => {
  assert.equal(
    formatLocalize({ found: true, screen: { x: 605.4, y: 449.2 }, world: { x: 100.2, y: 200.6 }, pixels: 12 }),
    '屏幕(605,449) → 世界(100,201) · 12 像素',
  );
  assert.match(formatLocalize({ found: false, reason: '未找到颜色' }), /未找到人物标记/);
});

test('导航状态摘要', () => {
  assert.equal(
    formatNavStatus({ distance: 28.28, replans: 1, markerFound: true, lastAction: '前进' }),
    '标记已识别 · 距离 28px · 重规划 1 · 前进',
  );
});

test('信标颜色转换与回退', () => {
  assert.deepEqual(hexToRgba('#FF0000'), [1, 0, 0, 1]);
  assert.deepEqual(hexToRgba('bad-color'), [1, 0.84, 0, 1]);
});

test('信标摘要', () => {
  assert.equal(beaconSummary([]), '无信标');
  assert.equal(
    beaconSummary([{ slot: 'worm', distance: 42.4 }, { slot: 'helltide', distance: null }]),
    'worm 42码 · helltide',
  );
});
