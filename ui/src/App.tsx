import { useCallback, useEffect, useState } from 'react';
import { App as AntApp, Input, Modal, Tooltip } from 'antd';
import { KeyOutlined, MoonOutlined, SunOutlined } from '@ant-design/icons';
import { api, errText, type Info } from './api';
import { getMode, setMode } from './mode';
import { getZoom, onZoom, setZoom } from './zoom';
import { ListPage } from './ListPage';
import { ExcelPage } from './ExcelPage';

type Page = 'list' | 'excel';

export function App() {
  const [page, setPage] = useState<Page>('list');
  const [info, setInfo] = useState<Info | null>(null);
  const [keyOpen, setKeyOpen] = useState(false);
  const [, force] = useState(0);
  const [zoom, setZoomState] = useState(getZoom());
  useEffect(() => onZoom(setZoomState), []);

  const load = useCallback(() => {
    api.info().then(setInfo).catch(() => setInfo(null));
  }, []);
  useEffect(load, [load]);
  // 처음 켰는데 키가 없으면 바로 키 창을 연다
  useEffect(() => {
    if (info && !info.keySet) setKeyOpen(true);
  }, [info?.keySet]); // eslint-disable-line react-hooks/exhaustive-deps

  const dark = getMode() === 'dark';
  return (
    <div className="shell">
      <header className="shell-head">
        <div className="shell-brand">
          <span className="dot">●</span> 등기 우편 추적
        </div>
        <nav className="topnav">
          <button className={page === 'list' ? 'on' : ''} onClick={() => setPage('list')}>
            등기 목록
          </button>
          <button className={page === 'excel' ? 'on' : ''} onClick={() => setPage('excel')}>
            엑셀 일괄 조회
          </button>
        </nav>
        <div className="spacer" />
        <Tooltip title={info && !info.keySet ? '서비스키 없음 · 눌러서 넣기' : '서비스키'}>
          <button className="btn btn-text icon-btn" onClick={() => setKeyOpen(true)} aria-label="서비스키">
            <KeyOutlined rotate={225} />
            {info && !info.keySet && <span className="icon-dot" />}
          </button>
        </Tooltip>
        <div className="mode-toggle" role="radiogroup" aria-label="화면 모드">
          {([["light", "밝은 화면", <SunOutlined key="s" />], ["dark", "어두운 화면", <MoonOutlined key="m" />]] as const).map(([m, name, icon]) => (
            <Tooltip key={m} title={name}>
              <button
                role="radio"
                aria-label={name}
                aria-checked={(m === "dark") === dark}
                className={(m === "dark") === dark ? "on" : ""}
                onClick={() => {
                  setMode(m);
                  force((n) => n + 1);
                }}
              >
                {icon}
              </button>
            </Tooltip>
          ))}
        </div>
      </header>

      <main className="shell-main">
        {page === 'list' ? <ListPage keySet={!!info?.keySet} onNeedKey={() => setKeyOpen(true)} /> : <ExcelPage keySet={!!info?.keySet} onNeedKey={() => setKeyOpen(true)} />}
      </main>

      <footer className="status-bar">
        <span>{info ? (info.keySet ? (info.builtIn ? `기본 서비스키 사용 중 (${info.keyMasked})` : `서비스키 저장됨 (${info.keyMasked})`) : '서비스키 없음 — 오른쪽 위 열쇠 단추에서 넣어 주세요') : ''}</span>
        <span>
          <span title="Ctrl+휠, Ctrl + / Ctrl - 로 바꾸고 Ctrl 0 으로 100%" style={{ cursor: zoom !== 1 ? 'pointer' : undefined, marginRight: 12 }} onClick={() => setZoom(1)}>
            화면 {Math.round(zoom * 100)}%
          </span>
          v{info?.version ?? ''}
        </span>
      </footer>

      <KeyDialog open={keyOpen} info={info} onClose={() => setKeyOpen(false)} onSaved={setInfo} />
    </div>
  );
}

function KeyDialog({ open, info, onClose, onSaved }: { open: boolean; info: Info | null; onClose: () => void; onSaved: (i: Info) => void }) {
  const { message, modal } = AntApp.useApp();
  const [key, setKey] = useState('');
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');

  useEffect(() => {
    if (open) {
      setKey('');
      setErr('');
    }
  }, [open]);

  const save = async () => {
    setBusy(true);
    setErr('');
    try {
      const i = await api.setKey(key);
      onSaved(i);
      message.success('서비스키를 확인하고 이 PC에 저장했습니다');
      onClose();
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      open={open}
      title="우체국 서비스키"
      onCancel={onClose}
      width={560}
      footer={
        <div style={{ display: 'flex', gap: 8 }}>
          {info?.keySet && (
            <button
              className="btn btn-text danger"
              onClick={() =>
                modal.confirm({
                  title: '저장한 서비스키를 지울까요?',
                  content: '지우면 다시 넣기 전까지 조회할 수 없습니다.',
                  okText: '지우기',
                  cancelText: '그만두기',
                  okButtonProps: { danger: true },
                  onOk: async () => {
                    onSaved(await api.clearKey());
                    onClose();
                  },
                })
              }
            >
              지우기
            </button>
          )}
          <span style={{ flex: 1 }} />
          <button className="btn" onClick={onClose}>
            그만두기
          </button>
          <button className="btn btn-primary" disabled={!key.trim() || busy} onClick={save}>
            {busy ? '확인하는 중…' : '확인하고 저장'}
          </button>
        </div>
      }
    >
      <div className="muted" style={{ marginBottom: 12, lineHeight: 1.7 }}>
        공공데이터포털(data.go.kr)에서 <b>우정사업본부_우체국 통합배송조회</b>(또는 국내우편물 종적조회)를 활용 신청하고 받은 <b>일반 인증키</b>를 넣으세요.
        Encoding·Decoding 키 어느 쪽이든 됩니다. 한 번 넣으면 이 PC에 잠가 두고(이 Windows 사용자만 풀 수 있음) 다음부터는 묻지 않습니다.
      </div>
      {info?.keySet && <div className="band gold" style={{ marginBottom: 12 }}>{info.builtIn ? `배포판에 들어 있는 기본 키를 쓰는 중입니다: ${info.keyMasked}. 다른 키를 넣으면 그 키를 먼저 씁니다.` : `지금 저장된 키: ${info.keyMasked}`}</div>}
      <label className="field">
        <span>서비스키</span>
        <Input.Password value={key} onChange={(e) => setKey(e.target.value)} onPressEnter={save} placeholder="여기에 붙여넣기" autoFocus status={err ? 'error' : undefined} />
        {err && <em className="err" style={{ whiteSpace: 'pre-line' }}>{err}</em>}
      </label>
    </Modal>
  );
}
