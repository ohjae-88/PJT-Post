// 상단 진행 집계표 · 배달완료율 막대 · 업데이트 변경 내역 · 클립보드 이미지 복사
import { useState } from 'react';
import { App as AntApp, Select } from 'antd';
import { BADGE, errText, fmtNo, LABELS, type Change, type Label, type RefreshLog } from './api';

/** 막대·이미지에 쓰는 처리단계 색(밝은·어두운 화면 모두 구분되는 값) */
export const SEG_COLOR: Record<Label, string> = {
  '배달완료-배달': '#3f6b4f',
  '배달완료-수취인투함': '#3a9a8f',
  배송중: '#2f5d9b',
  '미배달·반송': '#d4a21f',
  '조회 실패': '#c8372d',
  미조회: '#b8b1a6',
};

export interface Tally {
  total: number;
  by: Record<Label, number>;
  done: number;
  rate: number; // 0~100
}

export function tally(labels: Label[]): Tally {
  const by = {} as Record<Label, number>;
  for (const l of LABELS) by[l] = 0;
  for (const l of labels) by[l]++;
  const done = by['배달완료-배달'] + by['배달완료-수취인투함'];
  const total = labels.length;
  return { total, by, done, rate: total ? (done / total) * 100 : 0 };
}

const pct = (n: number, total: number) => (total ? `${((n / total) * 100).toFixed(1)}%` : '0%');

export function StatusBoard({
  t,
  active,
  onPick,
}: {
  t: Tally;
  active: Label[] | null;
  onPick: (l: Label[] | null) => void;
}) {
  const isOn = (ls: Label[] | null) => JSON.stringify(ls) === JSON.stringify(active);
  const row = (name: React.ReactNode, n: number, ls: Label[] | null, strong = false) => (
    <tr className={`clickable${isOn(ls) ? ' picked' : ''}`} onClick={() => onPick(isOn(ls) ? null : ls)}>
      <td>{strong ? <b>{name}</b> : name}</td>
      <td className="num">{strong ? <b>{n}</b> : n}건</td>
      <td className="num faint">{pct(n, t.total)}</td>
    </tr>
  );
  return (
    <div className="board">
      <div className="sheet board-rate">
        <div className="board-rate-head">
          <span className="muted">배달완료율</span>
        </div>
        <div className="board-rate-num">
          {t.rate.toFixed(1)}
          <small>%</small>
        </div>
        <div className="muted" style={{ fontSize: 12, marginBottom: 10 }}>
          배달 {t.by['배달완료-배달']} · 수취인투함 {t.by['배달완료-수취인투함']} / 전체 {t.total}건
        </div>
        <div className="seg-bar" role="img" aria-label={`배달완료율 ${t.rate.toFixed(1)}%`}>
          {LABELS.map((l) =>
            t.by[l] ? <span key={l} style={{ flex: t.by[l], background: SEG_COLOR[l] }} title={`${l} ${t.by[l]}건 (${pct(t.by[l], t.total)})`} /> : null,
          )}
        </div>
        <div className="seg-legend">
          {LABELS.map((l) => (
            <span key={l}>
              <i style={{ background: SEG_COLOR[l] }} />
              {l} {t.by[l]}
            </span>
          ))}
        </div>
      </div>

      <table className="table board-table">
        <thead>
          <tr>
            <th>처리단계 (누르면 그 건만 보기)</th>
            <th className="num">건수</th>
            <th className="num">비율</th>
          </tr>
        </thead>
        <tbody>
          {row(<span className={BADGE['배달완료-배달']}>배달완료-배달</span>, t.by['배달완료-배달'], ['배달완료-배달'])}
          {row(<span className={BADGE['배달완료-수취인투함']}>배달완료-수취인투함</span>, t.by['배달완료-수취인투함'], ['배달완료-수취인투함'])}
          {row(<span className={BADGE['배송중']}>배송중</span>, t.by['배송중'], ['배송중'])}
          {row(<span className={BADGE['미배달·반송']}>미배달·반송</span>, t.by['미배달·반송'], ['미배달·반송'])}
          {row(<span className={BADGE['조회 실패']}>조회 실패</span>, t.by['조회 실패'], ['조회 실패'])}
          {row(<span className={BADGE['미조회']}>미조회</span>, t.by['미조회'], ['미조회'])}
        </tbody>
        <tfoot>
          <tr className={`clickable${active === null ? ' picked' : ''}`} onClick={() => onPick(null)}>
            <td>합계 (배달완료 {t.done}건)</td>
            <td className="num">{t.total}건</td>
            <td className="num">100%</td>
          </tr>
        </tfoot>
      </table>
    </div>
  );
}

