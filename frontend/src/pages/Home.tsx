import type { ViewId } from '../components/Sidebar';

type Entry = {
  id: ViewId;
  title: string;
  hint: string;
  tile: string;
  ink: string;
  icon: string;
};

const ENTRIES: Entry[] = [
  {
    id: 'macro',
    title: '宏按键',
    hint: '技能按键与循环节奏',
    tile: 'bg-[#fff4e5]',
    ink: 'text-[#e8963a]',
    icon: 'M4 7h16v10H4zM7 10h.01M10 10h.01M13 10h.01M16 10h.01M7 14h10',
  },
  {
    id: 'map',
    title: '地图 · 自动寻路',
    hint: '跟随罗盘箭头或大地图选点自动导航',
    tile: 'bg-[#e8f4ff]',
    ink: 'text-[#3b9ede]',
    icon: 'M12 21s7-6.4 7-11a7 7 0 10-14 0c0 4.6 7 11 7 11zM12 10h.01',
  },
  {
    id: 'events',
    title: '世界 BOSS 提醒',
    hint: '世界事件与刷新提醒',
    tile: 'bg-[#efeaff]',
    ink: 'text-[#7b61ff]',
    icon: 'M12 4a5 5 0 015 5v3l2 3H5l2-3V9a5 5 0 015-5zM10 19h4',
  },
  {
    id: 'loot',
    title: '战利品筛选',
    hint: '让有价值的掉落更醒目',
    tile: 'bg-[#e6f8ef]',
    ink: 'text-[#2fb673]',
    icon: 'M12 3l3 5h5l-8 13L4 8h5z',
  },
  {
    id: 'magicbox',
    title: '魔盒助手',
    hint: '自动完成魔盒嬗变，减少重复操作',
    tile: 'bg-[#e5f7fb]',
    ink: 'text-[#28a9c4]',
    icon: 'M12 3l7 4v10l-7 4-7-4V7zM12 12l7-4M12 12v9M12 12L5 8',
  },
  {
    id: 'paragon',
    title: '自动巅峰盘',
    hint: '规划每一点巅峰路径',
    tile: 'bg-[#e7ecff]',
    ink: 'text-[#5b6cff]',
    icon: 'M4 12l8-8 8 8-8 8zM12 8v8',
  },
  {
    id: 'damage',
    title: '装备伤害对比',
    hint: '一键对比装备伤害提升',
    tile: 'bg-[#f3e9ff]',
    ink: 'text-[#9b5bd6]',
    icon: 'M5 19l7-7M9 5l10 10-4 4L5 9z',
  },
];

/** 功能中心：浅色卡片墙，与示例的入口布局一致。 */
export default function Home({ onSelect }: { onSelect: (view: ViewId) => void }) {
  return (
    <section className="px-7 py-6">
      <header className="mb-4 flex items-baseline">
        <h1 className="text-[19px] font-semibold text-ink">功能中心</h1>
        <span className="ml-auto text-[12px] text-sub">{ENTRIES.length} 个功能入口</span>
      </header>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-4">
        {ENTRIES.map((entry) => (
          <button
            key={entry.id}
            type="button"
            onClick={() => onSelect(entry.id)}
            className="group flex items-center gap-3 rounded-xl border border-line bg-surface px-3.5 py-3.5 text-left shadow-card transition hover:-translate-y-0.5 hover:border-[#cfd8e6]"
          >
            <span className={`flex h-10 w-10 items-center justify-center rounded-lg ${entry.tile} ${entry.ink}`}>
              <svg viewBox="0 0 24 24" className="h-5 w-5" fill="none" stroke="currentColor" strokeWidth="1.7">
                <path d={entry.icon} strokeLinecap="round" strokeLinejoin="round" />
              </svg>
            </span>
            <span className="min-w-0 flex-1">
              <span className="block text-[14px] font-medium text-ink">{entry.title}</span>
              <span className="mt-0.5 block truncate text-[12px] text-sub">{entry.hint}</span>
            </span>
            <span className="text-[#c3cbd8] transition group-hover:text-[#8b93a3]">›</span>
          </button>
        ))}
      </div>

      <p className="mt-4 text-[12px] text-[#98a1b0]">
        完全离线：不联网、不采集数据。示例中被划除的旧入口（交易/权益）已从本项目移除。
      </p>
    </section>
  );
}
