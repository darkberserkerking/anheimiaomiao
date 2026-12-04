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
