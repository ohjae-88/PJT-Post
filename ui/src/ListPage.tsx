import { useEffect, useMemo, useRef, useState } from 'react';
import type { InputRef, MenuProps } from 'antd';
import { PlusOutlined } from '@ant-design/icons';
import { App as AntApp, Checkbox, Drawer, Dropdown, Input, Modal, Popover, Progress as Bar, Select, Switch, Table, Timeline, Tooltip } from 'antd';
import { HeaderCell, useColLayout, type ColDef } from './colLayout';
import { ChangeLog, drawReport, StatusBoard, tally, useCopyReport } from './Summary';
import { listen } from '@tauri-apps/api/event';
import { open as openFile, save } from '@tauri-apps/plugin-dialog';
import { isPermissionGranted, requestPermission, sendNotification } from '@tauri-apps/plugin-notification';
import { acceptDate, api, AUTO_DEFAULT, BADGE, errText, fmtNo, LABELS, labelOf, type AutoSetting, type Change, type Data, type Item, type Label, type Progress } from './api';

/** 통합 보기(모든 목록) */
const ALL = '__all__';
const VIEW_KEY = 'post.view';

const EMPTY: Data = { lists: [], items: [], select: [], history: [], auto: AUTO_DEFAULT };

/** 자동 조회 간격(분) */
const AUTO_STEPS = [10, 30, 60, 120, 240, 480];
const fmtMin = (m: number) => (m % 60 === 0 ? `${m / 60}시간` : `${m}분`);
/** 자동 조회가 실패했을 때 다시 해 보기까지 기다리는 시간 */
const AUTO_RETRY_MS = 10 * 60_000;

/** 검색어가 이 건에 맞는지(등기번호·수취인·메모·목록 이름·보낸 분·받는 분·마지막 위치) */
function matches(it: Item, raw: string, list: string) {
  if (!raw) return true;
  const digits = raw.replace(/[-\s]/g, '');
  const hay = [it.rgist, it.receiver, it.memo, list, it.last?.receiver, it.last?.sender, it.last?.events.at(-1)?.location].join(' ').toLowerCase();
  return hay.includes(raw) || (digits.length > 0 && /^\d+$/.test(digits) && it.rgist.includes(digits));
}

/** 처리단계가 바뀐 건을 Windows 알림으로 알린다 */
async function notifyChanges(changes: Change[]) {
  if (!changes.length) return;
  const done = changes.filter((c) => c.to.startsWith('배달완료')).length;
  const bad = changes.filter((c) => c.to === '미배달·반송');
  const rest = changes.length - done - bad.length;
  const names = bad.map((c) => c.receiver || fmtNo(c.rgist)).slice(0, 3).join(', ');
  const body = [
    done && `배달완료 ${done}건`,
    bad.length && `미배달·반송 ${bad.length}건${names ? ` (${names}${bad.length > 3 ? ' 외' : ''})` : ''}`,
    rest && `기타 ${rest}건`,
  ]
    .filter(Boolean)
    .join(' · ');
  try {
    let ok = await isPermissionGranted();
    if (!ok) ok = (await requestPermission()) === 'granted';
    if (ok) sendNotification({ title: `등기 ${changes.length}건의 처리단계가 바뀌었습니다`, body });
  } catch {
    // 알림을 못 띄워도 조회 결과는 화면에 남는다
  }
}

