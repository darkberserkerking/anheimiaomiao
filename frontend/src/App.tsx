import { useCallback, useEffect, useState } from 'react';

import { health, macroStop } from './api/bridge';
import { invoke } from './api/invoke';
import { emitLocal, EVENT_APP_READY } from './api/events';
import type { AppMetadata } from './api/types';
import Sidebar, { type ViewId } from './components/Sidebar';
import AIAssistant from './pages/AIAssistant';
import AntiCensor from './pages/AntiCensor';
import Clicker from './pages/Clicker';
import Events from './pages/Events';
import Home from './pages/Home';
import Loot from './pages/Loot';
import MacroWorkbench from './pages/MacroWorkbench';
import MagicBox from './pages/MagicBox';
import Settings from './pages/Settings';
import Toolbox from './pages/Toolbox';
import DamageCompare from './pages/DamageCompare';
import Paragon from './pages/Paragon';
import { CapturePanel, NotifyPanel } from './pages/ToolPages';
import WorkflowEditor from './pages/WorkflowEditor';
import WorldMap from './pages/WorldMap';
import { ToastProvider, useToast } from './ui/Toast';
import { playSound } from './ui/sound';
import zhCN from './i18n/zh-CN.json';

const fallbackMetadata: AppMetadata = {
  name: '暗黑喵喵',
  version: '0.1.0',
  mode: 'local-offline',
};

const TITLES: Record<ViewId, string> = {
  home: '功能中心',
  macro: '按键宏',
  loot: '战利品',
  toolbox: '工具箱',
  workflow: '工作流',
  magicbox: '魔盒助手',
  paragon: '自动巅峰盘',
  map: '地图导航',
  events: '世界事件提醒',
  damage: '装备伤害对比',
  notify: '消息通知',
  capture: '截图 / 录屏',
  clicker: '鼠标连点器',
  anticensor: '国服一键反和谐',
  ai: 'AI 助手',
  settings: '设置',
};

const NAV_ORDER: ViewId[] = ['macro', 'loot', 'toolbox', 'workflow'];

function Shell() {
  const [metadata, setMetadata] = useState<AppMetadata>(fallbackMetadata);
  const [view, setView] = useState<ViewId>('home');
  const [bridge, setBridge] = useState<'checking' | 'online' | 'offline'>('checking');
  const toast = useToast();

  useEffect(() => {
    let active = true;
    void invoke<AppMetadata>('app_metadata').then((value) => {
      if (active) setMetadata(value);
    });
    emitLocal(EVENT_APP_READY, { view: 'main' });
    void health()
      .then((result) => {
        if (active) setBridge(result.ok ? 'online' : 'offline');
      })
      .catch(() => {
        if (active) setBridge('offline');
      });
    return () => {
      active = false;
    };
  }, []);

  const navigate = useCallback((next: ViewId) => {
    setView(next);
    playSound('click');
  }, []);

  // 键盘：CTRL+F12 全局急停；CTRL+1~4 切换主入口
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.ctrlKey && event.key === 'F12') {
        event.preventDefault();
        void macroStop()
          .then(() => toast.push('已触发急停：宏与点击全部停止', 'success'))
          .catch(() => toast.push('急停请求失败：本地桥未连接', 'error'));
        return;
      }
      if (event.ctrlKey && /^[1-4]$/.test(event.key)) {
        event.preventDefault();
        navigate(NAV_ORDER[Number(event.key) - 1]);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [navigate, toast]);

  const content = (() => {
    switch (view) {
      case 'macro':
        return <MacroWorkbench />;
      case 'loot':
        return <Loot />;
      case 'toolbox':
        return <Toolbox onSelect={navigate} />;
      case 'workflow':
        return <WorkflowEditor />;
      case 'magicbox':
        return <MagicBox />;
      case 'paragon':
        return <Paragon />;
      case 'map':
        return <WorldMap />;
      case 'events':
        return <Events />;
      case 'damage':
        return <DamageCompare />;
      case 'notify':
        return <NotifyPanel />;
      case 'capture':
        return <CapturePanel />;
      case 'clicker':
        return <Clicker />;
      case 'anticensor':
        return <AntiCensor />;
      case 'ai':
        return <AIAssistant />;
      case 'settings':
        return <Settings />;
      default:
        return <Home onSelect={navigate} />;
    }
  })();

  const bridgeLabel =
    bridge === 'online' ? '本地桥已连接' : bridge === 'checking' ? '检测本地桥…' : '本地桥未连接';
  const bridgeDot =
    bridge === 'online' ? 'bg-[#2fb673]' : bridge === 'checking' ? 'bg-[#e8b23a]' : 'bg-[#c3cbd8]';

  return (
    <div className="flex h-screen bg-canvas text-ink">
      <Sidebar current={view} onSelect={navigate} />
      <div className="flex min-w-0 flex-1 flex-col">
        <header className="flex items-center gap-3 border-b border-line bg-surface px-6 py-3">
          <span className="text-[16px] font-semibold text-ink">{zhCN.app.title}</span>
          <span className="text-[12.5px] text-sub">{TITLES[view]}</span>
          <div className="ml-auto flex items-center gap-2 text-[11.5px]">
            <span className="flex items-center gap-1.5 rounded-full border border-line px-2.5 py-1 text-sub">
              <span
                className={`h-1.5 w-1.5 rounded-full ${bridgeDot} ${bridge === 'online' ? 'live-dot' : ''}`}
              />
              {bridgeLabel}
            </span>
            <span className="rounded-full border border-line px-2.5 py-1 text-sub">{metadata.mode}</span>
            <span className="rounded-full border border-line px-2.5 py-1 text-sub">v{metadata.version}</span>
          </div>
        </header>

        <main key={view} className="page-enter min-w-0 flex-1 overflow-auto">
          {content}
        </main>

        <footer className="flex items-center gap-3 border-t border-line bg-surface px-6 py-2 text-[11.5px] text-[#98a1b0]">
          <span>{zhCN.footer.notice}</span>
          <span className="ml-auto">CTRL+F12 急停 · CTRL+1~4 切换</span>
        </footer>
      </div>
    </div>
  );
}

export default function App() {
  return (
    <ToastProvider>
      <Shell />
    </ToastProvider>
  );
}
