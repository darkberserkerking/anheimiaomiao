import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import DebugLogWindow from '../components/DebugLogWindow';
import WorkflowCanvas, { type CanvasEdge } from '../components/WorkflowCanvas';
import {
  workflowDelete,
  workflowDryRun,
  workflowGet,
  workflowList,
  workflowRun,
  workflowSave,
  workflowStatus,
  workflowStop,
  workflowValidate,
  type WorkflowIR,
  type WorkflowRunStatus,
  type WorkflowSummary,
} from '../api/bridge';
import {
  connectionError,
  defaultConfig,
  exportFileName,
  exportJson,
  fromWorkflowIR,
  layoutNodes,
  KIND_LABELS,
  KIND_OPTIONS,
  nextPosition,
  toWorkflowIR,
  uniqueNodeId,
  type EditorNode,
} from './workflowModel';

const BUTTON =
  'rounded border border-slate-600 bg-slate-800 px-3 py-1 text-xs text-slate-200 hover:border-slate-400 disabled:opacity-50';

/** 工作流编辑器：画布编辑 + 桥端保存/校验/演练/运行/停止/状态。 */
export default function WorkflowEditor() {
  const [summaries, setSummaries] = useState<WorkflowSummary[]>([]);
  const [currentName, setCurrentName] = useState('');
  const [title, setTitle] = useState('本地工作流');
  const [nodes, setNodes] = useState<EditorNode[]>([]);
  const [edges, setEdges] = useState<CanvasEdge[]>([]);
  const [selectedId, setSelectedId] = useState('');
  const [logs, setLogs] = useState<string[]>([]);
  const [status, setStatus] = useState<WorkflowRunStatus | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [configText, setConfigText] = useState('{}');
  const [newKind, setNewKind] = useState('timer');
  const [connectFrom, setConnectFrom] = useState('');
  const [connectTo, setConnectTo] = useState('');
  const [enabled, setEnabled] = useState(false);
  const historyRef = useRef<Array<{ nodes: EditorNode[]; edges: CanvasEdge[] }>>([]);
  const historyIndexRef = useRef(-1);
  const restoringRef = useRef(false);
  const [historyTick, setHistoryTick] = useState(0);
  const importRef = useRef<HTMLInputElement | null>(null);

  const selected = useMemo(
    () => nodes.find((node) => node.id === selectedId) ?? null,
    [nodes, selectedId],
  );

  const log = useCallback((line: string) => {
    setLogs((current) => [...current.slice(-199), line]);
  }, []);

  useEffect(() => {
    if (restoringRef.current) {
      restoringRef.current = false;
      return;
    }
    const stack = historyRef.current.slice(0, historyIndexRef.current + 1);
    stack.push({ nodes, edges });
    if (stack.length > 100) stack.shift();
    historyRef.current = stack;
    historyIndexRef.current = stack.length - 1;
    setHistoryTick((value) => value + 1);
  }, [nodes, edges]);

  const canUndo = historyIndexRef.current > 0 && historyTick >= 0;
  const canRedo = historyIndexRef.current >= 0 && historyIndexRef.current < historyRef.current.length - 1;

  const undo = useCallback(() => {
    if (historyIndexRef.current <= 0) return;
    historyIndexRef.current -= 1;
    const snapshot = historyRef.current[historyIndexRef.current];
    restoringRef.current = true;
    setNodes(snapshot.nodes);
    setEdges(snapshot.edges);
    setHistoryTick((value) => value + 1);
    log('撤销');
  }, [log]);

  const redo = useCallback(() => {
    if (historyIndexRef.current >= historyRef.current.length - 1) return;
    historyIndexRef.current += 1;
    const snapshot = historyRef.current[historyIndexRef.current];
    restoringRef.current = true;
    setNodes(snapshot.nodes);
    setEdges(snapshot.edges);
    setHistoryTick((value) => value + 1);
    log('重做');
  }, [log]);

  const arrange = useCallback(() => {
    setNodes((current) => layoutNodes(current));
    log('已自动整理节点布局');
  }, [log]);

  const refreshList = useCallback(async () => {
    try {
      const result = await workflowList();
      setSummaries(result.workflows ?? []);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, []);

  useEffect(() => {
    void refreshList();
  }, [refreshList]);

  useEffect(() => {
    const timer = window.setInterval(() => {
      void workflowStatus()
        .then((value) => setStatus(value))
        .catch(() => undefined);
    }, 1200);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    if (selected) {
      setConfigText(JSON.stringify(selected.config ?? {}, null, 2));
    }
  }, [selected]);

  const toIR = useCallback(
    (name: string): WorkflowIR => toWorkflowIR(nodes, edges, name),
    [edges, nodes],
  );

  const exportWorkflow = useCallback(() => {
    try {
      const ir = toWorkflowIR(nodes, edges, title || currentName || 'workflow');
      const blob = new Blob([exportJson(ir)], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const link = document.createElement('a');
      link.href = url;
      link.download = exportFileName(title || currentName || 'workflow');
      link.click();
      URL.revokeObjectURL(url);
      log(`已导出工作流 JSON：${ir.name}`);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [currentName, edges, log, nodes, title]);

  const applyWorkflow = useCallback((name: string, workflow: WorkflowIR) => {
    setCurrentName(name);
    setTitle(workflow.name || name);
    const parsed = fromWorkflowIR(workflow);
    setNodes(parsed.nodes);
    setEdges(parsed.edges);
    setSelectedId(workflow.nodes?.[0]?.id ?? '');
    setError('');
  }, []);

  const loadWorkflow = useCallback(
    async (name: string) => {
      if (!name) return;
      setBusy(true);
      try {
        const result = await workflowGet(name);
        if (!result.ok) {
          setError(result.error ?? '读取工作流失败');
          return;
        }
        applyWorkflow(name, result.workflow);
        log(`已加载工作流：${name}`);
      } catch (caught) {
        setError(caught instanceof Error ? caught.message : String(caught));
      } finally {
        setBusy(false);
      }
    },
    [applyWorkflow, log],
  );

  const newWorkflow = useCallback(() => {
    const raw = window.prompt('新工作流名称（字母/数字/下划线/短横线）', '我的工作流');
    if (!raw) return;
    const name = raw.trim().replace(/[^A-Za-z0-9_-]/g, '-');
    if (!name) return;
    setCurrentName('');
    setTitle(name);
    setNodes([]);
    setEdges([]);
    setSelectedId('');
    log(`新建工作流草稿：${name}（保存后写入 data/workflows）`);
  }, [log]);

  const saveWorkflow = useCallback(async () => {
    if (busy) return;
    let name = currentName;
    if (!name) {
      const raw = window.prompt('保存名称（字母/数字/下划线/短横线）', title || 'workflow');
      if (!raw) return;
      name = raw.trim().replace(/[^A-Za-z0-9_-]/g, '-');
      if (!name) return;
    }
    setBusy(true);
    try {
      const result = await workflowSave(name, toIR(title || name));
      if (!result.ok) {
        setError(result.error ?? '保存失败');
        return;
      }
      setCurrentName(name);
      setError('');
      log(`已保存：${result.path ?? name}`);
      await refreshList();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setBusy(false);
    }
  }, [busy, currentName, log, refreshList, title, toIR]);

  const removeWorkflow = useCallback(async () => {
    if (!currentName) {
      setError('当前是未保存草稿，无需删除');
      return;
    }
    if (!window.confirm(`删除工作流 ${currentName}？`)) return;
    try {
      const result = await workflowDelete(currentName);
      log(result.deleted ? `已删除：${currentName}` : `未找到：${currentName}`);
      setCurrentName('');
      setNodes([]);
      setEdges([]);
      setSelectedId('');
      await refreshList();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [currentName, log, refreshList]);

  const addNode = useCallback(() => {
    const id = uniqueNodeId(nodes, newKind);
    const position = nextPosition(nodes.length);
    setNodes((current) => [
      ...current,
      {
        id,
        kind: newKind,
        name: KIND_LABELS.get(newKind) ?? newKind,
        config: defaultConfig(newKind),
        x: position.x,
        y: position.y,
      },
    ]);
    setSelectedId(id);
    log(`添加节点：${id}（${newKind}）`);
  }, [log, newKind, nodes]);

  const deleteNode = useCallback(() => {
    if (!selected) return;
    setNodes((current) => current.filter((node) => node.id !== selected.id));
    setEdges((current) => current.filter((edge) => edge.from !== selected.id && edge.to !== selected.id));
    setSelectedId('');
    log(`删除节点：${selected.id}`);
  }, [log, selected]);

  const moveNode = useCallback((id: string, x: number, y: number) => {
    setNodes((current) =>
      current.map((node) => (node.id === id ? { ...node, x, y } : node)),
    );
  }, []);

  const addEdge = useCallback(() => {
    const problem = connectionError(edges, connectFrom, connectTo);
    if (problem) {
      setError(problem);
      return;
    }
    setEdges((current) => [...current, { from: connectFrom, to: connectTo }]);
    setError('');
    log(`连线：${connectFrom} → ${connectTo}`);
  }, [connectFrom, connectTo, edges, log]);

  const applyConfig = useCallback(() => {
    if (!selected) return;
    try {
      const parsed: unknown = JSON.parse(configText);
      if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
        setError('配置必须是 JSON 对象');
        return;
      }
      setNodes((current) =>
        current.map((node) =>
          node.id === selected.id
            ? { ...node, config: parsed as Record<string, unknown> }
            : node,
        ),
      );
      setError('');
      log(`更新节点配置：${selected.id}`);
    } catch (caught) {
      setError(`配置 JSON 解析失败：${caught instanceof Error ? caught.message : String(caught)}`);
    }
  }, [configText, log, selected]);

  const validateNow = useCallback(async () => {
    try {
      const result = await workflowValidate(toIR(title || 'workflow'));
      if (result.ok) {
        log(`校验通过：${result.nodes ?? 0} 节点 / ${result.edges ?? 0} 连线`);
        setError('');
      } else {
        setError(result.error ?? '校验失败');
      }
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [log, title, toIR]);

  const dryRunNow = useCallback(async () => {
    try {
      const payload = currentName
        ? { name: currentName }
        : { workflow: toIR(title || 'workflow') };
      const result = await workflowDryRun(payload);
      if (!result.ok || !result.report) {
        setError(result.error ?? '演练失败');
        return;
      }
      const planned = result.report.dryRun?.planned.join(' → ') ?? '';
      const unreachable = result.report.dryRun?.unreachable ?? [];
      log(`演练：计划 ${planned || '空'}；不可达 ${unreachable.length} 个`);
      setError('');
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [currentName, log, title, toIR]);

  const runNow = useCallback(async () => {
    if (!currentName) {
      setError('请先保存工作流再运行（运行使用已保存的版本）');
      return;
    }
    try {
      const result = await workflowRun({ name: currentName });
      if (!result.ok) {
        setError(result.error ?? '启动失败');
        return;
      }
      log(`开始运行：${currentName}`);
      setError('');
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [currentName, log]);

  const stopNow = useCallback(async () => {
    try {
      await workflowStop();
      log('已请求停止工作流');
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [log]);

  const statusLabel = status?.running ? '运行中' : status?.status || '待运行';
  const statusClass = status?.running ? 'bg-emerald-500/20 text-emerald-200' : 'bg-slate-700 text-slate-200';

  return (
    <main className="min-h-screen bg-slate-950 p-6 text-slate-100">
      <header className="mb-4 flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold">工作流</h1>
          <p className="mt-1 text-sm text-slate-400">
            本地 IR 编辑、校验、演练与运行；无云端/广场/会员入口。
          </p>
        </div>
        <span className={`rounded px-3 py-1 text-xs ${statusClass}`}>{statusLabel}</span>
      </header>

      <div className="mb-3 flex flex-wrap items-center gap-2">
        <select
          className="rounded border border-slate-600 bg-slate-900 px-2 py-1 text-sm"
          value={currentName}
          onChange={(event) => void loadWorkflow(event.target.value)}
        >
          <option value="">（未保存草稿）</option>
          {summaries.map((item) => (
            <option key={item.name} value={item.name}>
              {item.workflowName || item.name}（{item.nodes} 节点）
            </option>
          ))}
        </select>
        <input
          className="w-48 rounded border border-slate-600 bg-slate-900 px-2 py-1 text-sm"
          value={title}
          onChange={(event) => setTitle(event.target.value)}
          placeholder="工作流名称"
        />
        <button type="button" className={BUTTON} onClick={newWorkflow}>
          新建
        </button>
        <label className="flex items-center gap-1 text-xs text-slate-300">
          <input
            type="checkbox"
            checked={enabled}
            onChange={(event) => setEnabled(event.target.checked)}
          />
          启用
        </label>
        <button type="button" className={BUTTON} onClick={undo} disabled={!canUndo}>
          撤销
        </button>
        <button type="button" className={BUTTON} onClick={redo} disabled={!canRedo}>
          重做
        </button>
        <button type="button" className={BUTTON} onClick={() => importRef.current?.click()}>
          导入
        </button>
        <button type="button" className={BUTTON} onClick={exportWorkflow}>
          导出
        </button>
        <button type="button" className={BUTTON} onClick={arrange}>
          整理
        </button>
        <input
          ref={importRef}
          type="file"
          accept="application/json,.json"
          className="hidden"
          onChange={(event) => {
            const file = event.target.files?.[0];
            if (!file) return;
            void file.text().then((text) => {
              try {
                const parsed = JSON.parse(text) as WorkflowIR;
                if (!parsed || typeof parsed !== 'object' || !Array.isArray(parsed.nodes)) {
                  setError('导入失败：不是合法工作流 JSON');
                  return;
                }
                applyWorkflow('', parsed);
                setError('');
                log(`已导入工作流草稿：${parsed.name ?? file.name}（记得保存）`);
              } catch (caught) {
                setError(`导入失败：${caught instanceof Error ? caught.message : String(caught)}`);
              }
            });
            event.target.value = '';
          }}
        />
        <button type="button" className={BUTTON} onClick={() => void saveWorkflow()} disabled={busy}>
          保存
        </button>
        <button type="button" className={BUTTON} onClick={() => void removeWorkflow()}>
          删除
        </button>
        <span className="mx-1 h-5 w-px bg-slate-700" />
        <button type="button" className={BUTTON} onClick={() => void validateNow()}>
          校验
        </button>
        <button type="button" className={BUTTON} onClick={() => void dryRunNow()}>
          演练
        </button>
        <button type="button" className={BUTTON} onClick={() => void runNow()}>
          运行一次
        </button>
        <button type="button" className={BUTTON} onClick={() => void stopNow()}>
          停止
        </button>
      </div>

      {error ? (
        <p className="mb-3 rounded border border-rose-500/50 bg-rose-500/10 px-3 py-2 text-sm text-rose-200">
          {error}
        </p>
      ) : null}

      <div className="grid gap-4 xl:grid-cols-[1fr_380px]">
        <section>
          <WorkflowCanvas
            nodes={nodes}
            edges={edges}
            selectedId={selectedId}
            onSelect={setSelectedId}
            onMoveNode={moveNode}
          />
          <div className="mt-3 flex flex-wrap items-center gap-2 rounded-lg border border-slate-700 bg-slate-900 p-3">
            <select
              className="rounded border border-slate-600 bg-slate-950 px-2 py-1 text-sm"
              value={newKind}
              onChange={(event) => setNewKind(event.target.value)}
            >
              {KIND_OPTIONS.map((item) => (
                <option key={item.kind} value={item.kind}>
                  {item.label}（{item.kind}）
                </option>
              ))}
            </select>
            <button type="button" className={BUTTON} onClick={addNode}>
              添加节点
            </button>
            <span className="mx-1 h-5 w-px bg-slate-700" />
            <select
              className="rounded border border-slate-600 bg-slate-950 px-2 py-1 text-sm"
              value={connectFrom}
              onChange={(event) => setConnectFrom(event.target.value)}
            >
              <option value="">起点…</option>
              {nodes.map((node) => (
                <option key={node.id} value={node.id}>
                  {node.id}
                </option>
              ))}
            </select>
            <span className="text-slate-400">→</span>
            <select
              className="rounded border border-slate-600 bg-slate-950 px-2 py-1 text-sm"
              value={connectTo}
              onChange={(event) => setConnectTo(event.target.value)}
            >
              <option value="">终点…</option>
              {nodes.map((node) => (
                <option key={node.id} value={node.id}>
                  {node.id}
                </option>
              ))}
            </select>
            <button type="button" className={BUTTON} onClick={addEdge}>
              添加连线
            </button>
            <span className="text-xs text-slate-500">连线：{edges.length}</span>
          </div>
          <div className="mt-2 flex flex-wrap gap-2">
            {edges.map((edge, index) => (
              <button
                key={`${edge.from}-${edge.to}-${index}`}
                type="button"
                className="rounded border border-slate-700 px-2 py-1 text-xs text-slate-400 hover:border-rose-400 hover:text-rose-200"
                onClick={() => setEdges((current) => current.filter((_, item) => item !== index))}
              >
                {edge.from} → {edge.to} ×
              </button>
            ))}
          </div>
        </section>

        <aside className="space-y-4">
          <section className="rounded-lg border border-slate-700 bg-slate-900 p-3">
            <h2 className="mb-2 text-sm font-semibold">节点属性</h2>
            {selected ? (
              <div className="space-y-2 text-sm">
                <p className="font-mono text-xs text-slate-400">{selected.id}</p>
                <label className="block">
                  <span className="text-xs text-slate-400">名称</span>
                  <input
                    className="mt-1 w-full rounded border border-slate-600 bg-slate-950 px-2 py-1"
                    value={selected.name}
                    onChange={(event) =>
                      setNodes((current) =>
                        current.map((node) =>
                          node.id === selected.id ? { ...node, name: event.target.value } : node,
                        ),
                      )
                    }
                  />
                </label>
                <label className="block">
                  <span className="text-xs text-slate-400">类型</span>
                  <select
                    className="mt-1 w-full rounded border border-slate-600 bg-slate-950 px-2 py-1"
                    value={selected.kind}
                    onChange={(event) =>
                      setNodes((current) =>
                        current.map((node) =>
                          node.id === selected.id ? { ...node, kind: event.target.value } : node,
                        ),
                      )
                    }
                  >
                    {KIND_OPTIONS.map((item) => (
                      <option key={item.kind} value={item.kind}>
                        {item.label}（{item.kind}）
                      </option>
                    ))}
                  </select>
                </label>
                <label className="block">
                  <span className="text-xs text-slate-400">配置（JSON）</span>
                  <textarea
                    className="mt-1 h-36 w-full rounded border border-slate-600 bg-slate-950 p-2 font-mono text-xs"
                    value={configText}
                    onChange={(event) => setConfigText(event.target.value)}
                  />
                </label>
                <div className="flex gap-2">
                  <button type="button" className={BUTTON} onClick={applyConfig}>
                    应用配置
                  </button>
                  <button type="button" className={BUTTON} onClick={deleteNode}>
                    删除节点
                  </button>
                </div>
              </div>
            ) : (
              <p className="text-sm text-slate-500">在画布中选择一个节点。</p>
            )}
          </section>

          <section className="rounded-lg border border-slate-700 bg-slate-900 p-3 text-sm">
            <h2 className="mb-2 text-sm font-semibold">运行状态</h2>
            <p>状态：{statusLabel}</p>
            <p className="mt-1 break-all text-xs text-slate-400">
              已执行：{status?.entered?.length ? status.entered.join(' → ') : '—'}
            </p>
            <p className="mt-1 break-all text-xs text-slate-400">
              最近事件：{status?.lastDelta ?? '—'}
            </p>
            <p className="mt-1 break-all text-xs text-slate-400">
              通知：{status?.notifications?.length ? status.notifications.join('；') : '—'}
            </p>
            <p className="mt-1 break-all text-xs text-rose-300">
              错误：{status?.errors?.length ? status.errors.join('；') : '—'}
            </p>
          </section>

          <DebugLogWindow lines={logs} onClear={() => setLogs([])} />
        </aside>
      </div>

      <footer className="mt-4 flex flex-wrap items-center gap-4 rounded-lg border border-slate-700 bg-slate-900 px-3 py-2 text-xs text-slate-400">
        <span>状态：{statusLabel}</span>
        <span>节点 {nodes.length} · 连线 {edges.length}</span>
        <span>输入：标准输入</span>
        <span>启用：{enabled ? '是（触发器联动待接入）' : '否'}</span>
        <span className="ml-auto">快捷操作：空格+拖拽移动画布 · 中键拖拽 · 双击节点改名</span>
      </footer>
    </main>
  );
}
