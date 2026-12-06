import { useCallback, useEffect, useMemo, useState } from 'react';

import {
  damageCatalog,
  damageClear,
  damageCompare,
  damageHistory,
  damageHudHide,
  damageParseTooltip,
  type DamageCatalogEntry,
  type DamageCompareResult,
  type DamageHistoryEntry,
} from '../api/bridge';
import {
  affixSummary,
  describeResult,
  formatDelta,
  parseAffixValue,
  verdictTone,
  type AffixRow,
} from './damageModel';

const BUTTON =
  'rounded-lg border border-line bg-surface px-3 py-1.5 text-[12.5px] text-[#4a5262] disabled:opacity-40';
const DAMAGE_TYPES = ['物理', '火焰', '冰霜', '闪电', '毒素', '暗影', '神圣'];
const SLOTS = ['头盔', '胸甲', '裤子', '靴子', '手套', '腰带', '项链', '戒指', '武器', '副手', '神符'];

let nextRowId = 1;
function newRow(seed = false): AffixRow {
  nextRowId += 1;
  return {
    id: `row-${nextRowId}`,
    name: seed ? '暴击伤害' : '',
    value: seed ? 10 : 0,
    unit: 'percent',
    conditional: false,
  };
}

function RowEditor({
  title,
  rows,
  catalog,
  onChange,
}: {
  title: string;
  rows: AffixRow[];
  catalog: DamageCatalogEntry[];
  onChange: (rows: AffixRow[]) => void;
}) {
  const update = (id: string, patch: Partial<AffixRow>) => {
    onChange(rows.map((row) => (row.id === id ? { ...row, ...patch } : row)));
  };
  return (
    <section className="rounded-xl border border-line bg-surface p-3 shadow-card">
      <header className="flex items-center justify-between">
        <h3 className="text-[13px] font-semibold text-ink">{title}</h3>
        <button type="button" className={BUTTON} onClick={() => onChange([...rows, newRow()])}>
          + 词条
        </button>
      </header>
      <div className="mt-2 space-y-1.5">
        {rows.map((row) => (
          <div key={row.id} className="flex flex-wrap items-center gap-1.5 rounded-lg border border-line px-2 py-1.5">
            <input
              list="damage-affix-names"
              className="w-36 rounded border border-line bg-surface px-1.5 py-0.5 text-[12px]"
              placeholder="词条名/ID"
              value={row.name}
              onChange={(event) => update(row.id, { name: event.target.value, id: '' })}
            />
            <input
              type="number"
              className="w-20 rounded border border-line bg-surface px-1.5 py-0.5 text-[12px]"
              value={row.value}
              onChange={(event) => update(row.id, { value: parseAffixValue(event.target.value) })}
            />
            <select
              className="rounded border border-line bg-surface px-1.5 py-0.5 text-[12px]"
              value={row.unit}
              onChange={(event) => update(row.id, { unit: event.target.value as AffixRow['unit'] })}
            >
              <option value="percent">%</option>
              <option value="flat">固定值</option>
            </select>
            <label className="flex items-center gap-1 text-[11px] text-sub">
              <input
                type="checkbox"
                checked={row.conditional}
                onChange={(event) => update(row.id, { conditional: event.target.checked })}
              />
              条件触发
            </label>
            <button
              type="button"
              className="ml-auto text-[11px] text-[#c23b3b]"
              onClick={() => onChange(rows.filter((item) => item.id !== row.id))}
            >
              删除
            </button>
          </div>
        ))}
        {rows.length === 0 ? <p className="text-[12px] text-sub">还没有词条：点“+ 词条”添加。</p> : null}
      </div>
      <datalist id="damage-affix-names">
        {catalog.map((entry) => (
          <option key={entry.id} value={entry.name} />
        ))}
      </datalist>
    </section>
  );
}

