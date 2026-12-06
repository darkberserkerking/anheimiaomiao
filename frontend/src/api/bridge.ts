/**
 * 本地回环桥接客户端。
 *
 * 只访问 127.0.0.1 上的本地桥（真实截图/点击/键盘/宏/离线状态）；桥未启动时
 * 抛出可展示的错误，界面据此提示“未连接”，不会静默伪造成功。
 */

const BASE = 'http://127.0.0.1:17890';

export type BridgeHealth = {
  ok: boolean;
  platform: string;
  capture: boolean;
  input: boolean;
  screen: { width: number; height: number };
  root: string;
  version: string;
};

export type BridgeEvent = {
  id: string;
  name: string;
  periodMs: number;
  offsetMs: number;
  durationMs: number;
};

export type BridgeState = {
  ok: boolean;
  root: string;
  dir: string;
  names: number;
  pois: number;
  anchorMs: number;
  events: BridgeEvent[];
  warnings: string[];
};

export type CaptureResult = {
  ok: boolean;
  name?: string;
  path?: string;
  width?: number;
  height?: number;
  bytes?: number;
  error?: string;
};

export type ShotItem = { name: string; bytes: number; modifiedMs: number };

export type InputResult = {
  ok: boolean;
  sent?: number;
  x?: number;
  y?: number;
  vk?: number;
  error?: string;
};

export type MacroStep =
  | { type: 'click'; x: number; y: number; button?: string; clicks?: number; intervalMs?: number }
  | { type: 'key'; key: string; holdMs?: number }
  | { type: 'wait'; ms: number }
  | { type: 'move'; x: number; y: number };

export type MacroProgress = {
  running: boolean;
  finished: boolean;
  step: number;
  done: number;
  total: number;
  error: string | null;
};

export class BridgeError extends Error {}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  let response: Response;
  try {
    response = await fetch(`${BASE}${path}`, {
      ...init,
      headers: { 'content-type': 'application/json', ...(init?.headers ?? {}) },
    });
  } catch {
    throw new BridgeError('未连接到本地桥：请用桌面启动脚本运行，或先启动 anhei-bridge.exe');
  }
  const text = await response.text();
  try {
    return JSON.parse(text) as T;
  } catch {
    throw new BridgeError(`桥返回了非 JSON 响应（HTTP ${response.status}）`);
  }
}

export function health(): Promise<BridgeHealth> {
  return request<BridgeHealth>('/api/health');
}

export function state(): Promise<BridgeState> {
  return request<BridgeState>('/api/state');
}

export function capture(): Promise<CaptureResult> {
  return request<CaptureResult>('/api/capture', { method: 'POST', body: '{}' });
}

export function shots(): Promise<{ ok: boolean; dir: string; shots: ShotItem[] }> {
  return request('/api/shots');
}

/** 截图的直接访问地址（<img> 可直接使用）。 */
export function shotUrl(name: string): string {
  return `${BASE}/api/shot?name=${encodeURIComponent(name)}`;
}

export function move(x: number, y: number): Promise<InputResult> {
  return request<InputResult>('/api/move', {
    method: 'POST',
    body: JSON.stringify({ x, y }),
  });
}

export function keyPress(key: string, holdMs = 60): Promise<InputResult> {
  return request<InputResult>('/api/key', {
    method: 'POST',
    body: JSON.stringify({ key, holdMs }),
  });
}

export function click(payload: {
  x: number;
  y: number;
  clicks: number;
  intervalMs: number;
  button: string;
}): Promise<InputResult> {
  return request<InputResult>('/api/click', {
    method: 'POST',
    body: JSON.stringify({ ...payload, confirm: true }),
  });
}

export function macroRun(
  steps: MacroStep[],
  repeat = 1,
): Promise<{ ok: boolean; total?: number; error?: string }> {
  return request('/api/macro/run', {
    method: 'POST',
    body: JSON.stringify({ confirm: true, steps, repeat }),
  });
}

export function macroStop(): Promise<{ ok: boolean; stopped: boolean }> {
  return request('/api/macro/stop', { method: 'POST', body: '{}' });
}

export function macroStatus(): Promise<MacroProgress> {
  return request<MacroProgress>('/api/macro/status');
}

// ---------------------------------------------------------------------------
// 工作流（本地存储 + 运行）
// ---------------------------------------------------------------------------

export type WorkflowNode = {
  id: string;
  kind: string;
  name?: string;
  config?: Record<string, unknown>;
  timeoutMs?: number;
};