export function ListPage({ keySet, onNeedKey }: { keySet: boolean; onNeedKey: () => void }) {
  const { message, modal } = AntApp.useApp();
  const [data, setData] = useState<Data>(EMPTY);
  const [view, setView] = useState<string>(() => localStorage.getItem(VIEW_KEY) ?? ALL);
  const [text, setText] = useState('');
  const [memo, setMemo] = useState('');
  const [recv, setRecv] = useState('');
  const [edit, setEdit] = useState<Item | null>(null);
  const [target, setTarget] = useState<string>('');
  const [q, setQ] = useState('');
  /** 접수일 거르기(없으면 전체) */
  const [acc, setAcc] = useState<string | null>(null);
  /** 집계표에서 누른 처리단계(없으면 전체) */
  const [filter, setFilter] = useState<Label[] | null>(null);
  const [logPick, setLogPick] = useState(0);
  const copyReport = useCopyReport();
  const [picked, setPicked] = useState<string[]>([]);
  const [prog, setProg] = useState<Progress | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const [selOpen, setSelOpen] = useState(false);
  const [sel, setSel] = useState<Label[]>([]);
  const [editing, setEditing] = useState<string | null>(null);

  useEffect(() => {
    api.data().then(setData).catch((e) => message.error(errText(e)));
    const un = listen<Progress>('refresh-progress', (e) => setProg(e.payload));
    return () => {
      un.then((f) => f());
    };
  }, [message]);

  // 지운 목록을 보고 있었으면 통합으로
  useEffect(() => {
    if (view !== ALL && data.lists.length && !data.lists.some((l) => l.id === view)) setView(ALL);
  }, [data.lists, view]);
  useEffect(() => {
    localStorage.setItem(VIEW_KEY, view);
    setPicked([]);
  }, [view]);

  const lists = data.lists;
  const listName = (id: string) => lists.find((l) => l.id === id)?.name ?? '';
  const inView = useMemo(() => (view === ALL ? data.items : data.items.filter((i) => i.list === view)), [data.items, view]);
  const addTo = view !== ALL ? view : target || lists[0]?.id || '';

  const t = useMemo(() => tally(inView.map((i) => labelOf(i.last))), [inView]);
  const byLabel = t.by;
  const inScope = (c: Change) => view === ALL || c.list === view;
  const copyImage = () =>
    copyReport(() => {
      const log = data.history[logPick];
      return drawReport({ scope: view === ALL ? '통합 (모든 목록)' : listName(view), t, log, changes: log ? log.changes.filter(inScope) : [] });
    });

  // 조회가 끝나면 변경 내역은 최근 것으로
  useEffect(() => setLogPick(0), [data.history.length, data.history[0]?.at]); // eslint-disable-line react-hooks/exhaustive-deps

  // 접수일 목록(최근 날 먼저) · 날마다 건수
  const accDates = useMemo(() => {
    const m = new Map<string, number>();
    for (const it of inView) {
      const d = acceptDate(it.last);
      m.set(d, (m.get(d) ?? 0) + 1);
    }
    return [...m.entries()].sort((a, b) => (a[0] === '' ? 1 : b[0] === '' ? -1 : b[0].localeCompare(a[0])));
  }, [inView]);
  useEffect(() => {
    if (acc !== null && !accDates.some(([d]) => d === acc)) setAcc(null);
  }, [accDates, acc]);

  const shown = useMemo(() => {
    const raw = q.trim().toLowerCase();
    return inView.filter((it) => {
      if (filter && !filter.includes(labelOf(it.last))) return false;
      if (acc !== null && acceptDate(it.last) !== acc) return false;
      return matches(it, raw, listName(it.list));
    });
  }, [inView, filter, acc, q]); // eslint-disable-line react-hooks/exhaustive-deps

  // 한 목록을 보면서 검색할 때, 다른 목록에서 맞는 건 수
  const otherHits = useMemo(() => {
    const raw = q.trim().toLowerCase();
    if (view === ALL || !raw) return 0;
    return data.items.filter((it) => it.list !== view && matches(it, raw, listName(it.list))).length;
  }, [data.items, view, q]); // eslint-disable-line react-hooks/exhaustive-deps

  // Ctrl+F: 검색 칸으로
  const searchRef = useRef<InputRef>(null);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
        e.preventDefault();
        searchRef.current?.focus({ cursor: 'all' });
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  /** 조회 중이면 다른 조회(특히 자동 조회)가 끼어들지 않게 */
  const busyRef = useRef(false);
  const run = async (rgists: string[], what: string, opt: { silent?: boolean } = {}): Promise<Data | null> => {
    if (!keySet) {
      if (!opt.silent) onNeedKey();
      return null;
    }
    if (!rgists.length) {
      if (!opt.silent) message.info('조회할 등기가 없습니다');
      return null;
    }
    if (busyRef.current) return null;
    busyRef.current = true;
    setProg({ done: 0, total: rgists.length });
    try {
      const d = await api.refresh(rgists);
      setData(d);
      const fails = d.items.filter((i) => rgists.includes(i.rgist) && i.last && !i.last.ok).length;
      if (opt.silent) {
        const n = d.history[0]?.changes.length ?? 0;
        if (n) message.info(`${what}: ${rgists.length}건 중 ${n}건의 처리단계가 바뀌었습니다`);
      } else if (fails) message.warning(`${what} ${rgists.length}건을 마쳤습니다. ${fails}건은 조회에 실패했습니다`);
      else message.success(`${what} ${rgists.length}건을 마쳤습니다`);
      return d;
    } catch (e) {
      message.error(`${opt.silent ? `${what}: ` : ''}${errText(e)}`);
      return null;
    } finally {
      busyRef.current = false;
      setProg(null);
    }
  };

  // ───── 자동 조회 ─────
  // 마지막 조회(손으로 한 것 포함) 뒤 정한 간격이 지나면, 모든 목록에서 배달완료가 아닌 건을 다시 조회한다.
  const auto: AutoSetting = data.auto ?? AUTO_DEFAULT;
  const lastAt = data.history[0]?.at;
  const startedAt = useRef(Date.now());
  const nextAt = useMemo(() => {
    if (!auto.enabled) return null;
    const last = lastAt ? new Date(lastAt.replace(' ', 'T')).getTime() : NaN;
    return (Number.isFinite(last) ? last : startedAt.current) + auto.minutes * 60_000;
  }, [auto.enabled, auto.minutes, lastAt]);
  const latest = useRef({ data, run });
  latest.current = { data, run };
  const lastTry = useRef(0);
  useEffect(() => {
    if (nextAt === null || !keySet) return;
    const tick = async () => {
      const now = Date.now();
      if (now < nextAt || busyRef.current || now - lastTry.current < AUTO_RETRY_MS) return;
      lastTry.current = now;
      const { data: cur, run: go } = latest.current;
      const targets = cur.items.filter((i) => !labelOf(i.last).startsWith('배달완료')).map((i) => i.rgist);
      const d = await go(targets, '자동 조회', { silent: true });
      if (d && d.auto.notify) notifyChanges(d.history[0]?.changes ?? []);
    };
    tick();
    const id = window.setInterval(tick, 30_000);
    return () => window.clearInterval(id);
  }, [nextAt, keySet]);
  const [autoOpen, setAutoOpen] = useState(false);
  const saveAuto = (a: AutoSetting) => {
    setData((d) => ({ ...d, auto: a }));
    api.setAuto(a).then(setData).catch((e) => message.error(errText(e)));
  };
  const autoTargets = data.items.filter((i) => !labelOf(i.last).startsWith('배달완료')).length;
  const nextText = nextAt === null ? '' : nextAt <= Date.now() ? '곧' : new Date(nextAt).toLocaleTimeString('ko-KR', { hour: '2-digit', minute: '2-digit' });

  const runAll = () => run(inView.map((i) => i.rgist), '전체 조회');
  const openSelect = (v: boolean) => {
    if (v) setSel(data.select.length ? data.select : ['배송중', '미배달·반송', '조회 실패', '미조회']);
    setSelOpen(v);
  };
  const DEFAULT_SEL: Label[] = ['배송중', '미배달·반송', '조회 실패', '미조회'];
  /** 기억해 둔 선택 조회 단계 */
  const savedSel: Label[] = data.select.length ? data.select : DEFAULT_SEL;
  const countOf = (ls: Label[]) => inView.filter((i) => ls.includes(labelOf(i.last))).length;
  const saveSel = (ls: Label[]) => {
    setData((d) => ({ ...d, select: ls }));
    api.setSelect(ls).catch(() => {});
  };
  /** [선택 조회]: 기억해 둔 단계 그대로 바로 조회 */
  const runSaved = () => run(inView.filter((i) => savedSel.includes(labelOf(i.last))).map((i) => i.rgist), '선택 조회');
  /** ▼ 카드의 [n건 조회]: 고른 것을 기억하고 조회 */
  const runSelect = async () => {
    setSelOpen(false);
    saveSel(sel);
    run(inView.filter((i) => sel.includes(labelOf(i.last))).map((i) => i.rgist), '선택 조회');
  };
  const selCount = countOf(sel);
  const [tipOpen, setTipOpen] = useState(false);

  const add = async () => {
    if (!addTo) return;
    try {
      const r = await api.add(text, recv, memo, addTo);
      setData(r.data);
      setText('');
      setRecv('');
      const where = listName(addTo);
      if (r.already.length) {
        const others = r.data.items.filter((i) => r.already.includes(i.rgist)).map((i) => listName(i.list));
        message.warning(`${where}에 ${r.added.length}건 등록 · ${r.already.length}건은 이미 등록됨(${[...new Set(others)].join(', ')})`);
      } else message.success(`${where}에 ${r.added.length}건 등록`);
      if (r.added.length && keySet) run(r.added, '새로 넣은 것 조회');
    } catch (e) {
      message.error(errText(e));
    }
  };

  const newList = () => {
    let name = '';
    modal.confirm({
      title: '새 목록',
      icon: null,
      content: <Input autoFocus placeholder="예: 11월 고지서 발송분" onChange={(e) => (name = e.target.value)} />,
      okText: '만들기',
      cancelText: '그만두기',
      onOk: async () => {
        try {
          const r = await api.createList(name);
          setData(r.data);
          setView(r.id);
        } catch (e) {
          message.error(errText(e));
          throw e;
        }
      },
    });
  };

  const rename = async (id: string, name: string) => {
    setEditing(null);
    if (!name.trim() || name.trim() === listName(id)) return;
    try {
      setData(await api.renameList(id, name));
    } catch (e) {
      message.error(errText(e));
    }
  };

  const delList = (id: string) => {
    const n = data.items.filter((i) => i.list === id).length;
    modal.confirm({
      title: `'${listName(id)}' 목록을 지울까요?`,
      content: n ? `안에 있는 등기 ${n}건과 조회 기록도 함께 지워집니다. 남기려면 먼저 다른 목록으로 옮기세요.` : '빈 목록입니다.',
      okText: '지우기',
      cancelText: '그만두기',
      okButtonProps: { danger: true },
      onOk: async () => {
        try {
          setData(await api.deleteList(id));
          setView(ALL);
        } catch (e) {
          message.error(errText(e));
        }
      },
    });
  };

  const fromExcel = async () => {
    const p = await openFile({ multiple: false, filters: [{ name: '엑셀', extensions: ['xlsx', 'xlsm', 'xls'] }] });
    if (typeof p !== 'string') return;
    const base = (p.split(/[\\/]/).pop() ?? '').replace(/\.[^.]+$/, '');
    try {
      const r = await api.importExcel(p, base);
      setData(r.data);
      setView(r.list);
      message.success(`'${base}' 목록에 ${r.added.length}건 등록${r.already.length ? ` · ${r.already.length}건은 이미 다른 목록에 있음` : ''}`);
      if (r.added.length && keySet) run(r.added, '새로 넣은 것 조회');
    } catch (e) {
      message.error(errText(e));
    }
  };

  const remove = () =>
    modal.confirm({
      title: `${picked.length}건을 목록에서 뺄까요?`,
      content: '조회 기록도 함께 지워집니다. 우체국 쪽에는 아무 영향이 없습니다.',
      okText: '빼기',
      cancelText: '그만두기',
      okButtonProps: { danger: true },
      onOk: async () => {
        setData(await api.remove(picked));
        setPicked([]);
      },
    });

  const move = async (to: string) => {
    try {
      setData(await api.move(picked, to));
      message.success(`${picked.length}건을 '${listName(to)}'(으)로 옮겼습니다`);
      setPicked([]);
    } catch (e) {
      message.error(errText(e));
    }
  };

  const exportXlsx = async () => {
    const stamp = new Date().toISOString().slice(0, 10).replace(/-/g, '');
    const title = view === ALL ? '등기_통합' : listName(view).replace(/[\\/:*?"<>|]/g, '_');
    const path = await save({ defaultPath: `${title}_${stamp}.xlsx`, filters: [{ name: '엑셀', extensions: ['xlsx'] }] });
    if (!path) return;
    try {
      const s = await api.exportItems(path, shown.map((i) => i.rgist));
      message.success({ content: <span>{s.total}건을 엑셀로 저장했습니다. <a onClick={() => api.reveal(s.output)}>폴더 열기</a></span>, duration: 6 });
    } catch (e) {
      message.error(errText(e));
    }
  };

  // ───── 등록 목록 우클릭 메뉴 ─────
  const idsOf = (id: string) => (id === ALL ? data.items : data.items.filter((i) => i.list === id)).map((i) => i.rgist);
  const exportList = async (id: string) => {
    const stamp = new Date().toISOString().slice(0, 10).replace(/-/g, '');
    const name = id === ALL ? '등기_통합' : listName(id).replace(/[\\/:*?"<>|]/g, '_');
    const path = await save({ defaultPath: `${name}_${stamp}.xlsx`, filters: [{ name: '엑셀', extensions: ['xlsx'] }] });
    if (!path) return;
    try {
      const s = await api.exportItems(path, idsOf(id));
      message.success({ content: <span>{s.total}건을 엑셀로 저장했습니다. <a onClick={() => api.reveal(s.output)}>폴더 열기</a></span>, duration: 6 });
    } catch (e) {
      message.error(errText(e));
    }
  };
  const listMenu = (id: string): MenuProps => {
    const n = idsOf(id).length;
    const items: MenuProps['items'] = [
      { key: 'view', label: id === ALL ? '통합 목록 보기' : '이 목록 보기', disabled: view === id },
      { key: 'run', label: `전체 조회 (${n}건)`, disabled: !n || !!prog },
      { key: 'export', label: '엑셀 내보내기', disabled: !n },
      { type: 'divider' },
      { key: 'new', label: '새 목록 추가' },
      { key: 'excel', label: '엑셀에서 목록 만들기' },
    ];
    if (id !== ALL) {
      items.push(
        { type: 'divider' },
        { key: 'rename', label: '이름 고치기' },
        { key: 'delete', label: '목록 지우기', danger: true, disabled: lists.length <= 1 },
      );
    }
    return {
      items,
      onClick: ({ key }) => {
        if (key === 'view') setView(id);
        else if (key === 'run') run(idsOf(id), '전체 조회');
        else if (key === 'export') exportList(id);
        else if (key === 'new') newList();
        else if (key === 'excel') fromExcel();
        else if (key === 'rename') setEditing(id);
        else if (key === 'delete') delList(id);
      },
    };
  };
  const sideMenu: MenuProps = {
    items: [
      { key: 'new', label: '새 목록 추가' },
      { key: 'excel', label: '엑셀에서 목록 만들기' },
    ],
    onClick: ({ key }) => (key === 'new' ? newList() : fromExcel()),
  };

  // 순번: 보는 목록(또는 통합) 안에서 등록한 차례
  const seq = useMemo(() => new Map(inView.map((it, i) => [it.rgist, i + 1])), [inView]);
  const lastEv = (it: Item) => it.last?.events.at(-1);
  // 처리단계·처리상세 칸을 누르면 등기번호와 같은 처리 이력 창
  const openCell = (it: Item) => ({ onClick: () => setOpen(it.rgist), className: 'cell-open', title: '눌러서 처리 이력 보기' });
  const defs: ColDef<Item>[] = [
    { key: 'seq', title: '순번', width: 60, align: 'right', render: (_, it) => <span className="faint mono">{seq.get(it.rgist)}</span>, sorter: (a, b) => (seq.get(a.rgist) ?? 0) - (seq.get(b.rgist) ?? 0) },
    { key: 'accept', title: '접수일', width: 100, render: (_, it) => <span className="mono">{acceptDate(it.last)}</span>, sorter: (a, b) => acceptDate(a.last).localeCompare(acceptDate(b.last)) },
    { key: 'receiver', title: '수취인', width: 100, ellipsis: true, render: (_, it) => it.receiver || <span className="faint">{it.last?.receiver}</span>, sorter: (a, b) => (a.receiver || '').localeCompare(b.receiver || '') },
    {
      key: 'stage',
      title: '처리단계',
      width: 160,
      render: (_, it) => {
        const l = labelOf(it.last);
        return (
          <span className={BADGE[l]} title={it.last?.ok === false ? it.last.error : it.last?.status}>
            {l}
          </span>
        );
      },
      sorter: (a, b) => labelOf(a.last).localeCompare(labelOf(b.last)),
      onCell: openCell,
    },
    {
      key: 'detail',
      title: '처리상세',
      width: 260,
      ellipsis: true,
      onCell: openCell,
      render: (_, it) => {
        if (it.last && !it.last.ok) return <span className="neg">{it.last.error}</span>;
        const e = lastEv(it);
        return e ? `${e.status}${e.detail ? ` (${e.detail})` : ''} · ${e.location}` : '';
      },
    },
    {
      key: 'rgist',
      title: '등기번호',
      width: 150,
      render: (_, it) => (
        <a className="name-link mono" onClick={() => setOpen(it.rgist)}>
          {fmtNo(it.rgist)}
        </a>
      ),
      sorter: (a, b) => a.rgist.localeCompare(b.rgist),
    },
    {
      key: 'when',
      title: '최종 처리일시',
      width: 140,
      render: (_, it) => {
        const e = lastEv(it);
        return e ? <span className="mono">{`${e.date} ${e.time}`}</span> : '';
      },
      sorter: (a, b) => {
        const k = (i: Item) => {
          const e = lastEv(i);
          return e ? e.date + e.time : '';
        };
        return k(a).localeCompare(k(b));
      },
    },
    { key: 'memo', title: '메모', width: 180, ellipsis: true, render: (_, it) => it.memo },
    { key: 'list', title: '목록', width: 150, ellipsis: true, render: (_, it) => <span className="tag">{listName(it.list)}</span>, sorter: (a, b) => listName(a.list).localeCompare(listName(b.list)) },
    { key: 'checked', title: '조회 시각', width: 125, render: (_, it) => <span className="faint mono">{it.last?.checkedAt ?? ''}</span> },
    {
      key: 'edit',
      title: '',
      width: 56,
      fixedPos: true,
      render: (_, it) => (
        <button className="btn btn-sm btn-text" onClick={() => setEdit(it)} title="고치기">
          고치기
        </button>
      ),
    },
  ];
  const { columns, totalWidth, reset: resetCols, changed: colsChanged } = useColLayout(defs, 'post.cols.v1');

  const busy = !!prog;
  const openItem = open ? data.items.find((i) => i.rgist === open) : undefined;
  const title = view === ALL ? '통합 목록' : listName(view);

  return (
    <div className="list-grid">
      {/* 왼쪽: 등록 목록(거르기 역할) */}
      <aside className="list-side">
        <Dropdown menu={sideMenu} trigger={['contextMenu']}>
          <div className="list-side-head">
            <b>등록 목록</b>
            <Tooltip title="새 목록 추가">
              <button className="btn btn-sm btn-text icon-btn" onClick={newList} aria-label="새 목록 추가">
                <PlusOutlined />
              </button>
            </Tooltip>
          </div>
        </Dropdown>
        <Dropdown menu={listMenu(ALL)} trigger={['contextMenu']}>
          <button className={`list-pick${view === ALL ? ' on' : ''}`} onClick={() => setView(ALL)}>
            <span className="nm">통합 (모든 목록)</span>
            <span className="ct">{data.items.length}</span>
          </button>
        </Dropdown>
        <div className="list-sep" />
        {lists.map((l) => {
          const n = data.items.filter((i) => i.list === l.id).length;
          return editing === l.id ? (
            <Input
              key={l.id}
              size="small"
              autoFocus
              defaultValue={l.name}
              maxLength={40}
              onBlur={(e) => rename(l.id, e.target.value)}
              onPressEnter={(e) => rename(l.id, (e.target as HTMLInputElement).value)}
              onKeyDown={(e) => e.key === 'Escape' && setEditing(null)}
              style={{ margin: '2px 0' }}
            />
          ) : (
            <Dropdown key={l.id} menu={listMenu(l.id)} trigger={['contextMenu']}>
              <button className={`list-pick${view === l.id ? ' on' : ''}`} onClick={() => setView(l.id)} onDoubleClick={() => setEditing(l.id)} title="두 번 누르면 이름 고치기 · 오른쪽 단추로 메뉴">
                <span className="nm">{l.name}</span>
                <span className="ct">{n}</span>
              </button>
            </Dropdown>
          );
        })}
        <div className="list-sep" />
        <button className="btn btn-sm" onClick={fromExcel} style={{ width: '100%' }}>
          엑셀에서 목록 만들기
        </button>
        <div className="faint" style={{ fontSize: 12, marginTop: 6, lineHeight: 1.6 }}>
          목록을 누르면 그 목록만 보입니다. 이름은 두 번 눌러 고치고, 오른쪽 단추를 누르면 추가·고치기·지우기 메뉴가 나옵니다.
        </div>
      </aside>

      <section style={{ minWidth: 0 }}>
        <div className="page-head">
          <h1>{title}</h1>
          {view !== ALL && (
            <>
              <button className="btn btn-sm btn-text" onClick={() => setEditing(view)}>
                이름 고치기
              </button>
              <button className="btn btn-sm btn-text danger" onClick={() => delList(view)}>
                목록 지우기
              </button>
            </>
          )}
          <span className="sub">{inView.length}건</span>
          <div className="spacer" />
          <Popover
            open={autoOpen}
            onOpenChange={setAutoOpen}
            trigger="click"
            placement="bottomRight"
            content={
              <div style={{ width: 320 }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 10 }}>
                  <b style={{ flex: 1 }}>자동 조회</b>
                  <Switch checked={auto.enabled} onChange={(v) => saveAuto({ ...auto, enabled: v })} />
                </div>
                <div className="muted" style={{ fontSize: 12, lineHeight: 1.7, marginBottom: 12 }}>
                  프로그램이 켜져 있는 동안, 마지막 조회 뒤 정한 시간이 지나면 <b>모든 목록</b>에서 배달완료가 아닌 건(배송중·미배달·반송·조회 실패·미조회, 지금 {autoTargets}건)을 다시 조회합니다.
                  창을 닫으면 멈추니 최소화해 두세요.
                </div>
                <label className="field" style={{ marginBottom: 10 }}>
                  <span>간격</span>
                  <Select
                    value={auto.minutes}
                    onChange={(m) => saveAuto({ ...auto, minutes: m })}
                    options={(AUTO_STEPS.includes(auto.minutes) ? AUTO_STEPS : [...AUTO_STEPS, auto.minutes].sort((a, b) => a - b)).map((m) => ({ value: m, label: `${fmtMin(m)}마다` }))}
                    style={{ width: '100%' }}
                  />
                </label>
                <Checkbox checked={auto.notify} onChange={(e) => saveAuto({ ...auto, notify: e.target.checked })}>
                  처리단계가 바뀐 건이 있으면 Windows 알림
                </Checkbox>
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginTop: 12 }}>
                  <span className="faint" style={{ flex: 1, fontSize: 12 }}>
                    {auto.enabled ? (keySet ? `다음 자동 조회: ${nextText}` : '서비스키가 없어 쉬는 중') : '꺼져 있습니다'}
                  </span>
                  <button
                    className="btn btn-sm btn-text"
                    onClick={() =>
                      notifyChanges([{ rgist: '0000000000000', list: '', receiver: '알림 시험', from: '배송중', to: '미배달·반송', detail: '' }])
                    }
                    title="Windows 알림이 뜨는지 확인합니다"
                  >
                    알림 시험
                  </button>
                </div>
              </div>
            }
          >
            <button className={`btn${auto.enabled ? ' auto-on' : ''}`} title="정해진 간격마다 자동으로 조회하고, 바뀐 건을 알립니다">
              {auto.enabled ? `자동 조회 · ${fmtMin(auto.minutes)}` : '자동 조회 꺼짐'}
            </button>
          </Popover>
          <button className="btn" onClick={copyImage} title="배달완료율·처리단계 표·변경 내역을 크게 그린 이미지로 클립보드에 복사합니다">
            이미지로 복사
          </button>
          <button className="btn" onClick={exportXlsx} disabled={!shown.length} title="지금 보이는 건을 조회 결과(처리단계·접수일·최종 처리·위치 등)와 함께 엑셀로 저장">
            엑셀 내보내기
          </button>
          <Tooltip
            open={tipOpen && !selOpen}
            onOpenChange={setTipOpen}
            placement="bottom"
            color="var(--raise)"
            styles={{ container: { color: 'var(--ink)', padding: '10px 12px', boxShadow: 'var(--float-shadow)', border: '1px solid var(--raise-line)' } }}
            title={
              <div style={{ minWidth: 220 }}>
                <div style={{ fontWeight: 600, marginBottom: 6 }}>선택 조회 대상 · {countOf(savedSel)}건</div>
                <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                  {savedSel.map((l) => (
                    <div key={l} style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                      <span className={BADGE[l]}>{l}</span>
                      <span style={{ flex: 1 }} />
                      <span className="faint mono">{byLabel[l]}건</span>
                    </div>
                  ))}
                </div>
                <div className="faint" style={{ fontSize: 12, marginTop: 8 }}>
                  {title} 기준 · [▼]에서 단계를 바꿉니다
                </div>
              </div>
            }
          >
            <div className="split-btn">
              <button className="btn" disabled={busy || !countOf(savedSel)} onClick={runSaved}>
                선택 조회
              </button>
              <Popover
                open={selOpen}
                onOpenChange={openSelect}
                trigger="click"
                placement="bottomRight"
                content={
                  <div style={{ width: 300 }}>
                    <div className="muted" style={{ marginBottom: 8, fontSize: 12 }}>
                      [선택 조회]를 누르면 고른 단계인 것만 다시 조회합니다({title}). 고른 것은 다음에도 그대로 남습니다.
                    </div>
                    <Checkbox.Group value={sel} onChange={(v) => setSel(v as Label[])} style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                      {LABELS.map((l) => (
                        <Checkbox key={l} value={l}>
                          <span className={BADGE[l]}>{l}</span> <span className="faint mono">{byLabel[l]}건</span>
                        </Checkbox>
                      ))}
                    </Checkbox.Group>
                    <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8, marginTop: 14 }}>
                      <button className="btn" onClick={() => setSelOpen(false)}>
                        그만두기
                      </button>
                      <button
                        className="btn"
                        disabled={!sel.length}
                        onClick={() => {
                          saveSel(sel);
                          setSelOpen(false);
                        }}
                      >
                        저장
                      </button>
                      <button className="btn btn-primary" disabled={!selCount || busy} onClick={runSelect} style={{ minWidth: 96 }}>
                        {selCount}건 조회
                      </button>
                    </div>
                  </div>
                }
              >
                <button className="btn split-caret" disabled={busy || !inView.length} aria-label="선택 조회 단계 고르기">
                  ▼
                </button>
              </Popover>
            </div>
          </Tooltip>
          <button className="btn btn-primary" onClick={runAll} disabled={busy || !inView.length}>
            {busy ? '조회하는 중…' : '전체 조회'}
          </button>
        </div>

        <StatusBoard t={t} active={filter} onPick={setFilter} />
        <ChangeLog logs={data.history} pick={logPick} onPickLog={setLogPick} listName={listName} inScope={inScope} onOpen={setOpen} />
        <div className="sheet add-box">
          <Input.TextArea
            value={text}
            onChange={(e) => setText(e.target.value)}
            autoSize={{ minRows: 1, maxRows: 6 }}
            style={{ flex: '1 1 320px', width: 'auto' }}
            placeholder="등기번호를 붙여넣으세요. 여러 건은 줄을 바꿔서(엑셀 열을 그대로 복사해도 됩니다)"
            onPressEnter={(e) => {
              if (!e.shiftKey && !text.includes('\n')) {
                e.preventDefault();
                add();
              }
            }}
          />
          <Input value={recv} onChange={(e) => setRecv(e.target.value)} placeholder="수취인(선택)" style={{ flex: '0 0 130px', width: 130 }} />
          <Input value={memo} onChange={(e) => setMemo(e.target.value)} placeholder="메모(선택)" style={{ flex: '0 1 180px', width: 180 }} />
          {view === ALL ? (
            <Select value={addTo || undefined} onChange={setTarget} options={lists.map((l) => ({ value: l.id, label: l.name }))} style={{ width: 160 }} placeholder="넣을 목록" />
          ) : (
            <span />
          )}
          <button className="btn" onClick={add} disabled={!text.trim() || !addTo}>
            + 등록
          </button>
          <div className="hint">
            {view === ALL ? '고른 목록에' : `'${title}'에`} 넣습니다. 엑셀에서 '등기번호·수취인' 줄을 그대로 복사해 붙여도 이름까지 들어갑니다. 이미 있는 번호는 건너뛰고, 등록하면 바로 조회합니다. 한 건씩 고치려면 줄 끝 [고치기].
          </div>
        </div>

        {prog && (
          <div className="band" style={{ marginBottom: 8 }}>
            우체국에 조회하는 중 {prog.done}/{prog.total}
            <Bar percent={prog.total ? Math.round((prog.done / prog.total) * 100) : 0} size="small" showInfo={false} />
          </div>
        )}

        <div className="list-tools">
          <b className="list-tools-title">우편 리스트</b>
          <span className="faint mono">{shown.length === inView.length ? `${inView.length}건` : `${shown.length} / ${inView.length}건`}</span>
          <Select
            value={acc ?? '__all'}
            onChange={(v) => setAcc(v === '__all' ? null : v)}
            style={{ width: 170 }}
            popupMatchSelectWidth={false}
            options={[
              { value: '__all', label: '접수일 전체' },
              ...accDates.map(([d, n]) => ({ value: d, label: `${d || '접수일 없음(미조회)'} · ${n}건` })),
            ]}
          />
          <Select
            mode="multiple"
            allowClear
            value={filter ?? []}
            onChange={(v: Label[]) => setFilter(v.length ? v : null)}
            placeholder="처리단계 전체"
            maxTagCount="responsive"
            style={{ width: 260 }}
            popupMatchSelectWidth={false}
            options={LABELS.map((l) => ({ value: l, label: <span><span className={BADGE[l]}>{l}</span> <span className="faint">{byLabel[l]}건</span></span> }))}
          />
          <Input.Search ref={searchRef} allowClear style={{ flex: '1 1 220px', minWidth: 180 }} placeholder="등기번호·수취인·메모 검색 (Ctrl+F)" value={q} onChange={(e) => setQ(e.target.value)} />
          {otherHits > 0 && (
            <button className="btn btn-sm btn-text" onClick={() => setView(ALL)} title="모든 목록에서 같은 검색어로 봅니다">
              다른 목록에 {otherHits}건 더 · 통합에서 보기
            </button>
          )}
          {(filter || acc !== null || q) && (
            <button className="btn btn-sm btn-text" onClick={() => { setFilter(null); setAcc(null); setQ(''); }}>
              거르기 풀기
            </button>
          )}
          {colsChanged && (
            <button className="btn btn-sm btn-text" onClick={resetCols} title="표 머리 순서·폭을 처음대로">
              머리 처음대로
            </button>
          )}
        </div>

        {picked.length ? (
          <div className="pick-bar">
            <b>{picked.length}건 고름</b>
            <span style={{ flex: 1 }} />
            <button className="btn btn-sm" disabled={busy} onClick={() => run(picked, '고른 것 조회')}>
              고른 것 조회
            </button>
            <Select
              size="small"
              placeholder="다른 목록으로 옮기기"
              value={null}
              onChange={(v) => v && move(v)}
              options={lists.filter((l) => l.id !== view).map((l) => ({ value: l.id, label: l.name }))}
              style={{ width: 170 }}
            />
            <button className="btn btn-sm btn-text" onClick={() => setPicked([])}>
              고르기 풀기
            </button>
            <button className="btn btn-sm btn-text danger" onClick={remove}>
              목록에서 빼기
            </button>
          </div>
        ) : (
          <div className="pick-bar idle">줄 앞 칸을 눌러 고르면 고른 것만 조회하거나 다른 목록으로 옮길 수 있습니다. 등기번호를 누르면 처리 이력이 보입니다.</div>
        )}

        <Table<Item>
          size="small"
          rowKey="rgist"
          columns={columns}
          components={{ header: { cell: HeaderCell } }}
          tableLayout="fixed"
          scroll={{ x: totalWidth + 40 }}
          dataSource={shown}
          pagination={shown.length > 100 ? { pageSize: 100, showSizeChanger: false } : false}
          rowSelection={{ selectedRowKeys: picked, onChange: (k) => setPicked(k as string[]) }}
          locale={{ emptyText: <div className="empty-note">{inView.length ? '맞는 건이 없습니다' : '위 칸에 등기번호를 넣거나 [엑셀에서 목록 만들기]로 등록하세요'}</div> }}
        />
      </section>

      <EditDialog item={edit} lists={lists} onClose={() => setEdit(null)} onSaved={(d) => { setData(d); setEdit(null); }} />

      <Drawer open={!!openItem} onClose={() => setOpen(null)} title={openItem ? `등기 ${fmtNo(openItem.rgist)}` : ''} size={480}>
        {openItem && <History item={openItem} listName={listName(openItem.list)} onRefresh={() => run([openItem.rgist], '다시 조회')} busy={busy} />}
      </Drawer>
    </div>
  );
}

