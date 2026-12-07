// 표 머리: 폭 조절(오른쪽 끝을 끌기) · 순서 바꾸기(머리를 끌어다 놓기). 바꾼 것은 이 PC에 기억해 다음 실행에도 그대로.
import { useCallback, useMemo, useRef, useState, type ThHTMLAttributes } from 'react';
import type { ColumnType } from 'antd/es/table';

export interface ColDef<T> extends ColumnType<T> {
  key: string;
  title: string;
  width: number;
  /** 끌어서 옮기지 못하게(맨 끝 단추 칸 등) */
  fixedPos?: boolean;
}

interface Saved {
  order: string[];
  widths: Record<string, number>;
}

const MIN_W = 48;

function load(key: string): Saved | null {
  try {
    const v = JSON.parse(localStorage.getItem(key) ?? 'null');
    return v && Array.isArray(v.order) ? v : null;
  } catch {
    return null;
  }
}

export function useColLayout<T>(defs: ColDef<T>[], storageKey: string) {
  const [saved, setSaved] = useState<Saved | null>(() => load(storageKey));
  const persist = useCallback(
    (s: Saved | null) => {
      setSaved(s);
      if (s) localStorage.setItem(storageKey, JSON.stringify(s));
      else localStorage.removeItem(storageKey);
    },
    [storageKey],
  );
  const dragKey = useRef<string | null>(null);

  const moving = defs.filter((d) => !d.fixedPos);
  const order = useMemo(() => {
    const keys = moving.map((d) => d.key);
    const got = (saved?.order ?? []).filter((k) => keys.includes(k));
    return [...got, ...keys.filter((k) => !got.includes(k))]; // 새로 생긴 칸은 뒤에
  }, [saved, defs]); // eslint-disable-line react-hooks/exhaustive-deps

  const widthOf = (d: ColDef<T>) => saved?.widths[d.key] ?? d.width;

  const setWidth = (key: string, w: number) => persist({ order, widths: { ...(saved?.widths ?? {}), [key]: Math.max(MIN_W, Math.round(w)) } });
  const moveTo = (from: string, to: string) => {
    if (from === to) return;
    const next = order.filter((k) => k !== from);
    const at = next.indexOf(to);
    const fromIdx = order.indexOf(from);
    const toIdx = order.indexOf(to);
    next.splice(fromIdx < toIdx ? at + 1 : at, 0, from);
    persist({ order: next, widths: saved?.widths ?? {} });
  };

  const columns = [
    ...order.map((k) => moving.find((d) => d.key === k)!),
    ...defs.filter((d) => d.fixedPos),
  ].map((d) => ({
    ...d,
    width: widthOf(d),
    onHeaderCell: () =>
      ({
        colKey: d.key,
        colWidth: widthOf(d),
        movable: !d.fixedPos,
        onResize: (w: number) => setWidth(d.key, w),
        onMove: (from: string) => moveTo(from, d.key),
        dragKey,
      }) as unknown as React.HTMLAttributes<HTMLElement>,
  }));

  const totalWidth = columns.reduce((s, c) => s + (c.width as number), 0);
  return { columns, totalWidth, reset: () => persist(null), changed: !!saved };
}

type CellProps = ThHTMLAttributes<HTMLTableCellElement> & {
  colKey?: string;
  colWidth?: number;
  movable?: boolean;
  onResize?: (w: number) => void;
  onMove?: (from: string) => void;
  dragKey?: React.MutableRefObject<string | null>;
};

/** antd Table의 components.header.cell 로 쓴다. */
export function HeaderCell({ colKey, colWidth, movable, onResize, onMove, dragKey, children, className, ...rest }: CellProps) {
  const [over, setOver] = useState(false);
  if (!colKey) return <th className={className} {...rest}>{children}</th>;

  const startResize = (e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    const x0 = e.clientX;
    const w0 = colWidth ?? (e.currentTarget.parentElement as HTMLElement).offsetWidth;
    let w = w0;
    const th = e.currentTarget.parentElement as HTMLElement;
    const move = (ev: MouseEvent) => {
      w = Math.max(MIN_W, w0 + ev.clientX - x0);
      th.style.width = `${w}px`;
      const col = th.closest('table')?.querySelectorAll('colgroup col')[Array.from(th.parentElement!.children).indexOf(th)] as HTMLElement | undefined;
      if (col) col.style.width = `${w}px`;
    };
    const up = () => {
      window.removeEventListener('mousemove', move);
      window.removeEventListener('mouseup', up);
      document.body.classList.remove('col-resizing');
      onResize?.(w);
    };
    document.body.classList.add('col-resizing');
    window.addEventListener('mousemove', move);
    window.addEventListener('mouseup', up);
  };

  return (
    <th
      {...rest}
      className={`${className ?? ''} col-head${movable ? ' movable' : ''}${over ? ' drop-to' : ''}`}
      draggable={movable}
      onDragStart={(e) => {
        if (dragKey) dragKey.current = colKey;
        e.dataTransfer.effectAllowed = 'move';
        e.dataTransfer.setData('text/plain', colKey);
      }}
      onDragOver={(e) => {
        if (movable && dragKey?.current && dragKey.current !== colKey) {
          e.preventDefault();
          setOver(true);
        }
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => {
        e.preventDefault();
        setOver(false);
        if (dragKey?.current) onMove?.(dragKey.current);
        if (dragKey) dragKey.current = null;
      }}
      onDragEnd={() => dragKey && (dragKey.current = null)}
      title={movable ? '끌어서 순서 바꾸기 · 오른쪽 끝을 끌어 폭 조절' : undefined}
    >
      {children}
      <span className="col-resize" onMouseDown={startResize} onClick={(e) => e.stopPropagation()} draggable={false} onDragStart={(e) => { e.preventDefault(); e.stopPropagation(); }} />
    </th>
  );
}
