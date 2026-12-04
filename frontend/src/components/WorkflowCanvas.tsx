export interface CanvasNode {
  id: string;
  name: string;
  kind: string;
  x: number;
  y: number;
}

export interface CanvasEdge {
  from: string;
  to: string;
  port?: string;
}

interface WorkflowCanvasProps {
  nodes: CanvasNode[];
  edges: CanvasEdge[];
  selectedId?: string;
  onSelect?: (id: string) => void;
}

/** 纯本地工作流画布：只渲染节点与连线，不发起请求。 */
export default function WorkflowCanvas({
  nodes,
  edges,
  selectedId,
  onSelect,
}: WorkflowCanvasProps) {
  const positions = new Map(nodes.map((node) => [node.id, node]));
  return (
    <div className="relative min-h-[360px] overflow-auto rounded-lg border border-slate-700 bg-slate-900 p-4">
      <svg className="pointer-events-none absolute inset-0 h-full w-full" aria-hidden="true">
        {edges.map((edge) => {
          const from = positions.get(edge.from);
          const to = positions.get(edge.to);
          if (!from || !to) return null;
          return (
            <line
              key={`${edge.from}-${edge.to}-${edge.port ?? ''}`}
              x1={from.x + 80}
              y1={from.y + 24}
              x2={to.x}
              y2={to.y + 24}
              stroke="#64748b"
              strokeWidth="2"
              markerEnd="url(#arrow)"
            />
          );
        })}
        <defs>
          <marker id="arrow" markerWidth="8" markerHeight="8" refX="6" refY="4" orient="auto">
            <path d="M0,0 L8,4 L0,8 z" fill="#64748b" />
          </marker>
        </defs>
      </svg>
      {nodes.map((node) => (
        <button
          key={node.id}
          type="button"
          className={`absolute w-40 rounded border px-3 py-2 text-left text-xs ${
            selectedId === node.id
              ? 'border-amber-400 bg-amber-500/20 text-amber-100'
              : 'border-slate-600 bg-slate-800 text-slate-200'
          }`}
          style={{ left: node.x, top: node.y }}
          onClick={() => onSelect?.(node.id)}
        >
          <span className="block font-mono text-[10px] text-slate-400">{node.kind}</span>
          <span className="block truncate">{node.name}</span>
        </button>
      ))}
    </div>
  );
}
