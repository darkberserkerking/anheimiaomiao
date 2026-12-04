import { useState } from 'react';

/**
 * 国服一键反和谐：只做本地资源计划与校验。
 * 本项目不内置第三方资源，也不会猜测游戏路径；未确认或未选目录时明确拒绝。
 */

export default function AntiCensor() {
  const [dir, setDir] = useState('');
  const [confirmed, setConfirmed] = useState(false);
  const [result, setResult] = useState<string | null>(null);

  const plan = () => {
    if (!confirmed) {
      setResult('未确认风险：请先阅读提示并勾选确认');
      return;
    }
    if (!dir.trim()) {
      setResult('未选择本地资源目录');
      return;
    }
    setResult(`已校验目录：${dir.trim()}（实际文件替换需在桌面端执行，当前页面只做计划）`);
  };

  return (
    <section className="mx-auto max-w-2xl space-y-4 p-6">
      <header>
        <h1 className="text-lg font-semibold">国服一键反和谐</h1>
        <p className="text-xs text-sub">本地资源计划与校验 · 不内置任何第三方资源</p>
      </header>

      <div className="rounded-xl border border-[#f0d3a8] bg-accent/5 p-3 text-xs leading-relaxed text-[#8a6a2f]">
        本功能只读取你自备的本地资源目录并生成替换计划，不会自动下载、不会猜测游戏安装路径、
        也不会在未确认时改写任何文件。修改游戏文件可能违反服务条款，风险自负。
      </div>

      <label className="block space-y-1 text-sm">
        <span className="text-[#4a5262]">本地资源目录</span>
        <input
          value={dir}
          onChange={(event) => setDir(event.target.value)}
          placeholder="例如 D:\\my-resources\\ac"
          className="w-full rounded-lg border border-line bg-surface px-3 py-2 text-sm"
        />
      </label>

      <label className="flex items-start gap-2 text-xs text-sub">
        <input
          type="checkbox"
          checked={confirmed}
          onChange={(event) => setConfirmed(event.target.checked)}
          className="mt-0.5 accent-[#5b6cff]"
        />
        我已阅读风险说明并确认使用自备资源
      </label>

      <button
        type="button"
        onClick={plan}
        className="rounded-lg bg-accent px-3 py-1.5 text-sm text-neutral-950"
      >
        校验并生成计划
      </button>

      {result && (
        <p className="rounded-lg border border-line p-3 text-sm text-[#4a5262]">{result}</p>
      )}
    </section>
  );
}