function History({ item, listName, onRefresh, busy }: { item: Item; listName: string; onRefresh: () => void; busy: boolean }) {
  const t = item.last;
  const l = labelOf(t);
  return (
    <>
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 16 }}>
        <span className={BADGE[l].replace(' sm', '')}>{l}</span>
        <span style={{ flex: 1 }} />
        <button className="btn btn-sm" onClick={onRefresh} disabled={busy}>
          다시 조회
        </button>
      </div>
      {t && !t.ok && (
        <div className="band bad" style={{ marginBottom: 16 }}>
          {t.error}
        </div>
      )}
      <div className="hist-head">
        <span>목록</span>
        <div>{listName}</div>
        <span>수취인</span>
        <b>{item.receiver || '—'}</b>
        <span>접수일</span>
        <div>{acceptDate(t) || '—'}</div>
        <span>보낸 분</span>
        <b>{t?.sender || '—'}</b>
        <span>받는 분</span>
        <div>{t?.receiver || '—'} <span className="faint">(우체국)</span></div>
        <span>우편 종류</span>
        <div>{t?.kind || '—'}</div>
        <span>배달일자</span>
        <div>{t?.deliveredDate || '—'}</div>
        <span>메모</span>
        <div>{item.memo || '—'}</div>
        <span>조회 시각</span>
        <div className="faint">{t?.checkedAt || '아직 조회하지 않았습니다'}</div>
      </div>
      {t?.events.length ? (
        <Timeline
          reverse
          items={t.events.map((e, i) => ({
            color: i === t.events.length - 1 ? (t.stage === 'delivered' ? 'green' : t.stage === 'moving' ? 'blue' : 'red') : 'gray',
            content: (
              <div>
                <div className="tl-when mono">
                  {e.date} {e.time} · {e.location}
                </div>
                <div className="tl-what">
                  {e.status}
                  {e.detail && (
                    <span className="muted" style={{ fontWeight: 400 }}>
                      {' '}
                      ({e.detail})
                    </span>
                  )}
                </div>
              </div>
            ),
          }))}
        />
      ) : (
        <div className="empty-note">처리 이력이 없습니다</div>
      )}
    </>
  );
}

