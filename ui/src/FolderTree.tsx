import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { api, type Row } from "./api";
import { useTexts } from "./i18n";
import { Chip, Icon } from "./icons";

const HEIGHT = 28;
const PAGE = 200;

type Folder = { total: number; rows: Row[] };
type Line = { row: Row; depth: number; parent: number; share: number } | { more: number; depth: number; left: number };

type Props = {
  scan: number; selected: number; onSelect: (id: number) => void; onEnter: (id: number) => void; onHide: () => void; onError: (e: unknown) => void;
};

/** Asks only for the folders that are open, page by page, and draws only the rows in view. */
export function FolderTree({ scan, selected, onSelect, onEnter, onHide, onError }: Props) {
  const { t, size } = useTexts();
  const [top, setTop] = useState<Row | null>(null);
  const [open, setOpen] = useState<ReadonlySet<number>>(new Set([0]));
  const [view, setView] = useState({ at: 0, height: 600 });
  const [, redraw] = useState(0);
  const folders = useRef(new Map<number, Folder>());
  const loading = useRef(new Map<number, Promise<void>>());
  const box = useRef<HTMLDivElement>(null);
  const alive = useRef(true);

  const load = useCallback((id: number): Promise<void> => {
    const now = loading.current.get(id);
    if (now) return now;
    const have = folders.current.get(id);
    if (have && have.rows.length >= have.total) return Promise.resolve();
    const work = api.children(scan, id, have?.rows.length ?? 0, PAGE)
      .then((p) => {
        folders.current.set(id, { total: p.total, rows: [...(have?.rows ?? []), ...p.rows] });
        if (alive.current) redraw((n) => n + 1);
      })
      .finally(() => loading.current.delete(id));
    loading.current.set(id, work);
    return work;
  }, [scan]);

  useEffect(() => {
    alive.current = true;
    api.detail(scan, 0).then((d) => alive.current && setTop(d.row), onError);
    load(0).catch(onError);
    return () => {
      alive.current = false;
    };
  }, [scan, load, onError]);

  const lines: Line[] = [];
  const add = (row: Row, depth: number, parent: number, share: number) => {
    lines.push({ row, depth, parent, share });
    const f = open.has(row.id) ? folders.current.get(row.id) : undefined;
    if (!f) return;
    for (const k of f.rows) add(k, depth + 1, row.id, row.size ? k.size / row.size : 0);
    if (f.rows.length < f.total) lines.push({ more: row.id, depth: depth + 1, left: f.total - f.rows.length });
  };
  if (top) add(top, 0, -1, 1);
  const at = lines.findIndex((l) => "row" in l && l.row.id === selected);

  // Something was selected elsewhere: open the way down to it.
  useEffect(() => {
    let stop = false;
    (async () => {
      const d = await api.detail(scan, selected);
      for (const [i, step] of d.steps.slice(0, -1).entries()) {
        const next = d.steps[i + 1]!.id;
        const has = () => folders.current.get(step.id)?.rows.some((r) => r.id === next);
        const done = () => {
          const f = folders.current.get(step.id);
          return f && f.rows.length >= f.total;
        };
        while (!stop && !has() && !done()) await load(step.id);
      }
      if (!stop) setOpen((o) => new Set([...o, ...d.steps.slice(0, -1).map((s) => s.id)]));
    })().catch(onError);
    return () => {
      stop = true;
    };
  }, [scan, selected, load, onError]);

  useLayoutEffect(() => {
    const el = box.current;
    if (!el || at < 0) return;
    const y = at * HEIGHT;
    if (y < el.scrollTop) el.scrollTop = y;
    else if (y + HEIGHT > el.scrollTop + el.clientHeight) el.scrollTop = y + HEIGHT - el.clientHeight;
  }, [at]);

  useEffect(() => {
    const el = box.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const o = new ResizeObserver(() => setView((v) => ({ ...v, height: el.clientHeight })));
    o.observe(el);
    return () => o.disconnect();
  }, []);

  function toggle(line: Line & { row: Row }, on: boolean) {
    const id = line.row.id;
    if (on) load(id).catch(onError);
    // A closed folder must not hide the selected row, or the keyboard would lose its place.
    else if (at >= 0) {
      const from = lines.indexOf(line);
      const end = lines.findIndex((l, i) => i > from && l.depth <= line.depth);
      if (at > from && (end < 0 || at < end)) onSelect(id);
    }
    setOpen((o) => {
      const next = new Set(o);
      if (on) next.add(id);
      else next.delete(id);
      return next;
    });
  }

  function key(e: KeyboardEvent) {
    const line = lines[at];
    if (!line || !("row" in line)) return;
    const near = (step: number) => {
      for (let i = at + step; i >= 0 && i < lines.length; i += step) {
        const l = lines[i]!;
        if ("row" in l) return onSelect(l.row.id);
      }
    };
    const isOpen = open.has(line.row.id);
    if (e.key === "ArrowDown") near(1);
    else if (e.key === "ArrowUp") near(-1);
    else if (e.key === "Home") onSelect(0);
    else if (e.key === "ArrowRight" && line.row.folder) isOpen ? near(1) : toggle(line, true);
    else if (e.key === "ArrowLeft") isOpen ? toggle(line, false) : line.parent >= 0 && onSelect(line.parent);
    else if (e.key === "Enter" && line.row.folder) onEnter(line.row.id);
    else return;
    e.preventDefault();
  }

  const first = Math.max(0, Math.floor(view.at / HEIGHT) - 8);
  const shown = lines.slice(first, first + Math.ceil(view.height / HEIGHT) + 16);
  const wanted = shown.find((l) => "more" in l);
  const more = wanted && "more" in wanted ? wanted.more : -1;
  const have = folders.current.get(more)?.rows.length;
  useEffect(() => {
    if (more >= 0) load(more).catch(onError);
  }, [more, have, load, onError]);

  return (
    <section className="pane">
      <div className="ph">
        <h2 id="folders">{t.folders}</h2>
        <span className="grow" />
        <button className="btn icon" title={t.hideFolders} aria-label={t.hideFolders} onClick={onHide}><Icon name="left" /></button>
      </div>
      <div ref={box} className="scroll" role="tree" aria-labelledby="folders" tabIndex={0} onKeyDown={key}
        aria-activedescendant={at >= 0 ? `f${selected}` : undefined}
        onScroll={(e) => setView({ at: e.currentTarget.scrollTop, height: e.currentTarget.clientHeight })}>
        <div className="tree" role="presentation" style={{ height: lines.length * HEIGHT }}>
          {shown.map((l, i) => {
            const style = { top: (first + i) * HEIGHT, paddingLeft: 8 + l.depth * 14 };
            if ("more" in l) return <div key={`m${l.more}`} className="row" role="presentation" style={style}><span className="tw" />{t.loading}</div>;
            const r = l.row;
            return (
              <div key={r.id} id={`f${r.id}`} className="row" role="treeitem" aria-level={l.depth + 1} aria-selected={r.id === selected}
                aria-expanded={r.folder ? open.has(r.id) : undefined} style={style} title={r.unreadable ? t.unreadable : r.name}
                onClick={() => onSelect(r.id)} onDoubleClick={() => r.folder && onEnter(r.id)}>
                <span className="tw" onClick={(e) => {
                  if (!r.folder) return;
                  e.stopPropagation();
                  toggle(l, !open.has(r.id));
                }}>{r.folder && <Icon name="chevron" />}</span>
                {r.verdict && <Chip verdict={r.verdict} />}
                <span className="nm">{r.name}</span>
                {r.unreadable && <Icon name="warn" />}
                <span className="share"><i style={{ width: `${Math.min(100, l.share * 100)}%` }} /></span>
                <span className="num">{size(r.size)}</span>
              </div>
            );
          })}
        </div>
      </div>
    </section>
  );
}
