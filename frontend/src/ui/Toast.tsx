import { createContext, useCallback, useContext, useMemo, useRef, useState, type ReactNode } from 'react';

import { playSound } from './sound';

export type ToastTone = 'info' | 'success' | 'error';

type Toast = { id: number; tone: ToastTone; text: string };

type ToastApi = {
  push: (text: string, tone?: ToastTone) => void;
};

const ToastContext = createContext<ToastApi>({ push: () => undefined });

/** 全局轻提示：统一成功/失败/信息的反馈方式，带进出场动画。 */
export function ToastProvider({ children }: { children: ReactNode }) {
  const [items, setItems] = useState<Toast[]>([]);
  const seq = useRef(0);

  const push = useCallback((text: string, tone: ToastTone = 'info') => {
    const id = ++seq.current;
    setItems((previous) => [...previous.slice(-2), { id, tone, text }]);
    playSound(tone === 'error' ? 'error' : tone === 'success' ? 'success' : 'click');
    window.setTimeout(() => {
      setItems((previous) => previous.filter((item) => item.id !== id));
    }, tone === 'error' ? 4200 : 2600);
  }, []);

  const api = useMemo(() => ({ push }), [push]);

  const toneClass: Record<ToastTone, string> = {
    info: 'border-line bg-surface text-ink',
    success: 'border-[#bfe8d2] bg-[#f1fbf5] text-[#1f8a57]',
    error: 'border-[#f3c9c9] bg-[#fdf1f1] text-[#c23b3b]',
  };

  return (
    <ToastContext.Provider value={api}>
      {children}
      <div className="pointer-events-none fixed bottom-6 left-1/2 z-50 flex w-full max-w-md -translate-x-1/2 flex-col items-center gap-2 px-4">
        {items.map((item) => (
          <div
            key={item.id}
            className={`toast-in pointer-events-auto w-full rounded-xl border px-4 py-2.5 text-[12.5px] shadow-card ${toneClass[item.tone]}`}
          >
            {item.text}
          </div>
        ))}
      </div>
    </ToastContext.Provider>
  );
}

export function useToast(): ToastApi {
  return useContext(ToastContext);
}
