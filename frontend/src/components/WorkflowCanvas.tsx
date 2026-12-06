import { useCallback, useEffect, useRef, useState } from 'react';

import { clampScale, fitScale, stepScale } from '../pages/canvasModel';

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
const CANVAS_WIDTH = 4000;
const CANVAS_HEIGHT = 3000;

/** 纯本地工作流画布：节点拖拽、选中、视口平移/缩放/锁定，不发起请求。 */
export default function WorkflowCanvas({
  nodes,
  edges,
  selectedId,
  onSelect,
  onMoveNode,
}: WorkflowCanvasProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const dragRef = useRef<{ id: string; offsetX: number; offsetY: number } | null>(null);
  const panRef = useRef<{ startX: number; startY: number; viewX: number; viewY: number } | null>(null);
  const [draggingId, setDraggingId] = useState<string | null>(null);
  const [view, setView] = useState({ x: 16, y: 16, scale: 1 });
  const [locked, setLocked] = useState(false);
  const [spaceHeld, setSpaceHeld] = useState(false);

  useEffect(() => {
    const down = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (target && ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName)) return;
      if (event.code === 'Space') {
        event.preventDefault();
        setSpaceHeld(true);
      }
    };
    const up = (event: KeyboardEvent) => {
      if (event.code === 'Space') setSpaceHeld(false);
    };
    window.addEventListener('keydown', down);
    window.addEventListener('keyup', up);
    return () => {
      window.removeEventListener('keydown', down);
      window.removeEventListener('keyup', up);
    };
  }, []);

  const beginPan = useCallback(
    (event: React.PointerEvent<HTMLDivElement>) => {
      if (locked) return;
      if (event.button !== 1 && !spaceHeld) return;
      event.preventDefault();
      panRef.current = {
        startX: event.clientX,
        startY: event.clientY,
        viewX: view.x,
        viewY: view.y,
      };
    },
    [locked, spaceHeld, view.x, view.y],
  );

  useEffect(() => {
    const move = (event: PointerEvent) => {
      const pan = panRef.current;
      if (pan) {
        setView((current) => ({
          ...current,
          x: pan.viewX + (event.clientX - pan.startX),
          y: pan.viewY + (event.clientY - pan.startY),
        }));
        return;
      }
      const drag = dragRef.current;
      const rect = containerRef.current?.getBoundingClientRect();
      if (!drag || !rect) return;
      const x = Math.max(0, Math.round((event.clientX - rect.left - view.x) / view.scale - drag.offsetX));
      const y = Math.max(0, Math.round((event.clientY - rect.top - view.y) / view.scale - drag.offsetY));
      onMoveNode?.(drag.id, x, y);
    };
    const up = () => {
      dragRef.current = null;
      panRef.current = null;
      setDraggingId(null);
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
    return () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
    };
  }, [onMoveNode, view.scale, view.x, view.y]);

  const handleNodeDown = useCallback(
    (event: React.PointerEvent<HTMLButtonElement>, node: CanvasNode) => {
      onSelect?.(node.id);
      if (locked || spaceHeld || event.button === 1) return;
      if (!onMoveNode) return;
      const rect = containerRef.current?.getBoundingClientRect();
      if (!rect) return;
      dragRef.current = {
        id: node.id,
        offsetX: (event.clientX - rect.left - view.x) / view.scale - node.x,
        offsetY: (event.clientY - rect.top - view.y) / view.scale - node.y,
      };
      setDraggingId(node.id);
      event.preventDefault();
    },
    [locked, onMoveNode, onSelect, spaceHeld, view.scale, view.x, view.y],
  );

  const zoomBy = useCallback((direction: 1 | -1) => {
    setView((current) => ({ ...current, scale: stepScale(current.scale, direction) }));
  }, []);

  const fit = useCallback(() => {
    const container = containerRef.current;
    if (!container) return;
    const minX = nodes.reduce((value, node) => Math.min(value, node.x), 0);
    const minY = nodes.reduce((value, node) => Math.min(value, node.y), 0);
    const maxX = nodes.reduce((value, node) => Math.max(value, node.x + NODE_WIDTH), 0);
    const maxY = nodes.reduce((value, node) => Math.max(value, node.y + 64), 0);
    const scale = fitScale(
      { width: maxX - minX + 80, height: maxY - minY + 80 },
      { width: container.clientWidth, height: container.clientHeight },
      24,
    );
    setView({ x: 32 - minX * scale, y: 32 - minY * scale, scale });
  }, [nodes]);

  const wheel = useCallback(
    (event: React.WheelEvent<HTMLDivElement>) => {
      if (locked) return;
      event.preventDefault();
      const rect = containerRef.current?.getBoundingClientRect();
      if (!rect) return;
      const direction = event.deltaY < 0 ? 1 : -1;
      setView((current) => {
        const nextScale = stepScale(current.scale, direction);
        const pointerX = event.clientX - rect.left;
        const pointerY = event.clientY - rect.top;
        const worldX = (pointerX - current.x) / current.scale;
        const worldY = (pointerY - current.y) / current.scale;
        return {
          scale: nextScale,
          x: pointerX - worldX * nextScale,
          y: pointerY - worldY * nextScale,
        };
      });
    },
    [locked],
  );

  const positions = new Map(nodes.map((node) => [node.id, node]));
  const cursorClass = locked ? 'cursor-not-allowed' : spaceHeld ? 'cursor-grab' : 'cursor-default';

  return (
    <div
      ref={containerRef}
      className={`relative h-[520px] overflow-hidden rounded-lg border border-slate-700 bg-slate-900 ${cursorClass}`}
      onPointerDown={beginPan}
      onWheel={wheel}
    >
      <div
        className="absolute left-0 top-0"
        style={{
          width: CANVAS_WIDTH,
          height: CANVAS_HEIGHT,
          transform: `translate(${view.x}px, ${view.y}px) scale(${view.scale})`,
          transformOrigin: '0 0',
        }}
      >
        <svg
          className="pointer-events-none absolute left-0 top-0"
          width={CANVAS_WIDTH}
          height={CANVAS_HEIGHT}
          aria-hidden="true"
        >
          <defs>
            <pattern id="workflow-grid" width="24" height="24" patternUnits="userSpaceOnUse">
              <path d="M 24 0 L 0 0 0 24" fill="none" stroke="#1e293b" strokeWidth="1" />
            </pattern>
            <marker id="workflow-arrow" markerWidth="8" markerHeight="8" refX="6" refY="4" orient="auto">
              <path d="M0,0 L8,4 L0,8 z" fill="#64748b" />
            </marker>
          </defs>
          <rect width={CANVAS_WIDTH} height={CANVAS_HEIGHT} fill="url(#workflow-grid)" />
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
        </svg>
        {nodes.map((node) => (
          <button
            key={node.id}
            type="button"
            className={`absolute touch-none rounded border px-3 py-2 text-left text-xs ${
              selectedId === node.id
                ? 'border-amber-400 bg-amber-500/20 text-amber-100'
                : 'border-slate-600 bg-slate-800 text-slate-200'
            } ${draggingId === node.id ? 'opacity-80' : ''} ${
              locked ? 'cursor-not-allowed' : 'cursor-move'
            }`}
            style={{ left: node.x, top: node.y, width: NODE_WIDTH }}
            onPointerDown={(event) => handleNodeDown(event, node)}
          >
            <span className="block font-mono text-[10px] text-slate-400">{node.kind}</span>
            <span className="block truncate">{node.name || node.id}</span>
          </button>
        ))}
      </div>

      {nodes.length === 0 ? (
        <p className="pointer-events-none absolute left-4 top-4 text-sm text-slate-500">
          画布为空：从下方节点面板添加节点，或新建工作流。
        </p>
      ) : null}

      <div className="absolute bottom-3 right-3 flex items-center gap-1 rounded-lg border border-slate-700 bg-slate-950/90 px-2 py-1 text-xs text-slate-300">
        <button type="button" className="px-1.5" onClick={() => zoomBy(1)} disabled={locked} aria-label="放大">
          +
        </button>
        <span className="w-10 text-center text-[11px] text-slate-400">{Math.round(view.scale * 100)}%</span>
        <button type="button" className="px-1.5" onClick={() => zoomBy(-1)} disabled={locked} aria-label="缩小">
          −
        </button>
        <button type="button" className="px-1.5" onClick={fit} disabled={locked} aria-label="适应窗口">
          适应
        </button>
        <button
          type="button"
          className={`px-1.5 ${locked ? 'text-amber-300' : ''}`}
          onClick={() => setLocked((current) => !current)}
          aria-label="锁定画布"
        >
          {locked ? '已锁定' : '锁定'}
        </button>
        <button
          type="button"
          className="px-1.5"
          onClick={() => setView({ x: 16, y: 16, scale: clampScale(1) })}
          aria-label="复位视图"
        >
          复位
        </button>
      </div>
    </div>
  );
}