export type WorkflowEdge = {
  from: string;
  to: string;
  fromPort?: string;
  toPort?: string;
  backEdge?: boolean;
  maxRetries?: number;
};

export type WorkflowIR = {
  schemaVersion: number;
  id: string;
  name: string;
  dryRunDefault?: boolean;
  nodes: WorkflowNode[];
  edges: WorkflowEdge[];
};

export type WorkflowSummary = {
  name: string;
  workflowName: string;
  path: string;
  bytes: number;
  modifiedMs: number;
  nodes: number;
  edges: number;
};

export type WorkflowRunStatus = {
  ok: boolean;
  running: boolean;
  mode: string;
  status: string;
  entered: string[];
  lastDelta: string | null;
  notifications: string[];
  errors: string[];
  pausedAt: string | null;
};

export type WorkflowReport = {
  status: string;
  entered: string[];
  errors: string[];
  dryRun: { planned: string[]; unreachable: string[] } | null;
};

export function workflowList(): Promise<{ ok: boolean; dir: string; workflows: WorkflowSummary[] }> {
  return request('/api/workflow/list');
}

export function workflowGet(name: string): Promise<{ ok: boolean; name: string; workflow: WorkflowIR; error?: string }> {
  return request(`/api/workflow/get?name=${encodeURIComponent(name)}`);
}

export function workflowSave(name: string, workflow: WorkflowIR): Promise<{ ok: boolean; name: string; path?: string; error?: string }> {
  return request('/api/workflow/save', {
    method: 'POST',
    body: JSON.stringify({ name, workflow }),
  });
}

export function workflowDelete(name: string): Promise<{ ok: boolean; deleted: boolean; error?: string }> {
  return request('/api/workflow/delete', { method: 'POST', body: JSON.stringify({ name }) });
}

export function workflowValidate(workflow: WorkflowIR): Promise<{ ok: boolean; valid?: boolean; nodes?: number; edges?: number; error?: string }> {
  return request('/api/workflow/validate', { method: 'POST', body: JSON.stringify({ workflow }) });
}

export function workflowDryRun(payload: {
  name?: string;
  workflow?: WorkflowIR;
}): Promise<{ ok: boolean; report?: WorkflowReport; error?: string }> {
  return request('/api/workflow/dry-run', { method: 'POST', body: JSON.stringify(payload) });
}

export function workflowRun(payload: { name?: string; workflow?: WorkflowIR; startNode?: string }): Promise<{ ok: boolean; running?: boolean; error?: string }> {
  return request('/api/workflow/run', {
    method: 'POST',
    body: JSON.stringify({ ...payload, confirm: true }),
  });
}

export function workflowStop(): Promise<{ ok: boolean; stopping: boolean }> {
  return request('/api/workflow/stop', { method: 'POST', body: '{}' });
}

export function workflowStatus(): Promise<WorkflowRunStatus> {
  return request('/api/workflow/status');
}

// ---------------------------------------------------------------------------
// 宏方案（本地存储 + 时间线运行）
// ---------------------------------------------------------------------------

export type MacroRotationStep = {
  id: string;
  action: string;
  key: string;
  delayMs: number;
  enabled: boolean;
};

export type MacroTimedAction = {
  id: string;
  atMs: number;
  action: string;
  key: string;
  enabled: boolean;
};

export type MacroScheme = {
  id?: string;
  name: string;
  enabled: boolean;
  rotationSteps?: MacroRotationStep[];
  timedActions?: MacroTimedAction[];
  rotationTimingMode?: string;
  skillSlot?: { key?: string; [key: string]: unknown };
  trigger?: Record<string, unknown>;
  [key: string]: unknown;
};

export type MacroSchemeSummary = {
  name: string;
  schemeName: string;
  enabled: boolean;
  rotationSteps: number;
  timedActions: number;
  path: string;
  bytes: number;
  modifiedMs: number;
};

export type MacroSchemeStatus = {
  ok: boolean;
  running: boolean;
  phase: string;
  ticks: number;
  actions: number;
  lastEntry: string | null;
  error: string | null;
  mode: string;
  dryRun: boolean;
};

export function macroSchemeList(): Promise<{ ok: boolean; dir: string; schemes: MacroSchemeSummary[] }> {
  return request('/api/macro/scheme/list');
}

