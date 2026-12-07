import { useEffect, useState } from 'react';
import { App as AntApp, Progress as Bar } from 'antd';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { open, save } from '@tauri-apps/plugin-dialog';
import { api, BADGE, errText, LABELS, type Label, type Progress, type Summary } from './api';

const baseName = (p: string) => p.split(/[\\/]/).pop() ?? p;

export function ExcelPage({ keySet, onNeedKey }: { keySet: boolean; onNeedKey: () => void }) {
  const { message } = AntApp.useApp();
  const [file, setFile] = useState<string | null>(null);
  const [count, setCount] = useState<number | null>(null);
  const [peekErr, setPeekErr] = useState('');
  const [over, setOver] = useState(false);
  const [prog, setProg] = useState<Progress | null>(null);
  const [result, setResult] = useState<Summary | null>(null);

  const pick = async (path: string) => {
    setFile(path);
    setResult(null);
    setCount(null);
    setPeekErr('');
    try {
      setCount(await api.peek(path));
    } catch (e) {
      setPeekErr(errText(e));
    }
  };

  useEffect(() => {
    const un1 = listen<Progress>('batch-progress', (e) => setProg(e.payload));
    const un2 = getCurrentWebview().onDragDropEvent((e) => {
      const p = e.payload;
      if (p.type === 'over' || p.type === 'enter') setOver(true);
      else if (p.type === 'leave') setOver(false);
      else if (p.type === 'drop') {
        setOver(false);
        const x = p.paths.find((f) => /\.(xlsx|xlsm|xls)$/i.test(f));
        if (x) pick(x);
        else message.warning('엑셀 파일(.xlsx)을 놓아 주세요');
      }
    });
    return () => {
      un1.then((f) => f());
      un2.then((f) => f());
    };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  const choose = async () => {
    const p = await open({ multiple: false, filters: [{ name: '엑셀', extensions: ['xlsx', 'xlsm', 'xls'] }] });
    if (typeof p === 'string') pick(p);
  };

  const run = async () => {
    if (!file) return;
    if (!keySet) {
      onNeedKey();
      return;
    }
    setProg({ done: 0, total: count ?? 0 });
    setResult(null);
    try {
      setResult(await api.batch(file));
    } catch (e) {
      message.error(errText(e));
    } finally {
      setProg(null);
    }
  };

  const template = async () => {
    const path = await save({ defaultPath: '등기조회_양식.xlsx', filters: [{ name: '엑셀', extensions: ['xlsx'] }] });
    if (!path) return;
    try {
      await api.template(path);
      message.success({ content: <span>양식을 만들었습니다. <a onClick={() => api.reveal(path)}>폴더 열기</a></span>, duration: 6 });
    } catch (e) {
      message.error(errText(e));
    }
  };

  const busy = !!prog;
  return (
    <>
      <div className="page-head">
        <h1>엑셀 일괄 조회</h1>
        <span className="sub">엑셀의 등기번호를 한꺼번에 조회해 결과 엑셀을 만듭니다</span>
        <div className="spacer" />
        <button className="btn" onClick={template}>
          양식 만들기
        </button>
      </div>

      <div className="ex-grid">
        <div>
          <div className={`drop-zone${over ? ' over' : ''}`}>
            <b>엑셀 파일을 여기에 끌어다 놓으세요</b>
            우체국 "등기발송내역" 파일을 그대로 넣어도 됩니다
            <div style={{ marginTop: 14 }}>
              <button className="btn" onClick={choose} disabled={busy}>
                파일 고르기
              </button>
            </div>
          </div>

          {file && (
            <div className="sheet file-line">
              <div style={{ minWidth: 0, flex: 1 }}>
                <div className="name" title={file}>{baseName(file)}</div>
                <div className="muted" style={{ fontSize: 12 }}>
                  {peekErr ? <span className="neg">{peekErr}</span> : count == null ? '읽는 중…' : `등기번호 ${count}건`}
                </div>
              </div>
              <button className="btn btn-primary" onClick={run} disabled={busy || !count}>
                {busy ? '조회하는 중…' : '조회 시작'}
              </button>
            </div>
          )}

          {prog && (
            <div className="sheet sheet-pad" style={{ marginTop: 12 }}>
              <div style={{ marginBottom: 6 }}>
                우체국에 조회하는 중 <b className="mono">{prog.done}/{prog.total}</b>
              </div>
              <Bar percent={prog.total ? Math.round((prog.done / prog.total) * 100) : 0} />
            </div>
          )}

          {result && (
            <div style={{ marginTop: 16 }}>
              <div className="band" style={{ marginBottom: 12, display: 'flex', alignItems: 'center', gap: 12 }}>
                <span style={{ flex: 1, minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }} title={result.output}>
                  <b>{result.total}건 조회를 마쳤습니다.</b> {baseName(result.output)}
                </span>
                <button className="btn btn-sm" onClick={() => api.reveal(result.output)}>
                  결과 파일 위치 열기
                </button>
              </div>
              <div className="stat-row">
                {LABELS.filter((l) => l !== '미조회').map((l: Label) => (
                  <div className="stat" key={l}>
                    <span className={BADGE[l]}>{l}</span>
                    <b>{result.counts[l] ?? 0}건</b>
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>

        <aside className="ex-side">
          <div className="card">
            <header>이렇게 됩니다</header>
            <ol className="muted">
              <li>'등기번호' 머리가 있는 열을 찾아 13자리 번호를 모두 읽습니다(제목·합계 줄은 건너뜀).</li>
              <li>같은 폴더에 <b>원래이름_조회결과_날짜.xlsx</b>를 새로 만듭니다. 원본은 고치지 않습니다.</li>
              <li>원래 열 오른쪽에 배송상태·최종 처리일시·위치·처리현황 열이 붙고, '요약'·'처리이력' 시트가 함께 생깁니다.</li>
            </ol>
          </div>
          <div className="band gold">
            <b>배달완료 구분</b>
            <br />
            배달완료-배달: 받는 분에게 직접 전함
            <br />
            배달완료-수취인투함: 선택등기를 우편함에 넣음(완료)
          </div>
          <div className="band caution">반송·수취인불명 같은 건은 '미배달·반송'으로 표시됩니다.</div>
        </aside>
      </div>
    </>
  );
}
