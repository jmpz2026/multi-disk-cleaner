import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, type Advised, type Group, type Item, type Page, type Verdict } from "./api";
import { useTexts } from "./i18n";
import { AdviceText, Chip, Icon, PathText } from "./icons";
import { AI_RULE, markCommand, markedSize, markGroup, markOne, noMarks, type Marks } from "./marks";

const verdicts: Verdict[] = ["safe", "review", "keep"];

type Props = {
  scan: number; tabs: ReactNode; marks: Marks; onMarks: (f: (m: Marks) => Marks) => void; onSelect: (id: number) => void;
  onReview: () => void; answers: number; onAskAi: () => void; busy: boolean; onHide: () => void; onError: (e: unknown) => void;
};

export function Recommendations({ scan, tabs, marks, onMarks, onSelect, onReview, answers, onAskAi, busy, onHide, onError }: Props) {
  const { t, size } = useTexts();
  const [groups, setGroups] = useState<Group[] | null>(null);
  useEffect(() => {
    let old = false;
    api.groups(scan).then((g) => !old && setGroups(g), onError);
    return () => {
      old = true;
    };
  }, [scan, onError]);

  const [advised, setAdvised] = useState<Advised[]>([]);
  useEffect(() => {
    let old = false;
    api.aiAdvice(scan).then((a) => !old && setAdvised(a), onError);
    return () => {
      old = true;
    };
  }, [scan, answers, onError]);

  const any = marks.items.size + marks.commands.size > 0;
  const total = markedSize(marks);

  async function markSafe() {
    const safe = (groups ?? []).filter((g) => g.verdict === "safe");
    const ids = await Promise.all(safe.map((g) => api.safeIds(scan, g.rule)));
    onMarks((m) => safe.reduce((now, g, i) => markGroup(now, g, ids[i]!, true), m));
  }

  return (
    <section className="pane">
      <div className="ph">
        {tabs}
        <span className="grow" />
        <button className="btn icon" title={t.hideRecs} aria-label={t.hideRecs} onClick={onHide}><Icon name="right" /></button>
      </div>
      <div className="scroll">
        {!groups && <p className="pad">{t.loading}</p>}
        {groups?.length === 0 && <p className="pad">{t.noRecs}</p>}
        {verdicts.map((v) => {
          const of = (groups ?? []).filter((g) => g.verdict === v);
          if (!of.length) return null;
          return (
            <div key={v}>
              <div className="sec">
                <Chip verdict={v} />
                <h2>{t[v]}</h2>
                <span style={{ color: "var(--ink2)", fontSize: 13 }}>{t[`${v}Hint`]}</span>
                <span className="num">{size(of.reduce((n, g) => n + g.size, 0))}</span>
              </div>
              {of.map((g) => <GroupBox key={g.rule} {...{ scan, group: g, marks, onMarks, onSelect, onError }} />)}
            </div>
          );
        })}
        {groups && (
          <div>
            <div className="sec">
              <h2>{t.aiSection}</h2>
              {advised.length > 0 && <span style={{ color: "var(--ink2)", fontSize: 13 }}>{t.aiSectionHint}</span>}
            </div>
            <div className="ask"><button className="btn" onClick={onAskAi}>{advised.length ? t.aiAgain : t.aiExplain}</button></div>
            {advised.map((a) => (
              <label key={a.id} className="it said" onClick={() => onSelect(a.id)}>
                {a.advice.risk === "review" ? (
                  <input type="checkbox" checked={marks.items.has(a.id)}
                    onChange={(e) => { const want = e.target.checked; onMarks((m) => markOne(m, a.id, { size: a.size, verdict: "review", rule: AI_RULE }, want)); }} />
                ) : (
                  <span className="gap" />
                )}
                <span className="p">
                  <PathText path={a.path} />
                  <AdviceText advice={a.advice} />
                  <span className="risk"><Chip verdict={a.advice.risk} /> {t[a.advice.risk]}</span>
                  {a.synced && <small><b>{t.synced}</b></small>}
                </span>
                <span className="num">{size(a.size)}</span>
              </label>
            ))}
          </div>
        )}
      </div>
      <div className="foot">
        {any ? (
          <button className="link" onClick={() => onMarks(() => noMarks)}>{t.unmark}</button>
        ) : (
          groups?.some((g) => g.verdict === "safe") && <button className="link" onClick={() => markSafe().catch(onError)}>{t.markSafe}</button>
        )}
        <button className="btn main" disabled={!any || busy} onClick={onReview}>{!any ? t.nothing : total ? t.clean(size(total)) : t.reviewClean}</button>
        <p>{t.binNote}</p>
      </div>
    </section>
  );
}

