interface FeatureBarProps {
  items: string[];
  active?: string;
  visible?: boolean;
  onSelect?: (item: string) => void;
}

/** 功能条：纯本地按钮组，无权限判断。 */
export default function FeatureBar({
  items,
  active,
  visible = true,
  onSelect,
}: FeatureBarProps) {
  if (!visible) return null;
  return (
    <nav className="flex gap-2 rounded-lg border border-slate-700 bg-slate-900 p-2">
      {items.map((item) => (
        <button
          key={item}
          type="button"
          className={`rounded px-3 py-1 text-sm ${
            active === item ? 'bg-amber-500 text-slate-950' : 'bg-slate-800 text-slate-200'
          }`}
          onClick={() => onSelect?.(item)}
        >
          {item}
        </button>
      ))}
    </nav>
  );
}
