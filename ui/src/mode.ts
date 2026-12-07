// 밝게/어둡게 전환(프레임워크 없이 쓰는 최소판). <html data-theme="light|dark">만 붙이고, 색은 theme.css가 바꾼다.
// 앱 진입 파일 맨 위에서 import 해 첫 화면을 그리기 전에 붙인다(깜빡임 방지).
export type Mode = 'light' | 'dark';
const KEY = 'app.mode';

function readSaved(): Mode {
  try {
    return localStorage.getItem(KEY) === 'dark' ? 'dark' : 'light';
  } catch {
    return 'light'; // 처음은 밝은 화면
  }
}

let current: Mode = readSaved();
const subs = new Set<(m: Mode) => void>();
document.documentElement.dataset.theme = current;

export function getMode(): Mode {
  return current;
}

export function setMode(mode: Mode) {
  current = mode;
  document.documentElement.dataset.theme = mode;
  try {
    localStorage.setItem(KEY, mode);
  } catch {
    /* 저장이 막혀도 켜 둔 동안은 바뀐 모드로 보인다 */
  }
  subs.forEach((fn) => fn(mode));
}

/** 메뉴 한 줄: 지금 모드의 반대로 바꾼다. 글은 '화면: 어둡게 보기' / '화면: 밝게 보기'. */
export function flipMode() {
  setMode(current === 'dark' ? 'light' : 'dark');
}

export function onModeChange(fn: (m: Mode) => void) {
  subs.add(fn);
  return () => subs.delete(fn);
}

// 다른 창(탭)에서 바꾼 것도 따라간다
window.addEventListener('storage', (e) => {
  if (e.key === KEY) setMode(readSaved());
});

/* React에서:
import { useSyncExternalStore } from 'react';
export const useMode = () => useSyncExternalStore((cb) => onModeChange(cb), getMode);
*/
