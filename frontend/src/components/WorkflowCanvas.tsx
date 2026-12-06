import { useCallback, useEffect, useRef, useState } from 'react';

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
  onMoveNode?: (id: string, x: number, y: number) => void;
}

const NODE_WIDTH = 160;

/** 纯本地工作流画布：渲染节点与连线，支持拖拽移动与选中，不发起请求。 */
export default function WorkflowCanvas({
  nodes,
  edges,
  selectedId,
  onSelect,
  onMoveNode,
}: WorkflowCanvasProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const dragRef = useRef<{
    id: string;
    offsetX: number;
    offsetY: number;
  } | null>(null);
  const [draggingId, setDraggingId] = useState<string | null>(null);

  const handlePointerDown = useCallback(
    (event: React.PointerEvent<HTMLButtonElement>, node: CanvasNode) => {
      onSelect?.(node.id);
      if (!onMoveNode) return;
      const rect = containerRef.current?.getBoundingClientRect();
      if (!rect) return;
      dragRef.current = {
        id: node.id,
        offsetX: event.clientX - rect.left - node.x,
        offsetY: event.clientY - rect.top - node.y,
      };
      setDraggingId(node.id);
      event.preventDefault();
    },
    [onMoveNode, onSelect],
  );

  useEffect(() => {
    if (!draggingId || !onMoveNode) return;
    const move = (event: PointerEvent) => {
      const drag = dragRef.current;
      const rect = containerRef.current?.getBoundingClientRect();
      if (!drag || !rect) return;
      const x = Math.max(0, Math.round(event.clientX - rect.left - drag.offsetX));
      const y = Math.max(0, Math.round(event.clientY - rect.top - drag.offsetY));
      onMoveNode(drag.id, x, y);
    };
    const up = () => {
      dragRef.current = null;
      setDraggingId(null);
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
    return () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
    };
  }, [draggingId, onMoveNode]);

  const positions = new Map(nodes.map((node) => [node.id, node]));
  return (
    <div
      ref={containerRef}
      className="relative min-h-[420px] overflow-auto rounded-lg border border-slate-700 bg-slate-900 p-4"
    >
      <svg className="pointer-events-none absolute inset-0 h-full w-full" aria-hidden="true">
        {edges.map((edge) => {
          const from = positions.get(edge.from);
          const to = positions.get(edge.to);
          if (!from || !to) return null;
          const key = `${edge.from}-${edge.to}-${edge.port ?? ''}`;
          return (
            <line
              key={key}
              x1={from.x + NODE_WIDTH / 2}
              y1={from.y + 24}
              x2={to.x + NODE_WIDTH / 2}
              y2={to.y + 24}
              stroke="#64748b"
              strokeWidth="2"
              markerEnd="url(#workflow-arrow)"
            />
          );
        })}
        <defs>
          <marker id="workflow-arrow" markerWidth="8" markerHeight="8" refX="6" refY="4" orient="auto">
            <path d="M0,0 L8,4 L0,8 z" fill="#64748b" />
          </marker>
        </defs>
      </svg>
      {nodes.map((node) => (
        <button
          key={node.id}
          type="button"
          className={`absolute w-40 touch-none rounded border px-3 py-2 text-left text-xs ${
            selectedId === node.id
              ? 'border-amber-400 bg-amber-500/20 text-amber-100'
              : 'border-slate-600 bg-slate-800 text-slate-200'
          } ${draggingId === node.id ? 'opacity-80' : ''}`}
          style={{ left: node.x, top: node.y, width: NODE_WIDTH }}
          onPointerDown={(event) => handlePointerDown(event, node)}
        >
          <span className="block font-mono text-[10px] text-slate-400">{node.kind}</span>
          <span className="block truncate">{node.name || node.id}</span>
        </button>
      ))}
      {nodes.length === 0 ? (
        <p className="text-sm text-slate-500">画布为空：从下方节点面板添加节点，或新建工作流。</p>
      ) : null}
    </div>
  );
}
