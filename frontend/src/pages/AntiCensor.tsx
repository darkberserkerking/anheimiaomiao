import { useCallback, useEffect, useState } from 'react';

import {
  anticensorApply,
  anticensorDetect,
  anticensorPlan,
  anticensorRollback,
  type AntiCensorDetect,
  type AntiCensorPlan,
} from '../api/bridge';
import { formatBackupTime, summarizePlan } from './antiCensorModel';

const BUTTON =
  'rounded-lg border border-line bg-surface px-3 py-1.5 text-[12.5px] text-[#4a5262] disabled:opacity-40';

/** 国服一键反和谐：只做本地计划/备份/应用/回滚；不内置资源，不猜替换规则。 */
export default function AntiCensor() {
  const [gameDir, setGameDir] = useState('');
  const [battleNetConfig, setBattleNetConfig] = useState('');
  const [launchArgument, setLaunchArgument] = useState('');
  const [overrideArchive, setOverrideArchive] = useState('0');
  const [detect, setDetect] = useState<AntiCensorDetect | null>(null);
  const [plan, setPlan] = useState<AntiCensorPlan | null>(null);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');

  const refreshDetect = useCallback(async () => {
    try {
      const value = await anticensorDetect(gameDir);
      setDetect(value);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [gameDir]);

  useEffect(() => {
    void refreshDetect();
  }, [refreshDetect]);

  const payload = useCallback(
    () => ({
      battleNetConfig: battleNetConfig.trim() || undefined,
      gameDir: gameDir.trim() || undefined,
      launchArgument: launchArgument.trim() || undefined,
      overrideArchive: overrideArchive || undefined,
    }),
    [battleNetConfig, gameDir, launchArgument, overrideArchive],
  );

  const makePlan = useCallback(async () => {
    try {
      const value = await anticensorPlan(payload());
      if (!value.ok) {
        setError(value.error ?? '生成计划失败');
        return;
      }
      setError('');
      setPlan(value.plan);
      setNotice(summarizePlan(value.plan));
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [payload]);

  const apply = useCallback(async () => {
    if (!plan?.ready) {
      setError('计划不可执行：请先检测目标文件/填写参数');
      return;
    }
    if (!window.confirm(`确认写入？会先备份并返回备份 id，可回滚。\n${summarizePlan(plan)}`)) return;
    try {
      const value = await anticensorApply(payload());
      if (!value.ok) {
        setError(value.error ?? '写入失败');
        return;
      }
      setError('');
      setNotice(
        `已应用：备份 ${value.backupId ?? '—'}，写入 ${value.written?.length ?? 0} 项` +
          ((value.skipped?.length ?? 0) > 0 ? `，跳过 ${value.skipped?.length} 项` : ''),
      );
      setPlan(null);
      await refreshDetect();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [payload, plan, refreshDetect]);

  const rollback = useCallback(
    async (backupId: string) => {
      if (!window.confirm(`回滚备份 ${backupId}？会覆盖当前配置。`)) return;
      try {
        const value = await anticensorRollback(backupId);
        if (!value.ok) {
          setError(value.error ?? '回滚失败');
          return;
        }
        setError('');
        setNotice(`已回滚：${value.restored?.length ?? 0} 个文件`);
        await refreshDetect();
      } catch (caught) {
        setError(caught instanceof Error ? caught.message : String(caught));
      }
    },
    [refreshDetect],
  );

  return (
    <section className="mx-auto max-w-4xl space-y-4 p-6">
      <header className="flex flex-wrap items-center gap-2">
        <div>
          <h1 className="text-xl font-semibold text-ink">国服一键反和谐</h1>
          <p className="mt-1 text-[12px] text-sub">
            本地计划 / 备份 / 应用 / 回滚；不内置第三方资源，替换规则未在日志写明 → 启动参数由你填写，
            OverrideArchive 仅改本地配置。
          </p>
        </div>
        <span className="ml-auto rounded bg-[#eef1f6] px-2 py-0.5 text-[11px] text-sub">保守模式</span>
      </header>

      <section className="rounded-xl border border-line bg-surface p-3 shadow-card">
        <h2 className="text-[13px] font-semibold text-ink">写入项</h2>
        <div className="mt-2 space-y-1.5 text-[12px]">
          <div className="flex flex-wrap items-center gap-2 rounded-lg border border-line px-2 py-1.5">
            <span className="text-sub">战网启动参数</span>
            <span className="text-ink">Games.Fenris.AdditionalLaunchArguments</span>
            <span className="ml-auto text-[11px] text-sub">
              {detect?.battleNetConfig
                ? `${detect.battleNetConfig.path}${detect.battleNetConfig.exists ? '（存在）' : '（不存在）'}`
                : '未检测到默认路径'}
            </span>
          </div>
          <div className="flex flex-wrap items-center gap-2 rounded-lg border border-line px-2 py-1.5">
            <span className="text-sub">游戏本地配置</span>
            <span className="text-ink">WTF\Config.wtf · set OverrideArchive</span>
            <span className="ml-auto text-[11px] text-sub">
              {detect?.gameConfig
                ? `${detect.gameConfig.path}${detect.gameConfig.exists ? '（存在）' : '（不存在）'}`
                : '填写游戏目录后检测'}
            </span>
          </div>
        </div>
      </section>

      <section className="rounded-xl border border-line bg-surface p-3 shadow-card">
        <h2 className="text-[13px] font-semibold text-ink">参数</h2>
        <div className="mt-2 space-y-2 text-[12px]">
          <label className="flex flex-wrap items-center gap-2">
            <span className="w-20 text-sub">游戏目录</span>
            <input
              className="flex-1 rounded border border-line bg-surface px-2 py-1"
              value={gameDir}
              onChange={(event) => setGameDir(event.target.value)}
              placeholder="例如 D:\\Diablo IV（用于定位 WTF\\Config.wtf）"
            />
          </label>
          <label className="flex flex-wrap items-center gap-2">
            <span className="w-20 text-sub">战网配置</span>
            <input
              className="flex-1 rounded border border-line bg-surface px-2 py-1"
              value={battleNetConfig}
              onChange={(event) => setBattleNetConfig(event.target.value)}
              placeholder="留空使用默认 %APPDATA%\\Battle.net\\Battle.net.config"
            />
          </label>
          <label className="flex flex-wrap items-center gap-2">
            <span className="w-20 text-sub">启动参数</span>
            <input
              className="flex-1 rounded border border-line bg-surface px-2 py-1"
              value={launchArgument}
              onChange={(event) => setLaunchArgument(event.target.value)}
              placeholder="待确认：原版具体参数未写明，请填写要追加的参数片段（可留空）"
            />
          </label>
          <label className="flex flex-wrap items-center gap-2">
            <span className="w-20 text-sub">OverrideArchive</span>
            <select
              className="rounded border border-line bg-surface px-2 py-1"
              value={overrideArchive}
              onChange={(event) => setOverrideArchive(event.target.value)}
            >
              <option value="0">设为 0（开启）</option>
              <option value="1">设为 1（还原）</option>
              <option value="">不改动</option>
            </select>
          </label>
          <div className="flex flex-wrap items-center gap-2">
            <button type="button" className={BUTTON} onClick={() => void makePlan()}>
              生成计划
            </button>
            <button type="button" className={BUTTON} onClick={() => void apply()} disabled={!plan?.ready}>
              应用（先备份）
            </button>
            <button type="button" className={BUTTON} onClick={() => void refreshDetect()}>
              重新检测
            </button>
            <span className="text-sub">{plan ? summarizePlan(plan) : '—'}</span>
          </div>
        </div>
        {plan && plan.items.length > 0 ? (
          <div className="mt-2 space-y-1 text-[11.5px] text-sub">
            {plan.items.map((item) => (
              <p key={item.target}>
                · {item.note}：{item.path}（{item.exists ? '存在' : '不存在'}，拟写 {item.proposed}）
              </p>
            ))}
            {plan.warnings.map((warning) => (
              <p key={warning} className="text-[#c23b3b]">· 警告：{warning}</p>
            ))}
          </div>
        ) : null}
      </section>

      <section className="rounded-xl border border-line bg-surface p-3 shadow-card">
        <h2 className="text-[13px] font-semibold text-ink">备份 / 回滚</h2>
        <div className="mt-2 space-y-1 text-[12px]">
          {(detect?.backups ?? []).length === 0 ? (
            <p className="text-sub">暂无备份。</p>
          ) : (
            detect?.backups.map((backup) => (
              <div key={backup.id} className="flex flex-wrap items-center gap-2 rounded-lg border border-line px-2 py-1.5">
                <span className="text-sub">{formatBackupTime(backup.atMs)}</span>
                <span className="text-ink">备份 {backup.id}</span>
                <span className="text-sub">{backup.files} 个文件</span>
                <button type="button" className="ml-auto text-[11.5px] text-[#c23b3b]" onClick={() => void rollback(backup.id)}>
                  回滚
                </button>
              </div>
            ))
          )}
        </div>
      </section>

      <p className="text-[11.5px] text-sub">
        · 不复制/分发任何第三方资源；应用前必须确认，且会先备份并可回滚。
        · 反和谐的完整替换规则（资源文件清单/参数值）未在日志给出，属待确认项。
      </p>

      {error ? (
        <p className="rounded-lg border border-[#f3c9c9] bg-[#fdf1f1] p-2 text-[12px] text-[#c23b3b]">{error}</p>
      ) : null}
      {notice && !error ? (
        <p className="rounded-lg border border-[#bfe8d2] bg-[#f1fbf5] p-2 text-[12px] text-[#1f8a57]">{notice}</p>
      ) : null}
    </section>
  );
}
