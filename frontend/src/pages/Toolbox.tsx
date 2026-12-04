import type { ViewId } from '../components/Sidebar';

type Card = { id: ViewId; title: string; desc: string; art: string };

const PRIMARY: Card[] = [
  {
    id: 'paragon',
    title: '自动巅峰盘',
    desc: '按预算自动规划并点亮巅峰节点',
    art: 'M12 3l9 9-9 9-9-9z M12 8v8 M8 12h8',
  },
  {
    id: 'magicbox',
    title: '魔盒助手',
    desc: '自动完成魔盒嬗变，减少重复操作',
    art: 'M4 8l8-4 8 4-8 4z M4 8v8l8 4 8-4V8 M12 12v8',
  },
  {
    id: 'map',
    title: '地图导航',
    desc: '选点后沿路线自动寻路',
    art: 'M3 17c4-6 6 2 9-3s5 1 9-4 M6 19h.01',
  },
];

const MORE: Card[] = [
  { id: 'anticensor', title: '国服一键反和谐', desc: '本地资源计划与校验', art: 'M5 19l7-7 M9 5l10 10-4 4L5 9z' },
  { id: 'events', title: '世界事件提醒', desc: 'Boss / 军团 / 狂潮倒计时', art: 'M12 4a5 5 0 015 5v3l2 3H5l2-3V9a5 5 0 015-5z' },
  { id: 'clicker', title: '鼠标连点器', desc: '可配置间隔与次数', art: 'M12 3v6 M5 12a7 7 0 1114 0v4a7 7 0 11-14 0z' },
  { id: 'notify', title: '消息通知', desc: '系统原生通知通道', art: 'M4 6h16v12H4z M4 7l8 6 8-6' },
  { id: 'damage', title: '装备伤害对比', desc: '换装前后差异与结论', art: 'M5 19l7-7 M9 5l10 10-4 4L5 9z' },
  { id: 'capture', title: '截图 / 录屏', desc: '真实抓屏并保存到本地', art: 'M4 8h4l2-2h4l2 2h4v11H4z M12 16a3 3 0 100-6 3 3 0 000 6z' },
];

/** 工具箱：三张主卡 + 更多工具列表，浅色视觉与示例一致。 */
export default function Toolbox({ onSelect }: { onSelect: (view: ViewId) => void }) {
  return (
    <section className="px-7 py-6">
      <h1 className="mb-4 text-[19px] font-semibold text-ink">工具箱</h1>

      <div className="grid grid-cols-1 gap-3 lg:grid-cols-3">
        {PRIMARY.map((card) => (
          <button
            key={card.id}
            type="button"
            onClick={() => onSelect(card.id)}
            className="group relative flex h-[196px] flex-col justify-between overflow-hidden rounded-xl border border-line bg-surface p-4 text-left shadow-card transition hover:-translate-y-0.5 hover:border-[#cfd8e6]"
          >
            <span className="absolute right-4 top-3 text-[#c3cbd8] transition group-hover:text-[#8b93a3]">↗</span>
            <span className="flex flex-1 items-center justify-center">
              <svg viewBox="0 0 24 24" className="h-24 w-24 text-[#b9c1ff]" fill="none" stroke="currentColor" strokeWidth="0.9">
                <path d={card.art} strokeLinecap="round" strokeLinejoin="round" />
              </svg>
            </span>
            <span>
              <span className="block text-[15px] font-semibold text-ink">{card.title}</span>
              <span className="mt-0.5 block text-[12px] text-sub">{card.desc}</span>
            </span>
          </button>
        ))}
      </div>

      <div className="mt-6">
        <p className="mb-2 text-[12px] text-sub">更多工具</p>
        <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2 xl:grid-cols-3">
          {MORE.map((item) => (
            <button
              key={item.id}
              type="button"
              onClick={() => onSelect(item.id)}
              className="group flex items-center gap-3 rounded-xl border border-line bg-surface px-3.5 py-3 text-left shadow-card transition hover:border-[#cfd8e6]"
            >
              <span className="flex h-9 w-9 items-center justify-center rounded-lg bg-[#eef1ff] text-[#5b6cff]">
                <svg viewBox="0 0 24 24" className="h-4 w-4" fill="none" stroke="currentColor" strokeWidth="1.7">
                  <path d={item.art} strokeLinecap="round" strokeLinejoin="round" />
                </svg>
              </span>
              <span className="min-w-0 flex-1">
                <span className="block text-[13.5px] text-ink">{item.title}</span>
                <span className="block truncate text-[11.5px] text-sub">{item.desc}</span>
              </span>
              <span className="text-[#c3cbd8] transition group-hover:text-[#8b93a3]">›</span>
            </button>
          ))}
        </div>
      </div>
    </section>
  );
}
