interface StatusHudProps {
  gameRunning: boolean;
  overlayState: 'standby' | 'active' | 'degraded';
  wheelVisible: boolean;
  mapVisible: boolean;
}

/** 状态 HUD：显示本地覆盖层状态，不发请求。 */
export default function StatusHud({
  gameRunning,
  overlayState,
  wheelVisible,
  mapVisible,
}: StatusHudProps) {
  const color =
    overlayState === 'active'
      ? 'text-[#2fb673]'
      : overlayState === 'degraded'
        ? 'text-[#e8963a]'
        : 'text-slate-400';
  return (
    <aside className="rounded-lg border border-slate-700 bg-slate-900 p-3 text-xs">
      <p className={color}>覆盖层：{overlayState}</p>
      <p className="text-slate-400">游戏：{gameRunning ? '运行中' : '未启动'}</p>
      <p className="text-slate-400">轮盘：{wheelVisible ? '展开' : '收起'}</p>
      <p className="text-slate-400">地图：{mapVisible ? '打开' : '关闭'}</p>
    </aside>
  );
}
