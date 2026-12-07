// Rust 명령 부르기. 이름·모양은 app/src/gui.rs와 같다.
import { invoke as tauriInvoke } from '@tauri-apps/api/core';

// 개발 중 브라우저에서 열면(Tauri 밖) 가짜 자료로 화면만 보여 준다. 배포 빌드에서는 이 분기가 빠진다.
const inTauri = '__TAURI_INTERNALS__' in window;
function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (import.meta.env.DEV && !inTauri) return import('./mock.dev').then((m) => m.mockInvoke<T>(cmd, args));
  return tauriInvoke<T>(cmd, args);
}

export type Stage = 'delivered' | 'moving' | 'problem' | 'error';

export interface TrackEvent {
  date: string;
  time: string;
  location: string;
  status: string;
  detail: string;
}

export interface Track {
  rgist: string;
  ok: boolean;
  error: string;
  stage: Stage;
  status: string;
  /** '배달' | '수취인투함' | '' */
  deliveredHow: string;
  deliveredDate: string;
  /** 보낸 날(접수일) */
  sentDate: string;
  kind: string;
  sender: string;
  receiver: string;
  events: TrackEvent[];
  checkedAt: string;
}

export interface ListInfo {
  id: string;
  name: string;
  createdAt: string;
}

export interface Data {
  lists: ListInfo[];
  items: Item[];
  /** 마지막 [선택 조회]에서 고른 상태 */
  select: Label[];
  /** 최근 조회 기록(새것이 앞) */
  history: RefreshLog[];
  /** 자동 조회 설정 */
  auto: AutoSetting;
}

export interface AutoSetting {
  enabled: boolean;
  /** 간격(분) */
  minutes: number;
  /** 처리단계가 바뀐 건이 있으면 Windows 알림 */
  notify: boolean;
}

export const AUTO_DEFAULT: AutoSetting = { enabled: false, minutes: 60, notify: true };

export interface Change {
  rgist: string;
  list: string;
  receiver: string;
  from: string;
  to: string;
  detail: string;
}

export interface RefreshLog {
  at: string;
  total: number;
  changes: Change[];
}

export interface Added {
  list: string;
  added: string[];
  already: string[];
  data: Data;
}

export interface Item {
  rgist: string;
  list: string;
  /** 수취인(사람이 넣은 이름) */
  receiver: string;
  memo: string;
  addedAt: string;
  last: Track | null;
}

export interface Info {
  version: string;
  keySet: boolean;
  keyMasked: string;
  /** 배포판에 넣은 기본 키를 쓰는 중 */
  builtIn: boolean;
  dataDir: string;
}

export interface Summary {
  output: string;
  total: number;
  counts: Record<string, number>;
}

export interface Progress {
  done: number;
  total: number;
}

/** 화면·엑셀에 같은 이름을 쓴다(Rust Track::stage_label과 같음). */
export type Label = '배달완료-배달' | '배달완료-수취인투함' | '배송중' | '미배달·반송' | '조회 실패' | '미조회';

export function labelOf(t: Track | null | undefined): Label {
  if (!t) return '미조회';
  switch (t.stage) {
    case 'delivered':
      return t.deliveredHow === '수취인투함' ? '배달완료-수취인투함' : '배달완료-배달';
    case 'moving':
      return '배송중';
    case 'problem':
      return '미배달·반송';
    default:
      return '조회 실패';
  }
}

/** 배지 꾸밈(theme.css의 .badge + 이 앱의 추가 색) */
export const BADGE: Record<Label, string> = {
  '배달완료-배달': 'badge sm done',
  '배달완료-수취인투함': 'badge sm drop',
  배송중: 'badge sm run',
  '미배달·반송': 'badge sm warn',
  '조회 실패': 'badge sm bad',
  미조회: 'badge sm',
};

export const LABELS: Label[] = ['배달완료-배달', '배달완료-수취인투함', '배송중', '미배달·반송', '조회 실패', '미조회'];

/** 우편 접수일: 처리 단계에 '접수'가 있으면 그날, 없으면 첫 단계의 날 */
export function acceptDate(t: Track | null | undefined) {
  if (t?.sentDate) return t.sentDate;
  if (!t?.events.length) return '';
  return (t.events.find((e) => e.status.includes('접수')) ?? t.events[0]).date;
}

export function fmtNo(n: string) {
  return n.length === 13 ? `${n.slice(0, 7)}-${n.slice(7)}` : n;
}

export const api = {
  info: () => invoke<Info>('get_info'),
  setKey: (key: string) => invoke<Info>('set_key', { key }),
  clearKey: () => invoke<Info>('clear_key'),
  data: () => invoke<Data>('get_data'),
  add: (text: string, receiver: string, memo: string, list: string) => invoke<Added>('add_items', { text, receiver, memo, list }),
  updateItem: (rgist: string, newRgist: string, receiver: string, memo: string) => invoke<Data>('update_item', { rgist, newRgist, receiver, memo }),
  remove: (rgists: string[]) => invoke<Data>('remove_items', { rgists }),
  move: (rgists: string[], list: string) => invoke<Data>('move_items', { rgists, list }),
  setMemo: (rgist: string, memo: string) => invoke<Data>('set_memo', { rgist, memo }),
  createList: (name: string) => invoke<{ id: string; data: Data }>('create_list', { name }),
  renameList: (id: string, name: string) => invoke<Data>('rename_list', { id, name }),
  deleteList: (id: string) => invoke<Data>('delete_list', { id }),
  setSelect: (labels: Label[]) => invoke<void>('set_select', { labels }),
  setAuto: (a: AutoSetting) => invoke<Data>('set_auto', { enabled: a.enabled, minutes: a.minutes, notify: a.notify }),
  refresh: (rgists: string[]) => invoke<Data>('refresh', { rgists }),
  importExcel: (path: string, name: string) => invoke<Added>('import_excel', { path, name }),
  batch: (path: string) => invoke<Summary>('batch', { path }),
  peek: (path: string) => invoke<number>('peek_excel', { path }),
  template: (path: string) => invoke<void>('make_template', { path }),
  exportItems: (path: string, rgists: string[]) => invoke<Summary>('export_items', { path, rgists }),
  reveal: (path: string) => invoke<void>('reveal', { path }),
};

export function errText(e: unknown) {
  return typeof e === 'string' ? e : e instanceof Error ? e.message : String(e);
}
