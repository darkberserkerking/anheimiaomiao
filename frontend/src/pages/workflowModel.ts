import type { CanvasEdge, CanvasNode } from '../components/WorkflowCanvas';
import type { WorkflowEdge, WorkflowIR, WorkflowNode } from '../api/bridge';

/** 编辑态节点：画布位置与配置一起保存在内存里。 */
export interface EditorNode extends CanvasNode {
  config: Record<string, unknown>;
}

export const KIND_OPTIONS: Array<{ kind: string; label: string }> = [
  { kind: 'timer', label: '定时触发' },
  { kind: 'visionFindText', label: '查找文字' },
  { kind: 'visionFindImage', label: '查找图片' },
  { kind: 'visionReadSlotGrid', label: '读取格子' },
  { kind: 'aiJudge', label: '本地判定' },
  { kind: 'notify', label: '系统通知' },
  { kind: 'condition', label: '条件分支' },
  { kind: 'loop', label: '循环' },
  { kind: 'delay', label: '随机延迟' },
  { kind: 'timerStart', label: '计时开始' },
  { kind: 'timerStop', label: '计时停止' },
  { kind: 'textTemplate', label: '文本模板' },
  { kind: 'textToNumber', label: '文本转数字' },
  { kind: 'textInput', label: '文本输入' },
  { kind: 'stop', label: '停止' },
];

export const KIND_LABELS = new Map(KIND_OPTIONS.map((item) => [item.kind, item.label]));

/** 新增节点时的默认配置（与工作流引擎的字段约定一致）。 */
export function defaultConfig(kind: string): Record<string, unknown> {
  switch (kind) {
    case 'timer':
      return { intervalMs: 1000 };
    case 'delay':
      return { minMs: 100, maxMs: 300 };
    case 'notify':
      return { content: '工作流通知' };
    case 'visionFindText':
      return { text: '', region: { x: 0, y: 0, width: 640, height: 360 } };
    case 'aiJudge':
      return { choices: ['继续', '停止'], path: 'choice' };
    case 'condition':
      return { path: 'found' };
    case 'loop':
      return { iterations: 3 };
    case 'textTemplate':
      return { template: '{t}' };
    default:
      return {};
  }
}

/** 自动布局位置：每行 4 个节点。 */
export function nextPosition(index: number): { x: number; y: number } {
  return { x: 40 + (index % 4) * 220, y: 40 + Math.floor(index / 4) * 130 };
}

/** 从节点配置里读回画布位置（`config.ui`）。 */
export function readUi(config: Record<string, unknown> | undefined): { x: number; y: number } | null {
  const ui = config?.ui;
  if (!ui || typeof ui !== 'object') return null;
  const record = ui as Record<string, unknown>;
  if (typeof record.x !== 'number' || typeof record.y !== 'number') return null;
  return { x: record.x, y: record.y };
}

/** 节点显示名。 */
export function nodeLabel(node: WorkflowNode): string {
  return node.name || KIND_LABELS.get(node.kind) || node.kind;
}

/** 生成不重复的节点 id。 */
export function uniqueNodeId(nodes: EditorNode[], kind: string): string {
  const base = `${kind}-`;
  let index = 1;
  while (nodes.some((node) => node.id === `${base}${index}`)) index += 1;
  return `${base}${index}`;
}

/** 连线合法性检查：返回错误文案或 null。 */
export function connectionError(
  edges: CanvasEdge[],
  from: string,
  to: string,
): string | null {
  if (!from || !to || from === to) return '连线需要两个不同节点';
  if (edges.some((edge) => edge.from === from && edge.to === to)) return '该连线已存在';
  return null;
}

/** 编辑态 → 工作流 IR：位置写进 `config.ui`，不污染节点字段。 */
export function toWorkflowIR(
  nodes: EditorNode[],
  edges: CanvasEdge[],
  name: string,
): WorkflowIR {
  return {
    schemaVersion: 1,
    id: `wf-${name || 'local'}`,
    name,
    dryRunDefault: false,
    nodes: nodes.map((node) => ({
      id: node.id,
      kind: node.kind,
      name: node.name,
      config: { ...node.config, ui: { x: node.x, y: node.y } },
    })),
    edges: edges.map<WorkflowEdge>((edge) => ({
      from: edge.from,
      to: edge.to,
      fromPort: '',
      toPort: '',
      backEdge: false,
      maxRetries: 0,
    })),
  };
}

/** 工作流 IR → 编辑态：优先读 `config.ui`，否则按顺序自动布局。 */
export function fromWorkflowIR(workflow: WorkflowIR): {
  nodes: EditorNode[];
  edges: CanvasEdge[];
} {
  const nodes: EditorNode[] = (workflow.nodes ?? []).map((node, index) => {
    const ui = readUi(node.config) ?? nextPosition(index);
    return {
      id: node.id,
      kind: node.kind,
      name: nodeLabel(node),
      config: { ...(node.config ?? {}) },
      x: ui.x,
      y: ui.y,
    };
  });
  const edges: CanvasEdge[] = (workflow.edges ?? []).map((edge) => ({
    from: edge.from,
    to: edge.to,
    port: edge.fromPort || undefined,
  }));
  return { nodes, edges };
}

/** 自动整理：按顺序排成网格（3 列），返回新节点数组。 */
export function layoutNodes<T extends { x: number; y: number }>(nodes: T[]): T[] {
  const COLUMNS = 3;
  const GAP_X = 220;
  const GAP_Y = 150;
  const ORIGIN_X = 40;
  const ORIGIN_Y = 40;
  return nodes.map((node, index) => ({
    ...node,
    x: ORIGIN_X + (index % COLUMNS) * GAP_X,
    y: ORIGIN_Y + Math.floor(index / COLUMNS) * GAP_Y,
  }));
}

/** 导出文件名：名称转安全字符 + .json。 */
export function exportFileName(name: string, fallback = 'workflow'): string {
  const safe = name
    .trim()
    .replace(/[\\/:*?"<>|\s]+/g, '-')
    .replace(/-+/g, '-')
    .replace(/^-|-$/g, '');
  return `${safe || fallback}.json`;
}

/** 导出 JSON 文本（2 空格缩进、末尾换行）。 */
export function exportJson(value: unknown): string {
  return `${JSON.stringify(value, null, 2)}\n`;
}
