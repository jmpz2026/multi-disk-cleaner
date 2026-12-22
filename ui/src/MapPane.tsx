import { useEffect, useMemo, useRef, useState, type MouseEvent } from "react";
import { api, type Cell, type Detail } from "./api";
import { Choice } from "./App";
import { hitCell, paint } from "./draw";
import { useTexts } from "./i18n";
import { AdviceText, Chip, Icon, PathText } from "./icons";
import type { Marks } from "./marks";

export type ColorBy = "verdict" | "kind";
const kinds = ["programs", "media", "code", "other"] as const;

type Props = {
  scan: number; version: number; root: number; selected: number; marks: Marks; colorBy: ColorBy;
  onColorBy: (c: ColorBy) => void; onSelect: (id: number) => void; onRoot: (id: number) => void; onError: (e: unknown) => void;
  onShowTree: (() => void) | null; onShowRecs: (() => void) | null;
};

export function MapPane(p: Props) {
  const { scan, version, root, selected, onError } = p;
  const { t, lang, size, count } = useTexts();
  const [box, setBox] = useState({ w: 0, h: 0 });
  const [cells, setCells] = useState<Cell[]>([]);
  const [where, setWhere] = useState<Detail | null>(null);
  const [detail, setDetail] = useState<Detail | null>(null);
  const [tip, setTip] = useState<{ cell: Cell; x: number; y: number } | null>(null);
  const map = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const el = map.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    let timer = 0;
    const o = new ResizeObserver(() => {
      clearTimeout(timer);
      timer = window.setTimeout(() => setBox({ w: el.clientWidth, h: el.clientHeight }), 60);
    });
    o.observe(el);
    return () => {
      clearTimeout(timer);
      o.disconnect();
    };
  }, []);

  useEffect(() => {
    let old = false;
    setTip(null);
    if (box.w > 0) api.treemap(scan, root, box.w, box.h).then((c) => !old && setCells(c), (e) => !old && onError(e));
    return () => {
      old = true;
    };
  }, [scan, version, root, box, onError]);

  useEffect(() => {
    let old = false;
    api.detail(scan, root).then((d) => !old && setWhere(d), (e) => !old && onError(e));
    return () => {
      old = true;
    };
  }, [scan, version, root, onError]);

  useEffect(() => {
    let old = false;
    api.detail(scan, selected).then((d) => !old && setDetail(d), (e) => !old && onError(e));
    return () => {
      old = true;
    };
  }, [scan, version, selected, onError]);

  const theme = document.documentElement.dataset.theme;
  const insideMark = where?.steps.some((s) => p.marks.items.has(s.id)) ?? false;
  useEffect(() => {
    if (!canvas.current) return;
    const draw = () => canvas.current && paint(canvas.current, box, cells, { selected, marks: p.marks.items, insideMark, colorBy: p.colorBy, size, small: t.small });
    draw();
    void document.fonts?.ready.then(draw);
  });

  const byId = useMemo(() => new Map(cells.map((c) => [c.id, c])), [cells]);
  const pathOf = (c: Cell) => {
    const names = [c.id === null ? `(${t.small})` : c.name];
    for (let up = byId.get(c.parent); up; up = byId.get(up.parent)) names.unshift(up.name);
    return [(where?.path ?? "").replace(/\\$/, ""), ...names].join("\\");
  };
  const at = (e: MouseEvent<HTMLCanvasElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    return hitCell(cells, e.clientX - r.left, e.clientY - r.top);
  };
  const enter = (c: Cell | null) => {
    if (c) p.onRoot(c.id !== null && (c.open || !!c.mix.safe || !!c.mix.review || !!c.mix.keep) ? c.id : c.parent);
  };
  const verdict = detail?.row.verdict ?? null;
  const rule = detail?.rule;
  const steps = where?.steps ?? [];

  return (
    <section className="pane">
      <div className="ph">
        {p.onShowTree && <button className="btn icon" title={t.showFolders} aria-label={t.showFolders} onClick={p.onShowTree}><Icon name="left" /></button>}
        <button className="btn icon" title={t.up} aria-label={t.up} disabled={steps.length < 2} onClick={() => p.onRoot(steps[steps.length - 2]!.id)}>
          <Icon name="up" />
        </button>
        <nav className="crumbs">
          {steps.map((s, i) => <button key={s.id} onClick={() => p.onRoot(s.id)}>{s.name}{i < steps.length - 1 && " ›"}</button>)}
        </nav>
        <Choice label={t.color} value={p.colorBy} onChange={p.onColorBy} options={[["verdict", t.byVerdict], ["kind", t.byKind]]} />
        {p.onShowRecs && <button className="btn icon" title={t.showRecs} aria-label={t.showRecs} onClick={p.onShowRecs}><Icon name="right" /></button>}
      </div>
      <div className="map" ref={map}>
        {/* The folder tree gives the same information to the keyboard and to screen readers. */}
        <canvas ref={canvas} aria-hidden="true" data-theme={theme}
          onMouseMove={(e) => { const cell = at(e); setTip(cell && { cell, x: e.clientX, y: e.clientY }); }}
          onMouseLeave={() => setTip(null)}
          onClick={(e) => { const c = at(e); if (c) p.onSelect(c.id ?? c.parent); }}
          onDoubleClick={(e) => enter(at(e))} />
      </div>
      {p.colorBy === "kind" && (
        <div className="legend" style={{ padding: "0 12px" }}>
          {kinds.map((k) => <span key={k}><span className={`chip k-${k}`} />{t[k]}</span>)}
        </div>
      )}
      {detail && (
        <div className="detail">
          <Chip verdict={verdict} />
          <div>
            <h3>{rule && verdict ? `${t[verdict]}: ${rule.title[lang]}` : detail.row.name}</h3>
            <p><PathText path={detail.path} /></p>
            {rule ? (
              <>
                <p>{t.ifDeleted}: {rule.effect[lang]}</p>
                {rule.regen && <p>{t.comeBack}: {rule.regen[lang]}</p>}
                {detail.idle_days !== null && <p>{t.idle(detail.idle_days)}</p>}
              </>
            ) : (
              <p>{detail.mix.safe + detail.mix.review + detail.mix.keep > 0 ? t.inside : t.noRule}</p>
            )}
            {!rule && detail.advice && <AdviceText advice={detail.advice} />}
            {detail.row.unreadable && <p>{t.unreadable}</p>}
          </div>
          <div className="side">
            <b className="num">{size(detail.row.size)}</b>
            <p>{t.files(count(detail.files))}</p>
            <button className="link" onClick={() => api.reveal(scan, detail.row.id).catch(onError)}>{t.explorer}</button>
          </div>
        </div>
      )}
      {tip && (
        <div className="tip" style={{ left: Math.max(4, Math.min(tip.x + 14, innerWidth - 350)), top: Math.min(tip.y + 16, innerHeight - 110) }}>
          <div style={{ display: "flex", gap: 7, alignItems: "center" }}>
            <Chip verdict={tip.cell.verdict} />
            <b>{tip.cell.id === null ? t.small : tip.cell.verdict ? t[tip.cell.verdict] : tip.cell.name}</b>
            <span className="num">{size(tip.cell.size)}</span>
          </div>
          <div className="p"><PathText path={pathOf(tip.cell)} /></div>
        </div>
      )}
    </section>
  );
}
