import { useMemo, useState } from 'react';

import DebugLogWindow from '../components/DebugLogWindow';
import WorkflowCanvas, { type CanvasEdge, type CanvasNode } from '../components/WorkflowCanvas';

const NODES: CanvasNode[] = [
  { id: 'timer', name: '定时触发', kind: 'timer', x: 24, y: 32 },
  { id: 'vision', name: '查找文字', kind: 'visionFindText', x: 240, y: 32 },
  { id: 'ai', name: '本地判定', kind: 'aiJudge', x: 456, y: 32 },
  { id: 'notify', name: '系统通知', kind: 'notify', x: 672, y: 32 },
  { id: 'stop', name: '停止', kind: 'stop', x: 888, y: 32 },
];

const EDGES: CanvasEdge[] = [
  { from: 'timer', to: 'vision' },
  { from: 'vision', to: 'ai' },
  { from: 'ai', to: 'notify' },
  { from: 'notify', to: 'stop' },
];

function plan(nodes: CanvasNode[], edges: CanvasEdge[]): string[] {
  const outgoing = new Map<string, string[]>();
  const targets = new Set<string>();
  for (const edge of edges) {
    const list = outgoing.get(edge.from) ?? [];
    list.push(edge.to);
    outgoing.set(edge.from, list);
    targets.add(edge.to);
  }
  const roots = nodes.filter((node) => !targets.has(node.id)).map((node) => node.id);
  const planned: string[] = [];
  const seen = new Set<string>();
  const queue = [...roots];
  while (queue.length > 0) {
    const id = queue.shift();
    if (id === undefined || seen.has(id)) continue;
    seen.add(id);
    planned.push(id);
    for (const next of outgoing.get(id) ?? []) queue.push(next);
  }
  return planned;
}

/** 工作流编辑器：画布、本地演练与调试窗口，全程不发请求。 */
export default function WorkflowEditor() {
  const [selectedId, setSelectedId] = useState('timer');
  const [logs, setLogs] = useState<string[]>([]);
  const planned = useMemo(() => plan(NODES, EDGES), []);

  const dryRun = () => {
    setLogs((current) => [
      ...current,
      `演练：计划执行 ${planned.length} 个节点（${planned.join(' → ')}），零副作用。`,
    ]);
  };

  return (
    <main className="min-h-screen bg-slate-950 p-6 text-slate-100">
      <header className="mb-4 flex items-center justify-between">
        <div>
          <h1 className="text-xl font-semibold">暗黑喵喵 · 工作流</h1>
          <p className="mt-1 text-sm text-slate-400">本地 IR 编辑与演练，不连接外部服务。</p>
        </div>
        <button
          type="button"
          className="rounded bg-amber-500 px-4 py-2 text-sm font-medium text-slate-950"
          onClick={dryRun}
        >
          本地演练
        </button>
      </header>
      <div className="grid gap-4 xl:grid-cols-[1fr_360px]">
        <WorkflowCanvas
          nodes={NODES}
          edges={EDGES}
          selectedId={selectedId}
          onSelect={setSelectedId}
        />
        <DebugLogWindow lines={logs} onClear={() => setLogs([])} />
      </div>
      <p className="mt-3 text-xs text-slate-500">当前选中：{selectedId}</p>
    </main>
  );
}
