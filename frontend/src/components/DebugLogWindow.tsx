interface DebugLogWindowProps {
  lines: string[];
  onClear?: () => void;
}

/** 本地调试日志窗口：只展示内存中的文本。 */
export default function DebugLogWindow({ lines, onClear }: DebugLogWindowProps) {
  return (
    <section className="rounded-lg border border-slate-700 bg-slate-900 p-3 text-slate-200">
      <header className="mb-2 flex items-center justify-between">
        <h2 className="text-sm font-semibold">调试日志</h2>
        <button
          type="button"
          className="rounded border border-slate-600 px-2 py-1 text-xs text-slate-300"
          onClick={onClear}
        >
          清空
        </button>
      </header>
      <pre className="h-40 overflow-auto whitespace-pre-wrap rounded bg-slate-950 p-2 font-mono text-xs text-emerald-200">
        {lines.length > 0 ? lines.join('\n') : '暂无日志'}
      </pre>
    </section>
  );
}
