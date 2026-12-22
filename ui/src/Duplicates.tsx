import { useEffect, useState, type ReactNode } from "react";
import { api, type CopyGroup, type Duplicates as Found } from "./api";
import { CleanFoot, type FootProps } from "./CleanFoot";
import { formatDate, useTexts } from "./i18n";
import { Icon, NamePath } from "./icons";
import { COPY_RULE, markOne } from "./marks";

const PAGE = 50;

type Props = FootProps & {
  scan: number; tabs: ReactNode; searching: boolean; onSearch: () => void; onSelect: (id: number) => void; onHide: () => void; onError: (e: unknown) => void;
};

/** Files with the same content. The search only starts with its button, because it reads whole files. */
export function Duplicates({ scan, tabs, searching, onSearch, onSelect, onHide, onError, ...foot }: Props) {
  const { t, size } = useTexts();
  /** `null` before the first search of this scan. */
  const [found, setFound] = useState<Found | null | undefined>(undefined);

  useEffect(() => {
    if (searching) return;
    let old = false;
    api.duplicates(scan, 0, PAGE).then((d) => !old && setFound(d), onError);
    return () => {
      old = true;
    };
  }, [scan, searching, onError]);

  const have = found?.rows.length ?? 0;
  const more = () =>
    api.duplicates(scan, have, PAGE).then((d) => d && setFound((now) => ({ ...d, rows: [...(now?.rows ?? []).slice(0, have), ...d.rows] })), onError);

  return (
    <section className="pane">
      <div className="ph">
        {tabs}
        <span className="grow" />
        <button className="btn icon" title={t.hideRecs} aria-label={t.hideRecs} onClick={onHide}><Icon name="right" /></button>
      </div>
      <div className="scroll">
        {searching ? (
          <Searching />
        ) : found === undefined ? (
          <p className="pad">{t.loading}</p>
        ) : (
          <>
            <div className="intro">
              {found && (found.total ? <p><b>{t.copyTotal(found.total, size(found.freed))}</b></p> : <p>{t.noCopies}</p>)}
              {!!found?.unread && <p>{t.copyUnread(found.unread)}</p>}
              <p>{found?.total ? t.copyHint : t.copyAbout}</p>
              <button className={found ? "btn" : "btn main"} disabled={foot.busy} onClick={onSearch}>{found ? t.copyAgain : t.copySearch}</button>
            </div>
            {found?.rows.map((g) => <GroupBox key={g.files[0]!.id} group={g} marks={foot.marks} onMarks={foot.onMarks} onSelect={onSelect} />)}
            {found && found.total > have && (
              <div className="ask"><button className="link" onClick={() => void more()}>{t.more(found.total - have)}</button></div>
            )}
          </>
        )}
      </div>
      <CleanFoot {...foot} />
    </section>
  );
}

function GroupBox({ group, marks, onMarks, onSelect }: { group: CopyGroup; onSelect: (id: number) => void } & Pick<FootProps, "marks" | "onMarks">) {
  const { t, lang, size } = useTexts();
  const left = group.count - group.files.filter((f) => marks.items.has(f.id)).length;
  return (
    <div className="group">
      <div className="ghead">
        <div className="t"><h3>{t.copies(group.count)}</h3><p>{t.copyFrees(size(group.freed))}</p></div>
      </div>
      {group.files.map((f) => {
        const on = marks.items.has(f.id);
        // One copy always stays. Rust checks it again.
        const last = !on && left <= 1;
        return (
          <label key={f.id} className="it copy" onClick={() => onSelect(f.id)}>
            <input type="checkbox" checked={on} disabled={last}
              onChange={(e) => { const want = e.target.checked; onMarks((m) => markOne(m, f.id, { size: f.size, verdict: "review", rule: COPY_RULE }, want)); }} />
            <span className="p">
              <NamePath path={f.path} />
              <small>{t.modified(formatDate(f.modified, lang))}</small>
              {last && <small><b>{t.copyLast}</b></small>}
              {f.synced && <small><b>{t.synced}</b></small>}
            </span>
            <span className="num">{size(f.size)}</span>
          </label>
        );
      })}
      {group.count > group.files.length && <p className="pad">{t.copyMore(group.count - group.files.length)}</p>}
    </div>
  );
}

function Searching() {
  const { t, size } = useTexts();
  const [[done, total], setAt] = useState<[number, number]>([0, 0]);
  const [stopping, setStopping] = useState(false);
  useEffect(() => {
    const timer = setInterval(() => api.duplicatesProgress().then(setAt, () => {}), 250);
    return () => clearInterval(timer);
  }, []);
  return (
    <div className="intro">
      <p role="status">{total ? t.copyReading : t.copyChoosing}</p>
      <div className="track" role="progressbar" aria-label={t.copyReading} aria-valuenow={total ? Math.round((done / total) * 100) : undefined}>
        <i className={total ? "" : "busy"} style={total ? { width: `${(done / total) * 100}%` } : undefined} />
      </div>
      {total > 0 && <p className="num">{t.progressOf(size(done), size(total))}</p>}
      <button className="btn" disabled={stopping} onClick={() => { setStopping(true); void api.cancelDuplicates(); }}>{t.cancel}</button>
    </div>
  );
}
