import type { EventPayload } from './types';

export const EVENT_APP_READY = 'app-ready';
export const EVENT_RUNTIME_STATE_DELTA = 'runtime-state-delta';
export const EVENT_MACRO_RUNTIME_STATUS = 'macro-runtime-status';
export const EVENT_NOTIFICATION = 'notification';
export const EVENT_OFFLINE_DATA_CHANGED = 'offline-data-changed';
export const EVENT_MCP_TOOL_AUDIT = 'mcp-tool-audit';
export const EVENT_EMERGENCY_STOP = 'emergency-stop';
export const EVENT_LOG = 'log';
export const EVENT_INPUT_BACKEND_FALLBACK = 'input-backend-fallback';
export const EVENT_OVERLAY_STATE_CHANGED = 'overlay-state-changed';

type Listener = (payload: EventPayload) => void;
const localListeners = new Map<string, Set<Listener>>();

/** 在没有窗口外壳时，仍可进行本地事件监听。 */
export function emitLocal(event: string, payload: EventPayload): void {
  localListeners.get(event)?.forEach((listener) => listener(payload));
}

export function listenLocal(event: string, listener: Listener): () => void {
  const listeners = localListeners.get(event) ?? new Set<Listener>();
  listeners.add(listener);
  localListeners.set(event, listeners);
  return () => listeners.delete(listener);
}
