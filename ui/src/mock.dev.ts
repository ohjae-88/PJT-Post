// 개발 전용: 브라우저(npm run dev)에서 화면만 볼 때 Rust 명령 대신 가짜 자료를 돌려준다. 배포 빌드에는 들어가지 않는다.
import type { Data, Item, Track } from './api';

const ev = (date: string, time: string, location: string, status: string, detail = '') => ({ date, time, location, status, detail });
const tr = (rgist: string, stage: Track['stage'], how: string, events: Track['events'], receiver: string, error = ''): Track => ({
  rgist, ok: stage !== 'error', error, stage, status: events.at(-1)?.status ?? '', deliveredHow: how, sentDate: '', deliveredDate: stage === 'delivered' ? events.at(-1)!.date : '',
  kind: '선택등기 통상', sender: '테스트상사', receiver, events, checkedAt: '2026-12-01 21:40',
});
const base = [ev('2026.11.27', '14:05', '강남우체국', '접수'), ev('2026.11.28', '06:10', '서울우편집중국', '발송')];
const items: Item[] = [
  { rgist: '9876543210000', list: 'a', receiver: '홍길동', memo: '', addedAt: '', last: tr('9876543210000', 'delivered', '수취인투함', [...base, ev('2026.11.29', '11:20', '서초우체국', '배달완료', '수취인투함')], '홍*동') },
  { rgist: '9876543210001', list: 'a', receiver: '김철수', memo: '', addedAt: '', last: tr('9876543210001', 'delivered', '배달', [...base, ev('2026.11.29', '13:02', '서초우체국', '배달완료', '본인')], '김*수') },
  { rgist: '9876543210002', list: 'a', receiver: '이영희', memo: '', addedAt: '', last: tr('9876543210002', 'moving', '', [...base, ev('2026.11.29', '08:40', '서초우체국', '배달준비')], '이*희') },
  { rgist: '9876543210003', list: 'b', receiver: '박민수', memo: '', addedAt: '', last: tr('9876543210003', 'problem', '', [...base, ev('2026.11.30', '15:00', '서초우체국', '미배달', '수취인불명')], '박*수') },
  { rgist: '9876543210004', list: 'b', receiver: '정다은', memo: '', addedAt: '', last: null },
];
let data: Data = { lists: [{ id: 'a', name: '12월 발송분', createdAt: '' }, { id: 'b', name: '11월 고지서', createdAt: '' }], items, select: ['배송중', '미배달·반송'], history: [
  { at: '2026-12-01 21:40', total: 5, changes: [
    { rgist: '9876543210000', list: 'a', receiver: '홍길동', from: '배송중', to: '배달완료-수취인투함', detail: '배달완료 (수취인투함) · 서초우체국 · 2026.11.29 11:20' },
    { rgist: '9876543210003', list: 'b', receiver: '박민수', from: '배송중', to: '미배달·반송', detail: '미배달 (수취인불명) · 서초우체국 · 2026.11.30 15:00' },
  ] },
], auto: { enabled: false, minutes: 60, notify: true } };

export async function mockInvoke<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  const r = (v: unknown) => v as T;
  switch (cmd) {
    case 'get_info':
      return r({ version: '1.0.0', keySet: true, keyMasked: 'abcd••••••wxyz', builtIn: false, dataDir: '' });
    case 'get_data':
      return r(data);
    case 'set_select':
      data = { ...data, select: args.labels as Data['select'] };
      return r(undefined);
    case 'set_auto':
      data = { ...data, auto: { enabled: !!args.enabled, minutes: Number(args.minutes), notify: !!args.notify } };
      return r(data);
    case 'rename_list':
      data = { ...data, lists: data.lists.map((l) => (l.id === args.id ? { ...l, name: String(args.name) } : l)) };
      return r(data);
    case 'refresh':
      return r(data);
    default:
      return r(data);
  }
}