export function ChangeLog({
  logs,
  pick,
  onPickLog,
  listName,
  inScope,
  onOpen,
}: {
  logs: RefreshLog[];
  pick: number;
  onPickLog: (i: number) => void;
  listName: (id: string) => string;
  inScope: (c: Change) => boolean;
  onOpen: (rgist: string) => void;
}) {
  const [folded, setFolded] = useState(false);
  const log = logs[pick];
  const rows = log ? log.changes.filter(inScope) : [];
  return (
    <div className="sheet change-log">
      <header>
        <b>업데이트 변경 내역</b>
        {log ? (
          <span className="muted">
            {log.at} 조회 {log.total}건 중 <b className="ink">{rows.length}건</b> 바뀜
          </span>
        ) : (
          <span className="muted">아직 조회 기록이 없습니다</span>
        )}
        <span style={{ flex: 1 }} />
        {logs.length > 1 && (
          <Select
            size="small"
            value={pick}
            onChange={onPickLog}
            style={{ width: 230 }}
            options={logs.map((l, i) => ({ value: i, label: `${i === 0 ? '최근 · ' : ''}${l.at} (바뀜 ${l.changes.length})` }))}
          />
        )}
        <button className="btn btn-sm btn-text" onClick={() => setFolded(!folded)}>
          {folded ? '펼치기' : '접기'}
        </button>
      </header>
      {!folded && log && (
        rows.length ? (
          <div className="change-rows">
            <table className="table">
              <thead>
                <tr>
                  <th style={{ width: 130 }}>등기번호</th>
                  <th style={{ width: 90 }}>수취인</th>
                  <th style={{ width: 300 }}>처리단계 (전 → 지금)</th>
                  <th>처리상세</th>
                  <th style={{ width: 140 }}>목록</th>
                </tr>
              </thead>
              <tbody>
                {rows.map((c) => (
                  <tr key={c.rgist}>
                    <td>
                      <a className="name-link mono" onClick={() => onOpen(c.rgist)}>
                        {fmtNo(c.rgist)}
                      </a>
                    </td>
                    <td>{c.receiver}</td>
                    <td>
                      <span className={BADGE[c.from as Label] ?? 'badge sm'}>{c.from}</span> → <span className={BADGE[c.to as Label] ?? 'badge sm'}>{c.to}</span>
                    </td>
                    <td className="muted" style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', maxWidth: 1 }}>
                      {c.detail}
                    </td>
                    <td className="faint" style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', maxWidth: 1 }}>
                      {listName(c.list)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : (
          <div className="empty-note" style={{ padding: 16 }}>이 조회에서 바뀐 건이 없습니다</div>
        )
      )}
    </div>
  );
}

// ───────────── 클립보드 이미지 ─────────────
// 메신저에 붙여도 글이 또렷하게: 가로 1000(논리 px) × 2배로 그리고, 글자는 16px 이상(제목 26px).

const FONT = "'Pretendard Variable', Pretendard, 'Malgun Gothic', sans-serif";
const INK = '#1f1f1f';
const SOFT = '#6b6660';
const LINE = '#ece8e0';
const MAX_ROWS = 30;

function fit(ctx: CanvasRenderingContext2D, text: string, w: number) {
  if (ctx.measureText(text).width <= w) return text;
  let s = text;
  while (s.length > 1 && ctx.measureText(s + '…').width > w) s = s.slice(0, -1);
  return s + '…';
}

export async function drawReport(opts: { scope: string; t: Tally; log?: RefreshLog; changes: Change[]; includeChanges?: boolean }): Promise<Blob> {
  const { scope, t, log, changes } = opts;
  await document.fonts.ready;
  const W = 1000;
  const P = 36;
  const shown = changes.slice(0, MAX_ROWS);
  const rowH = 34;
  const H =
    ((opts.includeChanges ?? true) && log ? 40 + 36 + Math.max(1, shown.length) * rowH + (changes.length > MAX_ROWS ? 30 : 0) : 0) +
    P + 40 + 28 + 24 + // 제목·부제
    100 + 44 + 30 + 24 + // 완료율·막대·범례
    40 + 7 * 38 + 24 + // 집계표
    P;
  const scale = 2;
  const cv = document.createElement('canvas');
  cv.width = W * scale;
  cv.height = H * scale;
  const ctx = cv.getContext('2d')!;
  ctx.scale(scale, scale);
  ctx.fillStyle = '#ffffff';
  ctx.fillRect(0, 0, W, H);
  ctx.textBaseline = 'middle';
  let y = P;

  // 제목
  ctx.fillStyle = INK;
  ctx.font = `700 26px ${FONT}`;
  ctx.fillText(`등기 배송 현황 · ${fit(ctx, scope, W - 2 * P - 200)}`, P, y + 16);
  y += 40;
  ctx.font = `400 16px ${FONT}`;
  ctx.fillStyle = SOFT;
  const now = new Date();
  const stamp = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')} ${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`;
  ctx.fillText(`${stamp} 기준 · 전체 ${t.total}건${log ? ` · 마지막 조회 ${log.at}` : ''}`, P, y + 12);
  y += 28 + 24;

  // 완료율
  ctx.fillStyle = SOFT;
  ctx.font = `600 18px ${FONT}`;
  ctx.fillText('배달완료율', P, y + 12);
  ctx.fillStyle = INK;
  ctx.font = `800 56px ${FONT}`;
  const rateText = `${t.rate.toFixed(1)}%`;
  ctx.fillText(rateText, P, y + 62);
  const rw = ctx.measureText(rateText).width;
  ctx.font = `400 18px ${FONT}`;
  ctx.fillStyle = SOFT;
  ctx.fillText(`배달완료 ${t.done}건 (배달 ${t.by['배달완료-배달']} · 수취인투함 ${t.by['배달완료-수취인투함']}) / 전체 ${t.total}건`, P + rw + 20, y + 66);
  y += 100;

  // 막대
  const bw = W - 2 * P;
  let x = P;
  ctx.save();
  ctx.beginPath();
  ctx.roundRect(P, y, bw, 32, 8);
  ctx.clip();
  ctx.fillStyle = '#f3eee6';
  ctx.fillRect(P, y, bw, 32);
  for (const l of LABELS) {
    const n = t.by[l];
    if (!n || !t.total) continue;
    const w = (n / t.total) * bw;
    ctx.fillStyle = SEG_COLOR[l];
    ctx.fillRect(x, y, w, 32);
    if (w > 60) {
      ctx.fillStyle = l === '미배달·반송' || l === '미조회' ? INK : '#ffffff';
      ctx.font = `700 16px ${FONT}`;
      ctx.fillText(`${n}`, x + 10, y + 17);
    }
    x += w;
  }
  ctx.restore();
  y += 44;
  // 범례
  x = P;
  ctx.font = `500 16px ${FONT}`;
  for (const l of LABELS) {
    const label = `${l} ${t.by[l]}`;
    ctx.fillStyle = SEG_COLOR[l];
    ctx.fillRect(x, y + 4, 14, 14);
    ctx.fillStyle = INK;
    ctx.fillText(label, x + 20, y + 12);
    x += 20 + ctx.measureText(label).width + 22;
  }
  y += 30 + 24;

  // 집계표
  const cols = [P, P + 520, P + 720];
  const tw = W - 2 * P;
  ctx.fillStyle = '#f3eee6';
  ctx.fillRect(P, y, tw, 40);
  ctx.fillStyle = SOFT;
  ctx.font = `600 16px ${FONT}`;
  ctx.fillText('처리단계', cols[0] + 14, y + 20);
  ctx.textAlign = 'right';
  ctx.fillText('건수', cols[1] + 160, y + 20);
  ctx.fillText('비율', P + tw - 14, y + 20);
  ctx.textAlign = 'left';
  y += 40;
  const rows: [string, number, boolean][] = [...LABELS.map((l) => [l, t.by[l], false] as [string, number, boolean]), ['합계', t.total, true]];
  for (const [name, n, bold] of rows) {
    if (bold) {
      ctx.fillStyle = '#faf8f4';
      ctx.fillRect(P, y, tw, 38);
    }
    const c = SEG_COLOR[name as Label];
    if (c) {
      ctx.fillStyle = c;
      ctx.fillRect(cols[0] + 14, y + 12, 14, 14);
    }
    ctx.fillStyle = INK;
    ctx.font = `${bold ? 700 : 500} 18px ${FONT}`;
    ctx.fillText(name, cols[0] + (c ? 36 : 14), y + 19);
    ctx.textAlign = 'right';
    ctx.fillText(`${n}건`, cols[1] + 160, y + 19);
    ctx.fillStyle = SOFT;
    ctx.fillText(bold ? '100%' : pct(n, t.total), P + tw - 14, y + 19);
    ctx.textAlign = 'left';
    ctx.strokeStyle = LINE;
    ctx.beginPath();
    ctx.moveTo(P, y + 38);
    ctx.lineTo(P + tw, y + 38);
    ctx.stroke();
    y += 38;
  }
  y += 24;

  // 변경 내역(includeChanges: false면 뺀다)
  if (log && (opts.includeChanges ?? true)) {
    ctx.fillStyle = INK;
    ctx.font = `700 20px ${FONT}`;
    ctx.fillText('업데이트 변경 내역', P, y + 14);
    ctx.font = `400 16px ${FONT}`;
    ctx.fillStyle = SOFT;
    ctx.fillText(`${log.at} 조회 ${log.total}건 중 ${changes.length}건 바뀜`, P + 190, y + 15);
    y += 40;
    const cx = [P, P + 160, P + 260, P + 560];
    ctx.fillStyle = '#f3eee6';
    ctx.fillRect(P, y, tw, 36);
    ctx.fillStyle = SOFT;
    ctx.font = `600 16px ${FONT}`;
    ['등기번호', '수취인', '처리단계 (전 → 지금)', '처리상세'].forEach((h, i) => ctx.fillText(h, cx[i] + 10, y + 18));
    y += 36;
    if (!shown.length) {
      ctx.fillStyle = SOFT;
      ctx.font = `400 16px ${FONT}`;
      ctx.fillText('바뀐 건이 없습니다', P + 10, y + rowH / 2);
      y += rowH;
    }
    for (const c of shown) {
      ctx.font = `500 16px ${FONT}`;
      ctx.fillStyle = INK;
      ctx.fillText(fmtNo(c.rgist), cx[0] + 10, y + rowH / 2);
      ctx.fillText(fit(ctx, c.receiver, 90), cx[1] + 10, y + rowH / 2);
      ctx.fillStyle = SOFT;
      ctx.font = `400 15px ${FONT}`;
      const from = c.from;
      ctx.fillText(from, cx[2] + 10, y + rowH / 2);
      const fw = ctx.measureText(from + ' → ').width;
      ctx.fillText('→', cx[2] + 10 + ctx.measureText(from + ' ').width, y + rowH / 2);
      ctx.font = `700 16px ${FONT}`;
      ctx.fillStyle = SEG_COLOR[c.to as Label] === '#d4a21f' ? '#8a6300' : (SEG_COLOR[c.to as Label] ?? INK);
      ctx.fillText(fit(ctx, c.to, 290 - fw), cx[2] + 10 + fw, y + rowH / 2);
      ctx.fillStyle = SOFT;
      ctx.font = `400 15px ${FONT}`;
      ctx.fillText(fit(ctx, c.detail, P + tw - cx[3] - 20), cx[3] + 10, y + rowH / 2);
      ctx.strokeStyle = LINE;
      ctx.beginPath();
      ctx.moveTo(P, y + rowH);
      ctx.lineTo(P + tw, y + rowH);
      ctx.stroke();
      y += rowH;
    }
    if (changes.length > MAX_ROWS) {
      ctx.fillStyle = SOFT;
      ctx.font = `400 16px ${FONT}`;
      ctx.fillText(`외 ${changes.length - MAX_ROWS}건 (프로그램에서 확인)`, P + 10, y + 16);
    }
  }

  return new Promise((ok, bad) => cv.toBlob((b) => (b ? ok(b) : bad(new Error('이미지를 만들지 못했습니다'))), 'image/png'));
}

/** 이미지 만들어 클립보드에 넣기. 사용자가 누른 그 순간에 부른다. */
export function useCopyReport() {
  const { message } = AntApp.useApp();
  return async (make: () => Promise<Blob>) => {
    try {
      await navigator.clipboard.write([new ClipboardItem({ 'image/png': make() })]);
      message.success('이미지를 클립보드에 복사했습니다. 메신저·메일에 붙여넣으세요(Ctrl+V)');
    } catch (e) {
      message.error(`이미지를 복사하지 못했습니다: ${errText(e)}`);
    }
  };
}
