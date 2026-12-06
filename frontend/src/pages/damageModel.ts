/** 装备伤害对比页的纯展示逻辑（Node 内建 test 可测）。 */

export interface AffixRow {
  id: string;
  name: string;
  value: number;
  unit: 'percent' | 'flat';
  conditional: boolean;
}

/** 变化百分比格式化：带正负号，保留 1 位小数。 */
export function formatDelta(percent: number | undefined): string {
  if (percent === undefined || Number.isNaN(percent)) return '—';
  const scaled = percent * 10;
  const rounded = (Math.sign(scaled) * Math.round(Math.abs(scaled))) / 10;
  if (rounded === 0) return '0%';
  return `${rounded > 0 ? '+' : ''}${rounded.toFixed(1)}%`;
}

/** 结论对应色调：提升绿色、下降红色、持平中性。 */
export function verdictTone(verdict: string | undefined): string {
  if (!verdict) return 'text-sub';
  if (verdict.includes('提升')) return 'text-[#1f8a57]';
  if (verdict.includes('下降')) return 'text-[#c23b3b]';
  return 'text-[#6f7478]';
}

/** 词缀数值解析：非数字按 0；限制在合理范围。 */
export function parseAffixValue(text: string): number {
  const value = Number(text);
  if (!Number.isFinite(value)) return 0;
  return Math.max(-100000, Math.min(1_000_000, value));
}

/** 词缀行摘要（用于历史/列表短说明）。 */
export function affixSummary(rows: AffixRow[]): string {
  if (rows.length === 0) return '无词条';
  return rows
    .map((row) => `${row.name || row.id || '未命名'} ${row.value}${row.unit === 'percent' ? '%' : ''}`)
    .join(' / ');
}

/** 计算过程摘要。 */
export function describeResult(result: {
  verdict?: string;
  beforeScore?: number;
  afterScore?: number;
  deltaPercent?: number;
  notes?: string[];
  ignoredConditional?: Array<{ name: string }>;
}): string {
  const head = `${result.beforeScore ?? 0} → ${result.afterScore ?? 0}（${formatDelta(result.deltaPercent)}）· ${result.verdict ?? '—'}`;
  const ignored = (result.ignoredConditional ?? []).map((item) => item.name).join('、');
  const notes = (result.notes ?? []).filter(Boolean).join('；');
  const tail = [notes, ignored ? `条件词条未计入：${ignored}` : ''].filter(Boolean).join('；');
  return tail ? `${head}；${tail}` : head;
}
