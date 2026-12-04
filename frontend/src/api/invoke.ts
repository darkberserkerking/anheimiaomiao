export interface CommandEnvelope<T> {
  code: number;
  data: T;
  message: string;
}

type Bridge = {
  invoke?: <T>(command: string, args?: Record<string, unknown>) => Promise<CommandEnvelope<T>>;
};

function bridge(): Bridge | undefined {
  const host = window as Window & { __TAURI_INTERNALS__?: Bridge };
  return host.__TAURI_INTERNALS__;
}

/** 非窗口环境下的本地返回值：仅提供首屏所需数据，不发起任何外部请求。 */
function localFallback<T>(command: string): T {
  if (command === 'app_metadata') {
    return {
      name: '暗黑喵喵',
      version: '0.1.0',
      mode: 'local-offline',
    } as T;
  }
  if (command === 'open_main_view') {
    return { view: 'main' } as T;
  }
  return undefined as T;
}

export async function invoke<T>(
  command: string,
  args?: Record<string, unknown>,
): Promise<T> {
  const host = bridge();
  if (!host?.invoke) {
    return localFallback<T>(command);
  }
  const response = await host.invoke<T>(command, args);
  if (response.code !== 0) {
    throw new Error(response.message);
  }
  return response.data;
}
