interface WindowControlsProps {
  wheelVisible: boolean;
  featureVisible: boolean;
  mapVisible: boolean;
  onToggleWheel: () => void;
  onToggleFeatureBar: () => void;
  onToggleMap: () => void;
}

/** 窗口显隐控制：地图按钮始终可点击，无任何门槛。 */
export default function WindowControls({
  wheelVisible,
  featureVisible,
  mapVisible,
  onToggleWheel,
  onToggleFeatureBar,
  onToggleMap,
}: WindowControlsProps) {
  const button = 'rounded border border-slate-600 px-3 py-1 text-xs text-slate-200';
  return (
    <div className="flex gap-2">
      <button type="button" className={button} onClick={onToggleWheel}>
        轮盘 {wheelVisible ? '收起' : '展开'}
      </button>
      <button type="button" className={button} onClick={onToggleFeatureBar}>
        功能条 {featureVisible ? '隐藏' : '显示'}
      </button>
      <button type="button" className={button} onClick={onToggleMap}>
        地图 {mapVisible ? '关闭' : '打开'}
      </button>
    </div>
  );
}