type GroupProps = Pick<Props, "scan" | "marks" | "onMarks" | "onSelect" | "onError"> & { group: Group };

function GroupBox({ scan, group, marks, onMarks, onSelect, onError }: GroupProps) {
  const { t, lang, size } = useTexts();
  const { rule, verdict } = group;
  const [open, setOpen] = useState(verdict === "review");
  const [items, setItems] = useState<Page<Item> | null>(null);
  /** How many can be marked. Less than `count` if some are only in the cloud. */
  const [markable, setMarkable] = useState(group.count);
  const box = useRef<HTMLInputElement>(null);

  let on = 0;
  if (verdict !== "keep") for (const m of marks.items.values()) if (m.rule === rule && m.verdict === verdict) on++;
  useEffect(() => {
    if (box.current) box.current.indeterminate = on > 0 && on < markable;
  });

  const have = items?.rows.length ?? 0;
  const more = () =>
    api.items(scan, rule, verdict, have, have ? 100 : 5)
      .then((p) => setItems((now) => ({ total: p.total, rows: [...(now?.rows ?? []).slice(0, have), ...p.rows] })), onError);
  useEffect(() => {
    if (open && !items) void more();
  }, [open]); // eslint-disable-line

  const title = group.text.title[lang];
  return (
    <div className="group">
      <div className="ghead">
        {verdict === "safe" ? (
          <input ref={box} type="checkbox" aria-label={title} checked={on > 0 && on >= markable}
            onChange={(e) => {
              const want = e.target.checked;
              api.safeIds(scan, rule).then((ids) => {
                setMarkable(ids.length);
                onMarks((m) => markGroup(m, group, ids, want));
              }, onError);
            }} />
        ) : (
          <span className="gap" />
        )}
        <div className="t">
          <h3>{title}</h3>
          <p>{group.text.effect[lang]}</p>
          {group.external && <p>{t.external}</p>}
          {verdict !== "review" && (
            <button className="link" aria-expanded={open} onClick={() => setOpen(!open)}>{open ? t.hide : t.see(group.count)}</button>
          )}
          {group.command && (
            <label className="cmd">
              <input type="checkbox" checked={marks.commands.has(rule)}
                onChange={(e) => { const want = e.target.checked; onMarks((m) => markCommand(m, rule, want)); }} />
              <span>{t.useCommand}<br /><code>{group.command.line}</code></span>
            </label>
          )}
        </div>
        <span className="num">{size(group.size)}</span>
      </div>
      {open && items?.rows.map((i) => (
        <label key={i.id} className="it" onClick={() => onSelect(i.id)}>
          {verdict !== "keep" && (
            <input type="checkbox" disabled={i.cloud} checked={marks.items.has(i.id)}
              onChange={(e) => { const want = e.target.checked; onMarks((m) => markOne(m, i.id, { size: i.size, verdict, rule }, want)); }} />
          )}
          <span className="p">
            <PathText path={i.path} />
            {i.idle_days !== null && <small>{t.idle(i.idle_days)}</small>}
            {i.cloud ? <small>{t.cloud}</small> : i.synced && <small><b>{t.synced}</b></small>}
          </span>
          <span className="num">{size(i.size)}</span>
        </label>
      ))}
      {open && items && items.total > have && (
        <div className="it more"><button className="link" onClick={() => void more()}>{t.more(items.total - have)}</button></div>
      )}
    </div>
  );
}
