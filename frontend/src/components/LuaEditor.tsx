import { useMemo, useState } from 'react';

export type LuaEnv = 'magic-box' | 'workflow' | 'scheduled';

interface LuaEditorProps {
  initialEnv?: LuaEnv;
  initialSource?: string;
  onRun?: (env: LuaEnv, source: string, summary: string) => void;
}

const ENV_LABELS: Record<LuaEnv, string> = {
  'magic-box': '魔盒脚本',
  workflow: '工作流节点',
  scheduled: '定时任务',
};

function localCheck(env: LuaEnv, source: string): string {
  if (env === 'scheduled') {
    return '任务脚本不允许调用能力：定时任务环境只执行内置动作。';
  }
  if (env === 'workflow' && source.includes('status.publish')) {
    return '仅在魔盒脚本运行环境可用';
  }
  const calls = source
    .split('\n')
    .map((line) => line.trim())
    .filter((line) => line.length > 0 && !line.startsWith('--')).length;
  return `本地预检通过：${calls} 条语句，未发起任何请求。`;
}

/** 纯本地 Lua 编辑器：只做文本编辑与本地预检，不访问网络。 */
export default function LuaEditor({
  initialEnv = 'magic-box',
  initialSource = '-- 在这里编写本地脚本\nnotify.send("开始")\n',
  onRun,
}: LuaEditorProps) {
  const [env, setEnv] = useState<LuaEnv>(initialEnv);
  const [source, setSource] = useState(initialSource);
  const [message, setMessage] = useState('');

  const lineCount = useMemo(() => source.split('\n').length, [source]);

  const run = () => {
    const summary = localCheck(env, source);
    setMessage(summary);
    onRun?.(env, source, summary);
  };

  return (
    <section className="rounded-lg border border-slate-700 bg-slate-900 p-4 text-slate-100">
      <header className="mb-3 flex items-center justify-between gap-3">
        <h2 className="text-base font-semibold">本地脚本编辑器</h2>
        <select
          aria-label="运行环境"
          className="rounded border border-slate-600 bg-slate-800 px-2 py-1 text-sm"
          value={env}
          onChange={(event) => setEnv(event.target.value as LuaEnv)}
        >
          {(Object.keys(ENV_LABELS) as LuaEnv[]).map((key) => (
            <option key={key} value={key}>
              {ENV_LABELS[key]}
            </option>
          ))}
        </select>
      </header>
      <textarea
        aria-label="脚本内容"
        className="h-64 w-full resize-y rounded border border-slate-600 bg-slate-950 p-3 font-mono text-sm text-emerald-100"
        spellCheck={false}
        value={source}
        onChange={(event) => setSource(event.target.value)}
      />
      <footer className="mt-3 flex items-center justify-between gap-3 text-xs text-slate-400">
        <span>{lineCount} 行 · 仅本地执行</span>
        <button
          type="button"
          className="rounded bg-amber-500 px-3 py-1 font-medium text-slate-950"
          onClick={run}
        >
          本地预检
        </button>
      </footer>
      {message ? <p className="mt-3 text-sm text-amber-200">{message}</p> : null}
    </section>
  );
}