export function macroSchemeGet(name: string): Promise<{ ok: boolean; name: string; scheme: MacroScheme; error?: string }> {
  return request(`/api/macro/scheme/get?name=${encodeURIComponent(name)}`);
}

export function macroSchemeSave(name: string, scheme: MacroScheme): Promise<{ ok: boolean; name: string; path?: string; error?: string }> {
  return request('/api/macro/scheme/save', {
    method: 'POST',
    body: JSON.stringify({ name, scheme }),
  });
}

export function macroSchemeDelete(name: string): Promise<{ ok: boolean; deleted: boolean; error?: string }> {
  return request('/api/macro/scheme/delete', { method: 'POST', body: JSON.stringify({ name }) });
}

export function macroSchemeRun(payload: {
  name?: string;
  scheme?: MacroScheme;
  mode?: 'compat' | 'turbo';
  dryRun?: boolean;
}): Promise<{ ok: boolean; running?: boolean; mode?: string; dryRun?: boolean; error?: string }> {
  return request('/api/macro/scheme/run', {
    method: 'POST',
    body: JSON.stringify({ ...payload, confirm: true }),
  });
}

export function macroSchemeStop(): Promise<{ ok: boolean; stopping: boolean }> {
  return request('/api/macro/scheme/stop', { method: 'POST', body: '{}' });
}

export function macroSchemeStatus(): Promise<MacroSchemeStatus> {
  return request('/api/macro/scheme/status');
}

// ---------------------------------------------------------------------------
// 全局热键
// ---------------------------------------------------------------------------

export type HotkeyEntry = {
  id: number;
  hotkey: string;
  action: string;
};

export function hotkeyList(): Promise<{ ok: boolean; hotkeys: HotkeyEntry[] }> {
  return request('/api/hotkey/list');
}

export function hotkeyRegister(hotkey: string, action: string): Promise<{ ok: boolean; id?: number; error?: string }> {
  return request('/api/hotkey/register', {
    method: 'POST',
    body: JSON.stringify({ hotkey, action }),
  });
}

export function hotkeyUnregister(id: number): Promise<{ ok: boolean; removed?: boolean; error?: string }> {
  return request('/api/hotkey/unregister', { method: 'POST', body: JSON.stringify({ id }) });
}

// ---------------------------------------------------------------------------
// 键鼠录制
// ---------------------------------------------------------------------------

export type RecordedEvent = {
  kind: string;
  vk: number;
  button: string;
  data: number;
  atMs: number;
};

export type RecordStatus = {
  ok: boolean;
  recording: boolean;
  allowLeftMouse: boolean;
  events: number;
  durationMs: number;
};

export type RecordExport = {
  ok: boolean;
  name: string;
  events: RecordedEvent[];
  allowLeftMouse: boolean;
  scheme: MacroScheme;
  ignoredMouse: number;
  ignoredKeys: number;
  error?: string;
};

export function recordStart(allowLeftMouse: boolean): Promise<{ ok: boolean; recording?: boolean; error?: string }> {
  return request('/api/record/start', {
    method: 'POST',
    body: JSON.stringify({ allowLeftMouse }),
  });
}

export function recordStop(): Promise<{ ok: boolean; wasRecording?: boolean }> {
  return request('/api/record/stop', { method: 'POST', body: '{}' });
}

export function recordStatus(): Promise<RecordStatus> {
  return request<RecordStatus>('/api/record/status');
}

export function recordExport(name: string): Promise<RecordExport> {
  return request<RecordExport>('/api/record/export', {
    method: 'POST',
    body: JSON.stringify({ name }),
  });
}

export function recordSave(name: string): Promise<{ ok: boolean; path?: string; events?: number; error?: string }> {
  return request('/api/record/save', { method: 'POST', body: JSON.stringify({ name }) });
}

export function recordClear(): Promise<{ ok: boolean; cleared?: boolean }> {
  return request('/api/record/clear', { method: 'POST', body: '{}' });
}

// ---------------------------------------------------------------------------
// 装备伤害对比
// ---------------------------------------------------------------------------

export type DamageAffixInput = {
  id?: string;
  name?: string;
  value: number;
  unit?: string;
  conditional?: boolean;
};

export type DamageCompareResult = {
  ok: boolean;
  beforeScore?: number;
  afterScore?: number;
  deltaPercent?: number;
  verdict?: string;
  notes?: string[];
  ignoredConditional?: Array<{ name: string; value: number; reason?: string }>;
  historyEntry?: DamageHistoryEntry;
  error?: string;
};