function EditDialog({ item, lists, onClose, onSaved }: { item: Item | null; lists: Data['lists']; onClose: () => void; onSaved: (d: Data) => void }) {
  const { message } = AntApp.useApp();
  const [no, setNo] = useState('');
  const [recv, setRecv] = useState('');
  const [memo, setMemo] = useState('');
  const [list, setList] = useState('');
  const [err, setErr] = useState('');
  useEffect(() => {
    if (item) {
      setNo(item.rgist);
      setRecv(item.receiver);
      setMemo(item.memo);
      setList(item.list);
      setErr('');
    }
  }, [item]);
  const save = async () => {
    if (!item) return;
    try {
      let d = await api.updateItem(item.rgist, no, recv, memo);
      if (list !== item.list) d = await api.move([no.replace(/D/g, '')], list);
      message.success('고쳤습니다');
      onSaved(d);
    } catch (e) {
      setErr(errText(e));
    }
  };
  return (
    <Modal
      open={!!item}
      title="등기 고치기"
      onCancel={onClose}
      footer={
        <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8 }}>
          <button className="btn" onClick={onClose}>
            그만두기
          </button>
          <button className="btn btn-primary" onClick={save}>
            저장
          </button>
        </div>
      }
    >
      <label className="field">
        <span>등기번호</span>
        <Input value={no} onChange={(e) => setNo(e.target.value)} status={err ? 'error' : undefined} />
        <em className="help">번호를 바꾸면 지난 조회 결과는 지워집니다(다시 조회하세요)</em>
        {err && <em className="err">{err}</em>}
      </label>
      <label className="field">
        <span>수취인</span>
        <Input value={recv} onChange={(e) => setRecv(e.target.value)} />
      </label>
      <label className="field">
        <span>메모</span>
        <Input value={memo} onChange={(e) => setMemo(e.target.value)} onPressEnter={save} />
      </label>
      <label className="field">
        <span>목록</span>
        <Select value={list} onChange={setList} options={lists.map((l) => ({ value: l.id, label: l.name }))} style={{ width: '100%' }} />
      </label>
    </Modal>
  );
}
