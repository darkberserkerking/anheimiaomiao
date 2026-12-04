export interface WheelSector {
  id: string;
  label: string;
}

interface RadialWheelProps {
  sectors: WheelSector[];
  selected: number;
  visible?: boolean;
  onSelect?: (index: number) => void;
}

/** 轮盘：SVG 本地绘制，仅 UI 状态。 */
export default function RadialWheel({
  sectors,
  selected,
  visible = true,
  onSelect,
}: RadialWheelProps) {
  if (!visible || sectors.length === 0) return null;
  const radius = 88;
  const center = 100;
  return (
    <svg className="h-52 w-52" viewBox="0 0 200 200" role="img" aria-label="轮盘">
      {sectors.map((sector, index) => {
        const start = (index / sectors.length) * Math.PI * 2 - Math.PI / 2;
        const end = ((index + 1) / sectors.length) * Math.PI * 2 - Math.PI / 2;
        const mid = (start + end) / 2;
        const x1 = center + Math.cos(start) * radius;
        const y1 = center + Math.sin(start) * radius;
        const x2 = center + Math.cos(end) * radius;
        const y2 = center + Math.sin(end) * radius;
        const tx = center + Math.cos(mid) * (radius - 26);
        const ty = center + Math.sin(mid) * (radius - 26);
        return (
          <g key={sector.id} onClick={() => onSelect?.(index)} className="cursor-pointer">
            <path
              d={`M ${center} ${center} L ${x1} ${y1} A ${radius} ${radius} 0 0 1 ${x2} ${y2} Z`}
              fill={selected === index ? '#ffb347' : '#1c2029'}
              stroke="#475569"
            />
            <text
              x={tx}
              y={ty}
              textAnchor="middle"
              dominantBaseline="middle"
              fill={selected === index ? '#12141a' : '#e2e8f0'}
              fontSize="12"
            >
              {sector.label}
            </text>
          </g>
        );
      })}
    </svg>
  );
}