export type DamageHistoryEntry = {
  atMs: number;
  label: string;
  damageType: string;
  beforeScore: number;
  afterScore: number;
  deltaPercent: number;
  verdict: string;
};

export type DamageCatalogEntry = {
  id: string;
  name: string;
  unit: string;
  affixType: string;
  confidence: string;
};

export function damageCompare(payload: {
  before: DamageAffixInput[];
  after: DamageAffixInput[];
  label?: string;
  damageType?: string;
  hud?: boolean;
}): Promise<DamageCompareResult> {
  return request('/api/damage/compare', { method: 'POST', body: JSON.stringify(payload) });
}

export function damageHudHide(): Promise<{ ok: boolean; error?: string }> {
  return request('/api/damage/hud/hide', { method: 'POST', body: '{}' });
}

export function damageHudStatus(): Promise<{
  ok: boolean;
  showing: boolean;
  text: string;
  detail: string;
  error: string | null;
}> {
  return request('/api/damage/hud/status');
}

export function damageHistory(): Promise<{ ok: boolean; history: DamageHistoryEntry[] }> {
  return request('/api/damage/history');
}

export function damageClear(): Promise<{ ok: boolean; cleared?: boolean }> {
  return request('/api/damage/clear', { method: 'POST', body: '{}' });
}

export function damageCatalog(query = ''): Promise<{
  ok: boolean;
  count: number;
  affixes: DamageCatalogEntry[];
  error?: string;
}> {
  return request(`/api/damage/catalog?query=${encodeURIComponent(query)}`);
}

// ---------------------------------------------------------------------------
// 魔盒助手
// ---------------------------------------------------------------------------

export type MagicBoxFeature = {
  id: string;
  name: string;
  status: string;
  hint: string;
};

export type MagicBoxTransmuteStatus = {
  ok: boolean;
  running: boolean;
  dryRun: boolean;
  total: number;
  cursor: number;
  processed: number;
  failed: number;
  skipped: number;
  lastStep: string;
  clicks: number;
  done: boolean;
  error: string | null;
};

export function magicBoxFeatures(): Promise<{ ok: boolean; features: MagicBoxFeature[] }> {
  return request('/api/magicbox/features');
}