/** 装备伤害对比：手动/桥接口输入词条，本地权重模型给出提升/下降结论与历史。 */
export default function DamageCompare() {
  const [before, setBefore] = useState<AffixRow[]>([newRow(true)]);
  const [after, setAfter] = useState<AffixRow[]>([newRow(true)]);
  const [label, setLabel] = useState('我的装备对比');
  const [damageType, setDamageType] = useState('物理');
  const [slot, setSlot] = useState('戒指');
  const [result, setResult] = useState<DamageCompareResult | null>(null);
  const [history, setHistory] = useState<DamageHistoryEntry[]>([]);
  const [catalog, setCatalog] = useState<DamageCatalogEntry[]>([]);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');
  const [ocrRegion, setOcrRegion] = useState({ x: 480, y: 120, width: 760, height: 720 });
  const [ocrTarget, setOcrTarget] = useState<'before' | 'after'>('before');
  const [ocrEngine, setOcrEngine] = useState('auto');
  const [ocrText, setOcrText] = useState('');
  const [ocrBusy, setOcrBusy] = useState(false);
  const [listening, setListening] = useState(false);
  const [hudEnabled, setHudEnabled] = useState(true);

  const refreshHistory = useCallback(async () => {
    try {
      const value = await damageHistory();
      setHistory(value.history ?? []);
    } catch {
      // 历史失败不影响主流程
    }
  }, []);

  useEffect(() => {
    void refreshHistory();
    void damageCatalog('')
      .then((value) => setCatalog(value.affixes ?? []))
      .catch(() => undefined);
  }, [refreshHistory]);

  const toInput = useCallback(
    (rows: AffixRow[]) =>
      rows
        .filter((row) => row.name.trim() || row.id)
        .map((row) => ({
          name: row.name.trim(),
          value: row.value,
          unit: row.unit,
          conditional: row.conditional,
        })),
    [],
  );

  const runCompare = useCallback(async () => {
    const payloadBefore = toInput(before);
    const payloadAfter = toInput(after);
    if (payloadBefore.length === 0 && payloadAfter.length === 0) {
      setError('请至少填写一侧词条');
      return;
    }
    try {
      const value = await damageCompare({
        before: payloadBefore,
        after: payloadAfter,
        label: `${label || '对比'} · ${slot}`,
        damageType,
        hud: hudEnabled,
      });
      if (!value.ok) {
        setError(value.error ?? '对比失败');
        return;
      }
      setError('');
      setResult(value);
      setNotice(`对比完成：${value.verdict ?? ''} ${formatDelta(value.deltaPercent)}`);
      await refreshHistory();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, [after, before, damageType, hudEnabled, label, refreshHistory, slot, toInput]);

  const clearHistory = useCallback(async () => {
    try {
      await damageClear();
      setHistory([]);
      setNotice('已清空对比历史');
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    }
  }, []);

  const recognize = useCallback(async () => {
    setOcrBusy(true);
    try {
      const region =
        ocrRegion.width > 0 && ocrRegion.height > 0 ? ocrRegion : undefined;
      const value = await damageParseTooltip({ region, engine: ocrEngine });
      if (!value.ok) {
        setError(value.error ?? '识别失败');
        return;
      }
      setError('');
      setOcrText(value.text ?? '');
      const affixes = value.affixes ?? [];
      if (affixes.length === 0) {
        setNotice('未识别到词条：请把装备 tooltip 放在识别区域内，或调整区域/OCR 引擎');
        return;
      }
      const rows: AffixRow[] = affixes.map((affix) => ({
        ...newRow(),
        id: `ocr-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
        name: affix.name,
        value: affix.value,
        unit: affix.unit,
        conditional: affix.conditional,
      }));
      if (ocrTarget === 'before') setBefore(rows);
      else setAfter(rows);
      setNotice(`已识别 ${affixes.length} 条词条并填充到${ocrTarget === 'before' ? '换装前' : '换装后'}；可再手动修正`);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setOcrBusy(false);
    }
  }, [ocrEngine, ocrRegion, ocrTarget]);

  const notes = useMemo(() => (result?.notes ?? []).filter(Boolean), [result?.notes]);

  return (
    <section className="mx-auto max-w-5xl space-y-4 p-6">
      <header className="flex flex-wrap items-center gap-2">
        <div>
          <h1 className="text-xl font-semibold text-ink">装备伤害对比</h1>
          <p className="mt-1 text-[12px] text-sub">
            本地词缀权重模型；条件触发词条单独参考不计入总分。悬停装备自动识别待接入，当前为手动/桥接口输入。
          </p>
        </div>
        <label className="ml-auto flex items-center gap-1 text-[12px] text-sub">
          <input
            type="checkbox"
            checked={listening}
            onChange={(event) => setListening(event.target.checked)}
          />
          监听悬停（自动触发待接入）
        </label>
        <span
          className={`rounded px-2 py-0.5 text-[11px] ${
            listening ? 'bg-[#e8f7ef] text-[#1f8a57]' : 'bg-[#eef1f6] text-sub'
          }`}
        >
          {listening ? '监听中' : '已关闭'}
        </span>
      </header>

      <div className="flex flex-wrap items-center gap-2 rounded-xl border border-line bg-surface px-3 py-2 text-[12.5px]">
        <span className="text-sub">AI 对比热键</span>
        <span className="rounded border border-line px-2 py-0.5 font-mono text-ink">ALT + D</span>
        <span className="text-sub">（可在设置页注册为“停止”类热键；悬停自动对比待接入）</span>
      </div>

      <div className="grid gap-4 lg:grid-cols-2">
        <RowEditor title="换装前（before）" rows={before} catalog={catalog} onChange={setBefore} />
        <RowEditor title="换装后（after）" rows={after} catalog={catalog} onChange={setAfter} />
      </div>

      <div className="flex flex-wrap items-center gap-2 rounded-xl border border-line bg-surface px-3 py-2 text-[12.5px]">
        <span className="text-sub">对比基准</span>
        <select
          className="rounded border border-line bg-surface px-2 py-1"
          value={damageType}
          onChange={(event) => setDamageType(event.target.value)}
        >
          {DAMAGE_TYPES.map((item) => (
            <option key={item} value={item}>
              {item}
            </option>
          ))}
        </select>
        <select
          className="rounded border border-line bg-surface px-2 py-1"
          value={slot}
          onChange={(event) => setSlot(event.target.value)}
        >
          {SLOTS.map((item) => (
            <option key={item} value={item}>
              {item}
            </option>
          ))}
        </select>
        <input
          className="w-48 rounded border border-line bg-surface px-2 py-1"
          value={label}
          onChange={(event) => setLabel(event.target.value)}
          placeholder="对比标签（装备名等）"
        />
        <label className="flex items-center gap-1 text-sub">
          <input
            type="checkbox"
            checked={hudEnabled}
            onChange={(event) => setHudEnabled(event.target.checked)}
          />
          HUD 悬浮卡
        </label>
        <button type="button" className={BUTTON} onClick={() => void runCompare()}>
          开始对比
        </button>
        <button
          type="button"
          className={BUTTON}
          onClick={() => {
            void damageHudHide()
              .then(() => setNotice('已隐藏对比 HUD 卡'))
              .catch((caught) => setError(caught instanceof Error ? caught.message : String(caught)));
          }}
        >
          隐藏 HUD
        </button>
      </div>

      <section className="rounded-xl border border-line bg-surface p-3 shadow-card">
        <header className="flex flex-wrap items-center gap-2">
          <h3 className="text-[13px] font-semibold text-ink">从截图识别 tooltip（OCR）</h3>
          <span className="text-[11.5px] text-sub">把装备悬停 tooltip 保持在识别区域内，再点识别；识别结果会填入选定一侧</span>
        </header>
        <div className="mt-2 flex flex-wrap items-center gap-1.5 text-[12px]">
          <span className="text-sub">区域 x/y/w/h</span>
          {(['x', 'y', 'width', 'height'] as const).map((key) => (
            <input
              key={key}
              type="number"
              className="w-20 rounded border border-line bg-surface px-1.5 py-0.5"
              value={ocrRegion[key]}
              onChange={(event) =>
                setOcrRegion((current) => ({ ...current, [key]: Number(event.target.value) || 0 }))
              }
            />
          ))}
          <select
            className="rounded border border-line bg-surface px-2 py-0.5"
            value={ocrTarget}
            onChange={(event) => setOcrTarget(event.target.value as 'before' | 'after')}
          >
            <option value="before">填充到换装前</option>
            <option value="after">填充到换装后</option>
          </select>
          <select
            className="rounded border border-line bg-surface px-2 py-0.5"
            value={ocrEngine}
            onChange={(event) => setOcrEngine(event.target.value)}
          >
            <option value="auto">OCR 自动</option>
            <option value="windows">Windows OCR</option>
            <option value="mnn">MNN OCR</option>
          </select>
          <button type="button" className={BUTTON} onClick={() => void recognize()} disabled={ocrBusy}>
            {ocrBusy ? '识别中…' : '识别悬停 tooltip'}
          </button>
        </div>
        {ocrText ? (
          <p className="mt-2 whitespace-pre-wrap rounded-lg border border-line bg-[#f7f8fa] p-2 text-[11.5px] text-sub">
            {ocrText.slice(0, 400)}
          </p>
        ) : null}
      </section>

      <section className="rounded-xl border border-line bg-surface p-3 shadow-card">
        <h3 className="text-[13px] font-semibold text-ink">最近对比结果</h3>
        {result ? (
          <div className="mt-2 space-y-1 text-[12.5px]">
            <div className="flex flex-wrap items-center gap-2">
              <span className={`text-[18px] font-semibold ${verdictTone(result.verdict)}`}>
                {result.verdict ?? '—'}
              </span>
              <span className="text-sub">{formatDelta(result.deltaPercent)}</span>
              <span className="text-sub">
                分数：{result.beforeScore ?? 0} → {result.afterScore ?? 0}
              </span>
            </div>
            {notes.length > 0 ? <p className="text-sub">{notes.join('；')}</p> : null}
            {(result.ignoredConditional ?? []).length > 0 ? (
              <p className="text-sub">
                条件词条（未计入）：
                {(result.ignoredConditional ?? []).map((item) => item.name).join('、')}
              </p>
            ) : null}
            <p className="text-[11.5px] text-sub">词缀摘要：{affixSummary(before)} → {affixSummary(after)}</p>
            <details className="mt-1 rounded-lg border border-line bg-[#f7f8fa] p-2 text-[11.5px] text-sub">
              <summary className="cursor-pointer text-ink">计算过程</summary>
              <p className="mt-1">{describeResult(result)}</p>
              <p className="mt-1">
                权重：进攻类百分比 1.0；冷却/资源/移速等 0.3；其它百分比 0.5；固定值 0.02。
                条件触发词条不计入总分，仅单列参考。
              </p>
            </details>
          </div>
        ) : (
          <p className="mt-2 text-[12px] text-sub">还没有结果：填写词条后点“开始对比”。</p>
        )}
      </section>

      <section className="rounded-xl border border-line bg-surface p-3 shadow-card">
        <header className="flex items-center justify-between">
          <h3 className="text-[13px] font-semibold text-ink">历史对比（最近 50 条）</h3>
          <button type="button" className={BUTTON} onClick={() => void clearHistory()}>
            清空历史
          </button>
        </header>
        <div className="mt-2 space-y-1">
          {history.length === 0 ? <p className="text-[12px] text-sub">暂无历史。</p> : null}
          {history.map((entry) => (
            <div
              key={`${entry.atMs}-${entry.label}`}
              className="flex flex-wrap items-center gap-2 rounded-lg border border-line px-2 py-1.5 text-[12px]"
            >
              <span className="text-sub">{new Date(entry.atMs).toLocaleString('zh-CN')}</span>
              <span className="text-ink">{entry.label}</span>
              <span className="text-sub">{entry.damageType}</span>
              <span className={`ml-auto ${verdictTone(entry.verdict)}`}>
                {entry.verdict} {formatDelta(entry.deltaPercent)}
              </span>
            </div>
          ))}
        </div>
      </section>

      {error ? (
        <p className="rounded-lg border border-[#f3c9c9] bg-[#fdf1f1] p-2 text-[12px] text-[#c23b3b]">{error}</p>
      ) : null}
      {notice && !error ? (
        <p className="rounded-lg border border-[#bfe8d2] bg-[#f1fbf5] p-2 text-[12px] text-[#1f8a57]">{notice}</p>
      ) : null}
    </section>
  );
}
