import { useMemo, useState } from 'react';

/**
 * AI 助手页：默认本地规则引擎，BYOK 默认关闭且需显式开启。
 * 页面不发起任何网络请求，所有判定都在本地完成。
 */

const MODES = [
  { id: 'local-rules', label: '本地规则（默认）', network: false },
  { id: 'byok', label: '自带模型（需手动开启）', network: true },
] as const;

const SAMPLE_CHOICES = ['保留', '出售', '丢弃'];

function judgeLocally(text: string): { choice: string; confidence: number } {
  const rules: Array<[string, string, number]> = [
    ['双暴', '保留', 3],
    ['攻速', '出售', 2],
    ['杂物', '丢弃', 4],
  ];
  const hits = rules.filter(([keyword]) => text.includes(keyword));
  if (hits.length === 0) return { choice: '丢弃', confidence: 0 };
  const best = hits.reduce((left, right) => (right[2] > left[2] ? right : left));
  return { choice: best[1], confidence: 1 };
}

export default function AIAssistant() {
  const [mode, setMode] = useState<string>('local-rules');
  const [text, setText] = useState('双暴 暴击伤害');
  const result = useMemo(() => judgeLocally(text), [text]);
  const active = MODES.find((item) => item.id === mode) ?? MODES[0];

  return (
    <section className="mx-auto max-w-3xl space-y-4 p-6">
      <header className="space-y-1">
        <h1 className="text-xl font-semibold">AI 助手</h1>
        <p className="text-sm text-sub">
          当前模式：{active.label}；{active.network ? '需要你自行提供模型与密钥' : '完全离线，不联网'}
        </p>
      </header>

      <div className="flex gap-2">
        {MODES.map((item) => (
          <button
            key={item.id}
            type="button"
            onClick={() => setMode(item.id)}
            className={`rounded-lg border px-3 py-1.5 text-sm ${
              mode === item.id ? 'border-amber-400 text-[#e8963a]' : 'border-line text-[#4a5262]'
            }`}
          >
            {item.label}
          </button>
        ))}
      </div>

      <label className="block space-y-1">
        <span className="text-sm text-[#4a5262]">待判定文本</span>
        <textarea
          value={text}
          onChange={(event) => setText(event.target.value)}
          rows={3}
          className="w-full rounded-lg border border-line bg-surface p-3 text-sm"
        />
      </label>

      <div className="rounded-lg border border-line p-3 text-sm">
        <p>
          判定结果：<strong className="text-[#e8963a]">{result.choice}</strong>
          （置信度 {result.confidence.toFixed(2)}）
        </p>
        <p className="mt-1 text-sub">候选：{SAMPLE_CHOICES.join(' / ')}</p>
      </div>

      <p className="text-xs text-sub">
        提示：本地规则引擎按关键词权重打分；未命中时使用默认选项并标记低置信度。
      </p>
    </section>
  );
}