export function magicBoxStart(payload: {
  dryRun?: boolean;
  skipOccupancyRecognition?: boolean;
  maxSlots?: number;
  retryLimit?: number;
  animationGraceTicks?: number;
  simulateSlots?: boolean[];
  confirm?: boolean;
}): Promise<{ ok: boolean; running?: boolean; dryRun?: boolean; total?: number; error?: string }> {
  return request('/api/magicbox/transmute/start', {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function magicBoxStop(): Promise<{ ok: boolean; stopping: boolean }> {
  return request('/api/magicbox/transmute/stop', { method: 'POST', body: '{}' });
}

export function magicBoxStatus(): Promise<MagicBoxTransmuteStatus> {
  return request<MagicBoxTransmuteStatus>('/api/magicbox/transmute/status');
}

// ---------------------------------------------------------------------------
// 地图导航
// ---------------------------------------------------------------------------

export type MapPoint = { x: number; y: number };
export type MapPoi = { id: string; name: string; kind: string; x: number; y: number };
export type MapRegion = { id: string; name: string; levelMin: number; levelMax: number };
export type MapRoute = { id: string; name: string; points: MapPoint[] };
export type MapData = {
  ok: boolean;
  regions: MapRegion[];
  pois: MapPoi[];
  routes: MapRoute[];
  namesCount: number;
  kinds: string[];
  bounds: { width: number; height: number };
  error?: string;
};

export type MapSearchResult = {
  type: string;
  id: string;
  name: string;
  region?: string;
  kind?: string;
  levelMin?: number;
  levelMax?: number;
  x?: number;
  y?: number;
};

export function mapData(): Promise<MapData> {
  return request<MapData>('/api/map/data');
}

export function mapSearch(q: string): Promise<{ ok: boolean; results: MapSearchResult[] }> {
  return request(`/api/map/search?q=${encodeURIComponent(q)}`);
}

export function mapRoute(id: string): Promise<{ ok: boolean; route?: MapRoute; error?: string }> {
  return request(`/api/map/route?id=${encodeURIComponent(id)}`);
}

export function mapPath(payload: {
  from: MapPoint;
  to: MapPoint;
  obstacles?: Array<{ x: number; y: number; width: number; height: number }>;
}): Promise<{ ok: boolean; path?: MapPoint[]; points?: number; length?: number; error?: string }> {
  return request('/api/map/path', { method: 'POST', body: JSON.stringify(payload) });
}

// ---------------------------------------------------------------------------
// 自动罗盘
// ---------------------------------------------------------------------------

export type CompassStatus = {
  ok: boolean;
  running: boolean;
  dryRun: boolean;
  frames: number;
  found: boolean;
  action: string;
  angle: number;
  distance: number;
  actions: number;
  arrived: boolean;
  paused: boolean;
  error: string | null;
};

export function compassStart(payload: {
  color: string;
  tolerance?: number;
  stepPx?: number;
  arrivalRadius?: number;
  angleToleranceDeg?: number;
  stuckFrames?: number;
  moveKey?: string;
  dryRun?: boolean;
  focusTitleContains?: string;
  hud?: boolean;
}): Promise<{ ok: boolean; running?: boolean; dryRun?: boolean; error?: string }> {
  return request('/api/compass/start', { method: 'POST', body: JSON.stringify(payload) });
}

export function compassStop(): Promise<{ ok: boolean; stopping: boolean }> {
  return request('/api/compass/stop', { method: 'POST', body: '{}' });
}

export function compassStatus(): Promise<CompassStatus> {
  return request<CompassStatus>('/api/compass/status');
}

// ---------------------------------------------------------------------------
// 自动巅峰盘
// ---------------------------------------------------------------------------

export type ParagonNodeDef = {
  id: string;
  name: string;
  depth: number;
  cost: number;
  kind: string;
  x: number;
  y: number;
};

export type ParagonBoardDef = {
  id: string;
  name: string;
  nodes: ParagonNodeDef[];
  connections: string[][];
  screen: { x: number; y: number; scale: number };
  note: string;
};

export type ParagonPlanStep = {
  nodeId: string;
  name: string;
  depth: number;
  cost: number;
  x: number;
  y: number;
  mode: string;
};

export type ParagonPlan = {
  steps: ParagonPlanStep[];
  totalCost: number;
  remainingBudget: number;
  skipped: string[];
  reason: string;
};

export type ParagonStatus = {
  ok: boolean;
  running: boolean;
  dryRun: boolean;
  boardId: string;
  cursor: number;
  total: number;
  spent: number;
  lastStep: string;
  clicks: number;
  done: boolean;
  error: string | null;
};

export function paragonBoards(): Promise<{ ok: boolean; boards: ParagonBoardDef[]; error?: string }> {
  return request('/api/paragon/boards');
}

export function paragonPlan(payload: {
  boardId: string;
  spent?: number;
  budget?: number;
  clickMode?: string;
}): Promise<{ ok: boolean; boardId?: string; plan?: ParagonPlan; error?: string }> {
  return request('/api/paragon/plan', { method: 'POST', body: JSON.stringify(payload) });
}

export function paragonRun(payload: {
  boardId: string;
  spent?: number;
  budget?: number;
  clickMode?: string;
  dryRun?: boolean;
  confirm?: boolean;
}): Promise<{
  ok: boolean;
  running?: boolean;
  dryRun?: boolean;
  total?: number;
  totalCost?: number;
  remainingBudget?: number;
  error?: string;
}> {
  return request('/api/paragon/run', { method: 'POST', body: JSON.stringify(payload) });
}

export function paragonStop(): Promise<{ ok: boolean; stopping: boolean }> {
  return request('/api/paragon/stop', { method: 'POST', body: '{}' });
}

export function paragonStatus(): Promise<ParagonStatus> {
  return request<ParagonStatus>('/api/paragon/status');
}

// ---------------------------------------------------------------------------
// 国服一键反和谐（计划/备份/应用/回滚）
// ---------------------------------------------------------------------------

export type AntiCensorItem = {
  target: string;
  path: string;
  exists: boolean;
  proposed: string;
  note: string;
};

export type AntiCensorPlan = {
  ready: boolean;
  items: AntiCensorItem[];
  warnings: string[];
};

export type AntiCensorDetect = {
  ok: boolean;
  battleNetConfig: { path: string; exists: boolean; launchArguments?: string | null } | null;
  gameConfig: { path: string; exists: boolean; overrideArchive?: string | null } | null;
  enabled?: boolean;
  backups: Array<{ id: string; atMs: number; files: number }>;
};

export function anticensorDetect(gameDir = ''): Promise<AntiCensorDetect> {
  return request(`/api/anticensor/detect?gameDir=${encodeURIComponent(gameDir)}`);
}

export function anticensorPlan(payload: {
  battleNetConfig?: string;
  gameDir?: string;
  launchArgument?: string;
  overrideArchive?: string;
}): Promise<{ ok: boolean; plan: AntiCensorPlan; error?: string }> {
  return request('/api/anticensor/plan', { method: 'POST', body: JSON.stringify(payload) });
}

export function anticensorApply(payload: {
  battleNetConfig?: string;
  gameDir?: string;
  launchArgument?: string;
  overrideArchive?: string;
}): Promise<{ ok: boolean; backupId?: string; written?: string[]; skipped?: string[]; error?: string }> {
  return request('/api/anticensor/apply', {
    method: 'POST',
    body: JSON.stringify({ ...payload, confirm: true }),
  });
}

export function anticensorRollback(backupId: string): Promise<{ ok: boolean; restored?: string[]; error?: string }> {
  return request('/api/anticensor/rollback', { method: 'POST', body: JSON.stringify({ backupId }) });
}


// ---------------------------------------------------------------------------
// 装备 tooltip OCR 解析
// ---------------------------------------------------------------------------

export type DamageParsedAffix = {
  name: string;
  value: number;
  unit: 'percent' | 'flat';
  conditional: boolean;
};

export function damageParseTooltip(payload: {
  text?: string;
  region?: { x: number; y: number; width: number; height: number };
  engine?: string;
}): Promise<{
  ok: boolean;
  source?: string;
  text?: string;
  count?: number;
  affixes?: DamageParsedAffix[];
  error?: string;
}> {
  return request('/api/damage/parse-tooltip', { method: 'POST', body: JSON.stringify(payload) });
}


// ---------------------------------------------------------------------------
// 地图点击行走
// ---------------------------------------------------------------------------

export type MapWalkStatus = {
  ok: boolean;
  running: boolean;
  dryRun: boolean;
  total: number;
  cursor: number;
  lastAction: string;
  done: boolean;
  error: string | null;
};

export function mapWalk(payload: {
  from: MapPoint;
  to: MapPoint;
  obstacles?: Array<{ x: number; y: number; width: number; height: number }>;
  screen?: { x: number; y: number; scale: number };
  dryRun?: boolean;
  intervalMs?: number;
  confirm?: boolean;
}): Promise<{
  ok: boolean;
  running?: boolean;
  dryRun?: boolean;
  total?: number;
  screen?: { x: number; y: number; scale: number };
  error?: string;
}> {
  return request('/api/map/walk', { method: 'POST', body: JSON.stringify(payload) });
}

export function mapWalkStop(): Promise<{ ok: boolean; stopping: boolean }> {
  return request('/api/map/walk/stop', { method: 'POST', body: '{}' });
}

export function mapWalkStatus(): Promise<MapWalkStatus> {
  return request<MapWalkStatus>('/api/map/walk/status');
}


// ---------------------------------------------------------------------------
// 巅峰盘校准与点亮识别
// ---------------------------------------------------------------------------

export type ParagonCalibration = {
  boardId: string;
  screen: { x: number; y: number; scale: number };
  atMs: number;
  note: string;
};

export type ParagonDetectNode = { nodeId: string; lit: boolean; brightness: number };

export function paragonCalibrationGet(): Promise<{
  ok: boolean;
  calibrations: ParagonCalibration[];
}> {
  return request('/api/paragon/calibration');
}

export function paragonCalibrationSave(payload: {
  boardId: string;
  screen: { x: number; y: number; scale: number };
  note?: string;
}): Promise<{ ok: boolean; calibration?: ParagonCalibration; error?: string }> {
  return request('/api/paragon/calibration', { method: 'POST', body: JSON.stringify(payload) });
}

export function paragonDetect(payload: {
  boardId: string;
  brightnessThreshold?: number;
  minSaturation?: number;
  halfWindow?: number;
}): Promise<{
  ok: boolean;
  nodes?: ParagonDetectNode[];
  litCount?: number;
  screen?: { x: number; y: number; scale: number };
  error?: string;
}> {
  return request('/api/paragon/detect', { method: 'POST', body: JSON.stringify(payload) });
}


// ---------------------------------------------------------------------------
// 地狱狂潮托管
// ---------------------------------------------------------------------------

export type HelltideStatus = {
  ok: boolean;
  running: boolean;
  dryRun: boolean;
  total: number;
  cursor: number;
  wave: number;
  towers: number;
  aether: number;
  offerings: number;
  lastAction: string;
  done: boolean;
  error: string | null;
};

export function helltideStart(payload: {
  towers?: number;
  aether?: number;
  offerings?: number;
  dryRun?: boolean;
}): Promise<{ ok: boolean; running?: boolean; total?: number; error?: string }> {
  return request('/api/helltide/start', { method: 'POST', body: JSON.stringify(payload) });
}

export function helltideStop(): Promise<{ ok: boolean; stopping: boolean }> {
  return request('/api/helltide/stop', { method: 'POST', body: '{}' });
}

export function helltideStatus(): Promise<HelltideStatus> {
  return request<HelltideStatus>('/api/helltide/status');
}


// ---------------------------------------------------------------------------
// 人物定位 / 导航（到站/重规划）
// ---------------------------------------------------------------------------

export type MapLocalizeResult = {
  ok: boolean;
  found: boolean;
  screen?: { x: number; y: number };
  world?: { x: number; y: number };
  pixels?: number;
  reason?: string;
  error?: string;
};

export type MapNavStatus = {
  ok: boolean;
  running: boolean;
  dryRun: boolean;
  useVision: boolean;
  total: number;
  cursor: number;
  replans: number;
  distance: number;
  markerFound: boolean;
  arrived: boolean;
  done: boolean;
  lastAction: string;
  error: string | null;
};

export function mapLocalize(payload: {
  region?: { x: number; y: number; width: number; height: number };
  markerColor?: string;
  tolerance?: number;
  screen?: { x: number; y: number; scale: number };
}): Promise<MapLocalizeResult> {
  return request('/api/map/localize', { method: 'POST', body: JSON.stringify(payload) });
}

export function mapNavWalk(payload: {
  from: MapPoint;
  to: MapPoint;
  screen?: { x: number; y: number; scale: number };
  arrivalRadius?: number;
  stuckTicks?: number;
  maxReplans?: number;
  useVision?: boolean;
  markerColor?: string;
  tolerance?: number;
  region?: { x: number; y: number; width: number; height: number };
  dryRun?: boolean;
  intervalMs?: number;
  confirm?: boolean;
}): Promise<{ ok: boolean; running?: boolean; total?: number; useVision?: boolean; error?: string }> {
  return request('/api/map/nav-walk', { method: 'POST', body: JSON.stringify(payload) });
}

export function mapNavWalkStop(): Promise<{ ok: boolean; stopping: boolean }> {
  return request('/api/map/nav-walk/stop', { method: 'POST', body: '{}' });
}

export function mapNavWalkStatus(): Promise<MapNavStatus> {
  return request<MapNavStatus>('/api/map/nav-walk/status');
}


export function paragonAutoCalibrate(payload: {
  boardId: string;
  brightnessThreshold?: number;
  region?: { x: number; y: number; width: number; height: number };
}): Promise<{
  ok: boolean;
  calibration?: ParagonCalibration;
  screen?: { x: number; y: number; scale: number };
  error?: string;
}> {
  return request('/api/paragon/auto-calibrate', { method: 'POST', body: JSON.stringify(payload) });
}


// ---------------------------------------------------------------------------
// 信标（overlay beacon）
// ---------------------------------------------------------------------------

export type BeaconInput = {
  slot: string;
  angleDeg: number;
  distance?: number;
  unit?: string;
  color?: [number, number, number, number];
  hideWithin?: number;
  enabled?: boolean;
};

export type BeaconStatus = {
  slot: string;
  angleDeg?: number;
  distance?: number | null;
  unit?: string;
  enabled?: boolean;
};

export function overlayBeacon(
  payload: BeaconInput,
): Promise<{ ok: boolean; beacons?: BeaconStatus[]; error?: string }> {
  return request('/api/overlay/beacon', { method: 'POST', body: JSON.stringify(payload) });
}

export function overlayBeaconHide(): Promise<{ ok: boolean; hidden?: boolean; beacons?: BeaconStatus[]; error?: string }> {
  return request('/api/overlay/beacon/hide', { method: 'POST', body: '{}' });
}

export function overlayBeaconStatus(): Promise<{ ok: boolean; beacons?: BeaconStatus[]; error?: string }> {
  return request('/api/overlay/beacon/status');
}
