/**
 * 界面音效：全部为程序合成的原创短音（public/sounds/*.wav），不含任何采样素材。
 * 开关保存在 localStorage，遵循 prefers-reduced-motion 之外的独立设置。
 */

export type SoundName = 'click' | 'toggle' | 'success' | 'error' | 'start';

const STORAGE_KEY = 'anhei.sound.enabled';

const cache = new Map<SoundName, HTMLAudioElement>();

function enabled(): boolean {
  try {
    return window.localStorage.getItem(STORAGE_KEY) !== 'off';
  } catch {
    return true;
  }
}

export function setSoundEnabled(value: boolean): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, value ? 'on' : 'off');
  } catch {
    // 隐私模式下忽略
  }
}

export function isSoundEnabled(): boolean {
  return enabled();
}

export function playSound(name: SoundName): void {
  if (!enabled()) return;
  try {
    let audio = cache.get(name);
    if (!audio) {
      audio = new Audio(`/sounds/${name}.wav`);
      audio.preload = 'auto';
      audio.volume = 0.5;
      cache.set(name, audio);
    }
    audio.currentTime = 0;
    void audio.play().catch(() => undefined);
  } catch {
    // 音频不可用时静默降级，不影响功能
  }
}
