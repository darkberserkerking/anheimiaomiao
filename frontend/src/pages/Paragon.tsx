import { useCallback, useEffect, useMemo, useState } from 'react';

import {
  paragonAutoCalibrate,
  paragonBoards,
  paragonCalibrationGet,
  paragonCalibrationSave,
  paragonDetect,
  paragonPlan,
  paragonRun,
  paragonStatus,
  paragonStop,
  type ParagonBoardDef,
  type ParagonPlan,
  type ParagonStatus,
} from '../api/bridge';
import { formatParagonProgress, nodeColor, planSummary } from './paragonModel';

const BUTTON =
  'rounded-lg border border-line bg-surface px-3 py-1.5 text-[12.5px] text-[#4a5262] disabled:opacity-40';

/** 自动巅峰盘：盘面数据 + 预算规划 + 演练执行（识别/校准/真实点盘待接入）。 */
export default function Paragon() {
  const [boards, setBoards] = useState<ParagonBoardDef[]>([]);
  const [boardId, setBoardId] = useState('');
  const [budget, setBudget] = useState(20);
  const [spent, setSpent] = useState(0);
  const [clickMode, setClickMode] = useState<'ctrl-line' | 'single'>('ctrl-line');
  const [plan, setPlan] = useState<ParagonPlan | null>(null);
  const [status, setStatus] = useState<ParagonStatus | null>(null);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');
  const [calX, setCalX] = useState(200);
  const [calY, setCalY] = useState(150);
  const [calScale, setCalScale] = useState(1);
  const [brightness, setBrightness] = useState(130);
  const [autoCalBusy, setAutoCalBusy] = useState(false);
  const [showTutorial, setShowTutorial] = useState<boolean>(() => {
    try {
      return localStorage.getItem('anhei.paragon.tutorial') !== '1';
    } catch {
      return true;
    }
  });
  const [litNodes, setLitNodes] = useState<Set<string>>(new Set());
  const [detectNotice, setDetectNotice] = useState('');

  const board = useMemo(() => boards.find((item) => item.id === boardId) ?? null, [boardId, boards]);

  useEffect(() => {
    void paragonBoards()
      .then((value) => {
        setBoards(value.boards ?? []);
        if (value.boards?.length) setBoardId(value.boards[0].id);
      })
      .catch((caught) => setError(caught instanceof Error ? caught.message : String(caught)));
  }, []);

  useEffect(() => {
    if (!boardId) return;
    void paragonCalibrationGet()
      .then((value) => {
        const entry = (value.calibrations ?? []).find((item) => item.boardId === boardId);
        if (entry) {
          setCalX(entry.screen.x);
          setCalY(entry.screen.y);
          setCalScale(entry.screen.scale);
          setDetectNotice(`已有校准：屏幕锚点 ${entry.screen.x},${entry.screen.y} · 缩放 ${entry.screen.scale}`);
        } else {
          setDetectNotice('该盘面尚未校准（识别/真实点盘前请先保存屏幕锚点）');
        }
      })
      .catch(() => undefined);
  }, [boardId]);

  useEffect(() => {
    const timer = window.setInterval(() => {
      void paragonStatus()
        .then((value) => setStatus(value))
        .catch(() => undefined);
    }, 900);
    return () => window.clearInterval(timer);
  }, []);

  const refreshPlan = useCallback(async () => {
    if (!boardId) return;
    try {
      const value = await paragonPlan({ boardId, spent, budget, clickMode });
      if (!value.ok || !value.plan) {
        setError(value.error ?? '规划失败');
        return;
      }
      setError('');
      setPlan(value.plan);
      setNotice(planSummary(value.plan));
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [boardId, budget, clickMode, spent]);

  useEffect(() => {
    if (boardId) void refreshPlan();
  }, [boardId, refreshPlan]);

  const run = useCallback(async () => {
    if (!boardId) return;
    try {
      const value = await paragonRun({ boardId, spent, budget, clickMode, dryRun: true });
      if (!value.ok) {
        setError(value.error ?? '启动失败');
        return;
      }
      setError('');
      setNotice(`开始演练：${value.total ?? 0} 个节点，花费 ${value.totalCost ?? 0}`);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [boardId, budget, clickMode, spent]);

  const stop = useCallback(async () => {
    try {
      await paragonStop();
      setNotice('已请求停止自动点盘');
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, []);

  const saveCalibration = useCallback(async () => {
    if (!boardId) return;
    try {
      const value = await paragonCalibrationSave({
        boardId,
        screen: { x: calX, y: calY, scale: calScale },
      });
      if (!value.ok) {
        setError(value.error ?? '保存校准失败');
        return;
      }
      setError('');
      setDetectNotice(`已保存校准：${calX},${calY} · 缩放 ${calScale}`);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [boardId, calScale, calX, calY]);

  const detectBoard = useCallback(async () => {
    if (!boardId) return;
    try {
      const value = await paragonDetect({ boardId, brightnessThreshold: brightness });
      if (!value.ok) {
        setError(value.error ?? '识别失败');
        return;
      }
      setError('');
      const lit = new Set((value.nodes ?? []).filter((node) => node.lit).map((node) => node.nodeId));
      setLitNodes(lit);
      setDetectNotice(`识别到 ${value.litCount ?? 0} 个已点亮节点（阈值 ${brightness}）`);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [boardId, brightness]);

  const autoCalibrate = useCallback(async () => {
    if (!boardId) return;
    setAutoCalBusy(true);
    try {
      const value = await paragonAutoCalibrate({ boardId, brightnessThreshold: brightness });
      if (!value.ok || !value.screen) {
        setError(value.error ?? '自动校准失败');
        return;
      }
      setError('');
      setCalX(Math.round(value.screen.x * 10) / 10);
      setCalY(Math.round(value.screen.y * 10) / 10);
      setCalScale(Math.round(value.screen.scale * 1000) / 1000);
      setDetectNotice(
        `自动校准：锚点 ${value.screen.x.toFixed(1)},${value.screen.y.toFixed(1)} · 缩放 ${value.screen.scale.toFixed(3)}`,
      );
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setAutoCalBusy(false);
    }
  }, [boardId, brightness]);

  const planned = useMemo(
    () => new Map((plan?.steps ?? []).map((step, index) => [step.nodeId, index + 1])),
    [plan?.steps],
  );

  const dismissTutorial = useCallback(() => {
    setShowTutorial(false);
    try {
      localStorage.setItem('anhei.paragon.tutorial', '1');
    } catch {
      // 隐私模式下忽略
    }
  }, []);

  const view = useMemo(() => {
    const nodes = board?.nodes ?? [];
    const width = Math.max(360, ...nodes.map((node) => node.x + 80));
    const height = Math.max(280, ...nodes.map((node) => node.y + 80));
    return { width, height };
  }, [board?.nodes]);

  const running = status?.running ?? false;

  return (
    <section className="mx-auto max-w-6xl space-y-4 p-6">
      <header className="flex flex-wrap items-center gap-2">
        <div>
          <h1 className="text-xl font-semibold text-ink">自动巅峰盘</h1>
          <p className="mt-1 text-[12px] text-sub">
            本地示例盘面 + 预算规划 + 演练点盘；盘框识别/校准与真实点盘待接入。
          </p>
        </div>
        <span
          className={`ml-auto rounded px-2 py-0.5 text-[11px] ${
            running ? 'bg-[#e8f7ef] text-[#1f8a57]' : 'bg-[#eef1f6] text-sub'
          }`}
        >
          {running ? '演练中' : status?.done ? '已完成' : '待运行'}
        </span>
        <button type="button" className={BUTTON} onClick={() => setShowTutorial(true)}>
          新手教程
        </button>
      </header>

      <div className="flex flex-wrap items-center gap-2 rounded-xl border border-line bg-surface px-3 py-2 text-[12px]">
        <span className="text-sub">盘面</span>
        <select
          className="rounded border border-line bg-surface px-2 py-1"
          value={boardId}
          onChange={(event) => setBoardId(event.target.value)}
          disabled={running}
        >
          {boards.map((item) => (
            <option key={item.id} value={item.id}>
              {item.name}（{item.nodes.length} 节点）
            </option>
          ))}
        </select>
        <span className="text-sub">预算</span>
        <input
          type="number"
          min={0}
          max={500}
          className="w-20 rounded border border-line bg-surface px-2 py-1"
          value={budget}
          onChange={(event) => setBudget(Number(event.target.value))}
          disabled={running}
        />
        <span className="text-sub">已用</span>
        <input
          type="number"
          min={0}
          max={500}
          className="w-20 rounded border border-line bg-surface px-2 py-1"
          value={spent}
          onChange={(event) => setSpent(Number(event.target.value))}
          disabled={running}
        />
        <select
          className="rounded border border-line bg-surface px-2 py-1"
          value={clickMode}
          onChange={(event) => setClickMode(event.target.value as 'ctrl-line' | 'single')}
          disabled={running}
        >
          <option value="ctrl-line">Ctrl 连点</option>
          <option value="single">单点稳定</option>
        </select>
        <button type="button" className={BUTTON} onClick={() => void refreshPlan()} disabled={running}>
          规划
        </button>
        <button type="button" className={BUTTON} onClick={() => void run()} disabled={running || !plan}>
          开始自动构筑（演练）
        </button>
        <button type="button" className={BUTTON} onClick={() => void stop()} disabled={!running}>
          停止
        </button>
        <span className="text-sub">{notice}</span>
      </div>

      <div className="grid gap-4 lg:grid-cols-[1fr_320px]">
        <div className="rounded-xl border border-line bg-surface p-3">
          <svg
            className="w-full rounded-lg border border-line bg-[#f7f8fa]"
            viewBox={`0 0 ${view.width} ${view.height}`}
            role="img"
            aria-label="巅峰盘面"
          >
            {(board?.connections ?? []).map((pair, index) => {
              if (pair.length < 2) return null;
              const from = board?.nodes.find((node) => node.id === pair[0]);
              const to = board?.nodes.find((node) => node.id === pair[1]);
              if (!from || !to) return null;
              return (
                <line
                  key={`${pair[0]}-${pair[1]}-${index}`}
                  x1={from.x + 14}
                  y1={from.y + 14}
                  x2={to.x + 14}
                  y2={to.y + 14}
                  stroke="#d6dae6"
                  strokeWidth="2"
                />
              );
            })}
            {(board?.nodes ?? []).map((node) => {
              const order = planned.get(node.id);
              return (
                <g key={node.id}>
                  <circle
                    cx={node.x + 14}
                    cy={node.y + 14}
                    r={11}
                    fill={litNodes.has(node.id) ? '#1F8A57' : nodeColor(node.kind, order !== undefined)}
                    stroke={order !== undefined ? '#1F2329' : '#c9d2e3'}
                  />
                  {order !== undefined ? (
                    <text x={node.x + 14} y={node.y + 18} textAnchor="middle" fontSize="10" fill="#fff">
                      {order}
                    </text>
                  ) : null}
                  <title>{`${node.name}（深度 ${node.depth} · 花费 ${node.cost}）`}</title>
                </g>
              );
            })}
          </svg>
          <p className="mt-2 text-[11.5px] text-sub">
            蓝=已规划顺序 · 绿=起始 · 紫=雕文槽 · 灰=未规划；盘面为原创示例数据。
          </p>
          <p className="mt-1 text-[11.5px] text-sub">{board?.note}</p>
        </div>

        <aside className="space-y-3">
          <section className="rounded-xl border border-line bg-surface p-3">
            <h2 className="text-[13px] font-semibold text-ink">规划结果</h2>
            <p className="mt-1 text-[11.5px] text-sub">
              {plan ? planSummary(plan) : '—'}
            </p>
            <div className="mt-2 max-h-56 space-y-1 overflow-auto text-[12px]">
              {(plan?.steps ?? []).map((step, index) => (
                <div key={step.nodeId} className="flex items-center gap-2 rounded border border-line px-2 py-1">
                  <span className="w-5 text-sub">{index + 1}</span>
                  <span className="text-ink">{step.name}</span>
                  <span className="ml-auto text-[11px] text-sub">花费 {step.cost}</span>
                </div>
              ))}
            </div>
            <p className="mt-2 text-[11.5px] text-sub">
              执行：{status ? formatParagonProgress(status) : '—'}
              {status?.error ? ` · 错误：${status.error}` : ''}
            </p>
          </section>

          <section className="rounded-xl border border-line bg-surface p-3">
            <h2 className="text-[13px] font-semibold text-ink">校准与点亮识别</h2>
            <div className="mt-2 flex flex-wrap items-center gap-1.5 text-[12px]">
              <span className="text-sub">屏幕 x/y/缩放</span>
              <input
                type="number"
                className="w-16 rounded border border-line bg-surface px-1.5 py-0.5"
                value={calX}
                onChange={(event) => setCalX(Number(event.target.value) || 0)}
                disabled={running}
              />
              <input
                type="number"
                className="w-16 rounded border border-line bg-surface px-1.5 py-0.5"
                value={calY}
                onChange={(event) => setCalY(Number(event.target.value) || 0)}
                disabled={running}
              />
              <input
                type="number"
                step="0.1"
                className="w-16 rounded border border-line bg-surface px-1.5 py-0.5"
                value={calScale}
                onChange={(event) => setCalScale(Number(event.target.value) || 1)}
                disabled={running}
              />
              <button type="button" className={BUTTON} onClick={() => void saveCalibration()}>
                保存校准
              </button>
              <button type="button" className={BUTTON} onClick={() => void autoCalibrate()} disabled={autoCalBusy}>
                {autoCalBusy ? '校准中…' : '自动校准盘框'}
              </button>
            </div>
            <div className="mt-2 flex flex-wrap items-center gap-1.5 text-[12px]">
              <span className="text-sub">亮度阈值</span>
              <input
                type="number"
                min={0}
                max={255}
                className="w-16 rounded border border-line bg-surface px-1.5 py-0.5"
                value={brightness}
                onChange={(event) => setBrightness(Number(event.target.value) || 0)}
              />
              <button type="button" className={BUTTON} onClick={() => void detectBoard()}>
                识别点亮节点
              </button>
            </div>
            <p className="mt-2 text-[11.5px] text-sub">{detectNotice || '—'}</p>
            <p className="mt-1 text-[11.5px] text-sub">
              识别按节点期望位置取窗口亮度/饱和度；真实点盘会优先使用已保存校准。
              点盘运行时会在游戏内显示 HUD 状态卡（当前节点/进度），并让出工作流状态卡。
            </p>
          </section>

          <section className="rounded-xl border border-line bg-surface p-3 text-[11.5px] text-sub">
            <h2 className="text-[13px] font-semibold text-ink">使用要点</h2>
            <ul className="mt-2 space-y-1">
              <li>· 游戏内巅峰盘全屏展开后缩到最小，盘面居中完整露出（识别前提）。</li>
              <li>· 先导入构筑并选盘，再规划/演练；卡住先停再重开。</li>
              <li>· 节点模式可选 Ctrl 连点 / 单点稳定；点击速度/校准待接入。</li>
              <li>· HUD 小窗、后台输入、精确节点识别、D2Core 导入为后续打磨项。</li>
            </ul>
          </section>
        </aside>
      </div>

      {showTutorial ? (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/30 p-4">
          <div className="w-full max-w-md rounded-xl border border-line bg-surface p-4 shadow-card">
            <h2 className="text-[15px] font-semibold text-ink">自动巅峰盘 · 新手教程</h2>
            <ul className="mt-2 space-y-1.5 text-[12px] text-sub">
              <li>· 前提：游戏内巅峰盘全屏展开后缩到最小，盘面居中完整露出。</li>
              <li>· 步骤一：选择盘面 → 校准（或自动校准盘框）→ 识别已点亮节点。</li>
              <li>· 步骤二：设置预算/已用与点击模式 → 先演练 → 确认无误后再真实点盘。</li>
              <li>· 排障：卡住先停止再重新开始；识别失败可调整区域/亮度阈值/校准锚点。</li>
              <li>· 本地版无会员计算；HUD 状态卡在点盘时显示，结束自动隐藏。</li>
            </ul>
            <div className="mt-3 flex justify-end gap-2">
              <button type="button" className={BUTTON} onClick={() => setShowTutorial(false)}>
                关闭
              </button>
              <button type="button" className={BUTTON} onClick={dismissTutorial}>
                知道了，不再显示
              </button>
            </div>
          </div>
        </div>
      ) : null}

      {error ? (
        <p className="rounded-lg border border-[#f3c9c9] bg-[#fdf1f1] p-2 text-[12px] text-[#c23b3b]">{error}</p>
      ) : null}
    </section>
  );
}
