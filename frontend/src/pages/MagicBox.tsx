import { useState } from 'react';

import LuaEditor, { type LuaEnv } from '../components/LuaEditor';

interface ExampleScript {
  id: string;
  name: string;
  source: string;
}

const EXAMPLES: ExampleScript[] = [
  {
    id: 'discard-junk',
    name: '一键丢弃杂物',
    source: [
      '-- 扫描背包并丢弃 junk 分类物品',
      'local grid = vision.read_slot_grid(40, 120, 520, 620, 1500)',
      'for _, cell in ipairs(grid.cells) do',
      '  if cell then',
      '    local info = item.classify(cell.text)',
      '    if info and info.category == "junk" then',
      '      mouse.click(cell.x, cell.y, "left")',
      '      keyboard.tap("Delete")',
      '    end',
      '  end',
      'end',
      'notify.send("丢弃完成")',
    ].join('\n'),
  },
  {
    id: 'stash-and-sell',
    name: '入库并出手',
    source: [
      '-- 打开仓库后，把可出手装备移入仓库',
      'local panel = vision.find_text(0, 0, 1280, 800, "仓库", 1200)',
      'if panel then',
      '  notify.send("仓库已打开")',
      '  mouse.click(panel.x, panel.y, "left")',
      'else',
      '  notify.send("未找到仓库面板")',
      'end',
    ].join('\n'),
  },
];

/** 魔盒页面：脚本选择与本地预检，不包含任何网络请求。 */
export default function MagicBox() {
  const [selected, setSelected] = useState<ExampleScript>(EXAMPLES[0]);
  const [env, setEnv] = useState<LuaEnv>('magic-box');
  const [lastSummary, setLastSummary] = useState('尚未运行');

  return (
    <main className="min-h-screen bg-slate-950 p-6 text-slate-100">
      <header className="mb-5">
        <h1 className="text-xl font-semibold">暗黑喵喵 · 魔盒</h1>
        <p className="mt-1 text-sm text-slate-400">脚本只在本机编辑与预检，能力白名单按运行环境隔离。</p>
      </header>
      <div className="grid gap-4 lg:grid-cols-[260px_1fr]">
        <aside className="rounded-lg border border-slate-700 bg-slate-900 p-3">
          <h2 className="mb-2 text-sm font-medium text-slate-300">示例脚本</h2>
          <ul className="space-y-2">
            {EXAMPLES.map((example) => (
              <li key={example.id}>
                <button
                  type="button"
                  className={`w-full rounded px-3 py-2 text-left text-sm ${
                    selected.id === example.id
                      ? 'bg-amber-500 text-slate-950'
                      : 'bg-slate-800 text-slate-200'
                  }`}
                  onClick={() => setSelected(example)}
                >
                  {example.name}
                </button>
              </li>
            ))}
          </ul>
          <p className="mt-4 text-xs text-slate-500">最近一次结果：{lastSummary}</p>
        </aside>
        <LuaEditor
          key={selected.id}
          initialEnv={env}
          initialSource={selected.source}
          onRun={(nextEnv, _source, summary) => {
            setEnv(nextEnv);
            setLastSummary(summary);
          }}
        />
      </div>
    </main>
  );
}
