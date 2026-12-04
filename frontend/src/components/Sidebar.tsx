import type { ReactNode } from 'react';

export type ViewId =
  | 'home'
  | 'macro'
  | 'loot'
  | 'toolbox'
  | 'workflow'
  | 'magicbox'
  | 'paragon'
  | 'map'
  | 'events'
  | 'damage'
  | 'notify'
  | 'capture'
  | 'clicker'
  | 'anticensor'
  | 'ai'
  | 'settings';

type Item = { id: ViewId; label: string; icon: ReactNode };

const icon = (path: string) => (
  <svg viewBox="0 0 24 24" className="h-6 w-6" fill="none" stroke="currentColor" strokeWidth="1.6">
    <path d={path} strokeLinecap="round" strokeLinejoin="round" />
  </svg>
);

const NAV: Item[] = [
  { id: 'macro', label: '按键宏', icon: icon('M4 7h16v10H4zM7 10h.01M10 10h.01M13 10h.01M16 10h.01M7 14h10') },
  { id: 'loot', label: '战利品', icon: icon('M12 3l3 5h5l-8 13L4 8h5z') },
  { id: 'toolbox', label: '工具箱', icon: icon('M12 3l1.9 4.1 4.6.6-3.4 3.2.9 4.6L12 13.3 8 15.5l.9-4.6L5.5 7.7l4.6-.6z') },
  { id: 'workflow', label: '工作流', icon: icon('M6 6h4v4H6zM14 14h4v4h-4zM10 8h4v8h-4z') },
];

/** 左侧主导航：浅色底、选中项为白色浮起卡片。 */
export default function Sidebar({
  current,
  onSelect,
}: {
  current: ViewId;
  onSelect: (view: ViewId) => void;
}) {
  return (
    <aside className="flex w-[88px] shrink-0 flex-col items-center border-r border-line bg-rail py-4">
      <button
        type="button"
        onClick={() => onSelect('home')}
        title="功能中心"
        className={`mb-4 flex h-10 w-10 items-center justify-center rounded-xl text-sm font-bold ${
          current === 'home' ? 'bg-accent text-white shadow-card' : 'bg-surface text-accent shadow-card'
        }`}
      >
        喵
      </button>

      <nav className="flex w-full flex-col items-center gap-1.5">
        {NAV.map((item) => {
          const active = current === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => onSelect(item.id)}
              className={`flex w-[76px] flex-col items-center gap-1 rounded-xl py-2.5 text-[12px] transition ${
                active ? 'bg-surface text-ink shadow-card' : 'text-sub hover:bg-surface/70 hover:text-ink'
              }`}
            >
              <span className={active ? 'text-accent' : 'text-[#8b93a3]'}>{item.icon}</span>
              <span>{item.label}</span>
            </button>
          );
        })}
      </nav>

      <div className="mt-auto flex flex-col items-center gap-1">
        <button
          type="button"
          onClick={() => onSelect('ai')}
          className={`w-[68px] rounded-lg py-1.5 text-[11px] ${
            current === 'ai' ? 'bg-surface text-ink shadow-card' : 'text-sub hover:text-ink'
          }`}
        >
          AI 助手
        </button>
        <button
          type="button"
          onClick={() => onSelect('settings')}
          className={`w-[68px] rounded-lg py-1.5 text-[11px] ${
            current === 'settings' ? 'bg-surface text-ink shadow-card' : 'text-sub hover:text-ink'
          }`}
        >
          设置
        </button>
      </div>
    </aside>
  );
}
