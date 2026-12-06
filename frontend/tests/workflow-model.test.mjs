import test from 'node:test';
import assert from 'node:assert/strict';

import {
  connectionError,
  defaultConfig,
  fromWorkflowIR,
  nextPosition,
  toWorkflowIR,
  uniqueNodeId,
  layoutNodes,
  exportFileName,
  exportJson,
} from '../src/pages/workflowModel.ts';

test('默认配置与未知类型', () => {
  assert.equal(defaultConfig('timer').intervalMs, 1000);
  assert.deepEqual(defaultConfig('unknown-kind'), {});
  const loop = defaultConfig('loop');
  assert.equal(loop.iterations, 3);
});

test('自动布局每行四个节点', () => {
  assert.deepEqual(nextPosition(0), { x: 40, y: 40 });
  assert.deepEqual(nextPosition(3), { x: 40 + 3 * 220, y: 40 });
  assert.deepEqual(nextPosition(4), { x: 40, y: 170 });
});

test('编辑态与 IR 往返保留画布位置', () => {
  const nodes = [
    {
      id: 'timer-1',
      kind: 'timer',
      name: '定时触发',
      config: { intervalMs: 500 },
      x: 12,
      y: 34,
    },
    {
      id: 'stop-1',
      kind: 'stop',
      name: '停止',
      config: {},
      x: 200,
      y: 60,
    },
  ];
  const ir = toWorkflowIR(nodes, [{ from: 'timer-1', to: 'stop-1' }], '演示');
  assert.equal(ir.id, 'wf-演示');
  assert.equal(ir.nodes[0].config.intervalMs, 500);
  assert.deepEqual(ir.nodes[0].config.ui, { x: 12, y: 34 });
  assert.equal(ir.edges[0].fromPort, '');

  const restored = fromWorkflowIR(ir);
  assert.equal(restored.nodes[0].x, 12);
  assert.equal(restored.nodes[0].y, 34);
  assert.equal(restored.nodes[1].x, 200);
  assert.equal(restored.edges[0].to, 'stop-1');
});

test('无 ui 位置时按顺序自动布局', () => {
  const restored = fromWorkflowIR({
    schemaVersion: 1,
    id: 'wf-x',
    name: 'x',
    nodes: [{ id: 'a', kind: 'timer', config: {} }],
    edges: [],
  });
  assert.deepEqual({ x: restored.nodes[0].x, y: restored.nodes[0].y }, nextPosition(0));
});

test('节点 id 去重', () => {
  const nodes = [
    { id: 'timer-1', kind: 'timer', name: 'a', config: {}, x: 0, y: 0 },
    { id: 'timer-2', kind: 'timer', name: 'b', config: {}, x: 0, y: 0 },
  ];
  assert.equal(uniqueNodeId(nodes, 'timer'), 'timer-3');
  assert.equal(uniqueNodeId(nodes, 'notify'), 'notify-1');
});

test('连线校验', () => {
  const edges = [{ from: 'a', to: 'b' }];
  assert.equal(connectionError(edges, 'a', 'a'), '连线需要两个不同节点');
  assert.equal(connectionError(edges, '', 'b'), '连线需要两个不同节点');
  assert.equal(connectionError(edges, 'a', 'b'), '该连线已存在');
  assert.equal(connectionError(edges, 'b', 'a'), null);
});

test('自动整理按 3 列网格排布', () => {
  const nodes = [
    { id: 'a', x: 0, y: 0 },
    { id: 'b', x: 0, y: 0 },
    { id: 'c', x: 0, y: 0 },
    { id: 'd', x: 0, y: 0 },
  ];
  const arranged = layoutNodes(nodes);
  assert.deepEqual(
    arranged.map((node) => [node.x, node.y]),
    [
      [40, 40],
      [260, 40],
      [480, 40],
      [40, 190],
    ],
  );
  assert.equal(arranged[0].id, 'a');
});

test('自动整理不修改原数组', () => {
  const nodes = [{ id: 'a', x: 9, y: 9 }];
  const arranged = layoutNodes(nodes);
  assert.notEqual(arranged, nodes);
  assert.equal(nodes[0].x, 9);
});

test('导出文件名规范化', () => {
  assert.equal(exportFileName('我的 工作流/测试'), '我的-工作流-测试.json');
  assert.equal(exportFileName('  '), 'workflow.json');
  assert.equal(exportFileName('a:b*c?'), 'a-b-c.json');
});

test('导出 JSON 带缩进与换行', () => {
  assert.equal(exportJson({ a: 1 }), '{\n  "a": 1\n}\n');
});
