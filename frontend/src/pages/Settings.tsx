import { useState } from 'react';

import HotkeySettingsPanel from '../components/HotkeySettingsPanel';
import { isSoundEnabled, playSound, setSoundEnabled } from '../ui/sound';

/**
 * 设置页：只暴露本地开关与信息展示。
 * 不包含账号、会员、付费、订阅、自动更新检查或埋点开关。
 */

type ToggleKey = 'offlineData' | 'systemNotification' | 'emergencyStop' | 'sound';

const INITIAL: Record<ToggleKey, boolean> = {
  offlineData: true,
  systemNotification: true,
  emergencyStop: true,
  sound: true,
};

export default function Settings() {
  const [toggles, setToggles] = useState<Record<ToggleKey, boolean>>({
    ...INITIAL,
    sound: isSoundEnabled(),
  });

  const flip = (key: ToggleKey) =>
    setToggles((previous) => {
      const next = { ...previous, [key]: !previous[key] };
      if (key === 'sound') {
        setSoundEnabled(next.sound);
        if (next.sound) playSound('toggle');
      } else {
        playSound('toggle');
      }
      return next;
    });

  return (
    <section className="mx-auto max-w-2xl space-y-5 p-6">
      <header className="space-y-1">
        <h1 className="text-xl font-semibold">设置</h1>
        <p className="text-sm text-sub">所有配置只保存在本机数据目录，不联网同步。</p>
      </header>

      <ul className="space-y-2">
        {(
          [
            ['offlineData', '使用离线数据包', '地图与事件数据来自本地 JSON，可手动替换'],
            ['systemNotification', '系统通知', '运行结果通过系统原生通知提示'],
            ['emergencyStop', '全局急停（默认 CTRL+F12）', '任何自动化运行中都可立即停止；可在下方注册其他热键'],
            ['sound', '界面音效', '原创合成短音；关闭后不再播放'],
          ] as Array<[ToggleKey, string, string]>
        ).map(([key, label, hint]) => (
          <li
            key={key}
            className="flex items-start justify-between gap-4 rounded-lg border border-line p-3"
          >
            <div>
              <p className="text-sm">{label}</p>
              <p className="text-xs text-sub">{hint}</p>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={toggles[key]}
              onClick={() => flip(key)}
              className={`mt-1 h-6 w-11 rounded-full transition ${
                toggles[key] ? 'bg-accent' : 'bg-[#dfe5ee]'
              }`}
            >
              <span
                className={`block h-5 w-5 rounded-full bg-canvas transition ${
                  toggles[key] ? 'translate-x-5' : 'translate-x-0.5'
                }`}
              />
            </button>
          </li>
        ))}
      </ul>

      <HotkeySettingsPanel />

      <div className="rounded-lg border border-line p-3 text-sm text-sub">
        <p>更新方式：手动选择本地安装包，程序不会自动联网检查更新。</p>
        <p className="mt-1">合规声明：本工具完全离线，不采集数据、不提供交易与社区功能。</p>
      </div>
    </section>
  );
}
