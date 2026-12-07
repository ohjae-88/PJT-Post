// 화면 배율: Ctrl+휠, Ctrl + / Ctrl - / Ctrl 0. 고른 배율은 기억해 다음 실행에도 그대로.
import { getCurrentWebview } from '@tauri-apps/api/webview';

const KEY = 'app.zoom';
const MIN = 0.5;
const MAX = 2;
const STEP = 0.1;

let level = (() => {
  const v = Number(localStorage.getItem(KEY));
  return v >= MIN && v <= MAX ? v : 1;
})();
const subs = new Set<(z: number) => void>();

const inTauri = '__TAURI_INTERNALS__' in window;

function apply() {
  if (inTauri) {
    getCurrentWebview().setZoom(level).catch(() => {});
  } else {
    // 개발 중 브라우저에서만: CSS 배율로 흉내
    (document.documentElement.style as CSSStyleDeclaration & { zoom: string }).zoom = String(level);
  }
}

export function getZoom() {
  return level;
}

export function setZoom(z: number) {
  level = Math.round(Math.min(MAX, Math.max(MIN, z)) * 100) / 100;
  localStorage.setItem(KEY, String(level));
  apply();
  subs.forEach((fn) => fn(level));
}

export function onZoom(fn: (z: number) => void) {
  subs.add(fn);
  return () => {
    subs.delete(fn);
  };
}

/** 앱 시작 때 한 번 */
export function installZoom() {
  apply();
  window.addEventListener(
    'wheel',
    (e) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      setZoom(level + (e.deltaY < 0 ? STEP : -STEP));
    },
    { passive: false },
  );
  window.addEventListener('keydown', (e) => {
    if (!e.ctrlKey || e.altKey) return;
    if (e.key === '=' || e.key === '+') setZoom(level + STEP);
    else if (e.key === '-' || e.key === '_') setZoom(level - STEP);
    else if (e.key === '0') setZoom(1);
    else return;
    e.preventDefault();
  });
}
