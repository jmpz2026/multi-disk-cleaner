import { useEffect, useState, type ReactNode } from "react";
import { api, type Changes as Found, type ChangeKind, type History } from "./api";
import { formatDate, useTexts } from "./i18n";
import { Icon, PathText } from "./icons";

const kinds: ChangeKind[] = ["grown", "new", "shrunk", "gone"];

type Props = { scan: number; fast: boolean; tabs: ReactNode; onSelect: (id: number) => void; onHide: () => void; onError: (e: unknown) => void };

/** Compares the current scan with an earlier one of the same drive. */
export function Changes({ scan, fast, tabs, onSelect, onHide, onError }: Props) {
  const { t, lang, size } = useTexts();
  const [history, setHistory] = useState<History | null>(null);
  const [past, setPast] = useState<number | null>(null);
  const [found, setFound] = useState<Found | null>(null);
  const [clearing, setClearing] = useState(false);

  useEffect(() => {
    let old = false;
    api.history(scan).then((h) => {
      if (old) return;
      setHistory(h);
      setPast(h.past[0]?.id ?? null);
    }, onError);
    return () => {
      old = true;
    };
  }, [scan, onError]);

  useEffect(() => {
    setFound(null);
    if (past === null) return;
    let old = false;
    api.changes(scan, past).then((c) => !old && setFound(c), onError);
    return () => {
      old = true;
    };
  }, [scan, past, onError]);

  async function clear() {
    try {
      await api.clearHistory();
      setHistory({ past: [], error: null });
      setPast(null);
      setClearing(false);
    } catch (e) {
      onError(e);
    }
  }

  const split = (path: string) => {
    const at = path.replace(/\\$/, "").lastIndexOf("\\") + 1;
    return [path.slice(0, at), path.slice(at)] as const;
  };
  const signed = (before: number, after: number) => `${after < before ? "−" : "+"}${size(Math.abs(after - before))}`;
  const chosen = history?.past.find((p) => p.id === past);
  return (
    <section className="pane">
      <div className="ph">
        {tabs}
        <span className="grow" />
        <button className="btn icon" title={t.hideRecs} aria-label={t.hideRecs} onClick={onHide}><Icon name="right" /></button>
      </div>
      <div className="scroll">
        {!history && <p className="pad">{t.loading}</p>}
        {history?.error && <div className="warn inpane"><Icon name="warn" /><span>{t.notSaved} {history.error}</span></div>}
        {history && !history.past.length && <p className="pad">{t.noPast}</p>}
        {chosen && (
          <div className="since">
            <label>
              {t.since}
              <select className="btn" value={chosen.id} onChange={(e) => setPast(Number(e.target.value))}>
                {history!.past.map((p) => (
                  <option key={p.id} value={p.id}>{`${formatDate(p.at, lang)} (${p.fast ? t.fast : t.normal})`}</option>
                ))}
              </select>
            </label>
            {chosen.fast !== fast && <div className="warn"><Icon name="warn" /><span>{t.otherMode}</span></div>}
            {found && <p>{t.inTotal} <b className="num">{signed(found.before, found.after)}</b></p>}
          </div>
        )}
        {chosen && !found && <p className="pad">{t.loading}</p>}
        {found && !found.rows.length && <p className="pad">{t.noChanges}</p>}
        {kinds.map((k) => {
          const rows = (found?.rows ?? []).filter((r) => r.kind === k);
          if (!rows.length) return null;
          return (
            <div key={k}>
              <div className="sec"><h2>{t.changeKinds[k]}</h2></div>
              {rows.map((r) => {
                const [dir, name] = split(r.path);
                const body = (
                  <>
                    <span className="p">
                      <b>{name}</b>
                      {dir && <small><PathText path={dir} /></small>}
                      {r.before !== null && r.id !== null && <small>{t.fromTo(size(r.before), size(r.after))}</small>}
                      {r.kind === "new" && <small>{t.nowTakes(size(r.after))}</small>}
                    </span>
                    <span className="num">{r.kind !== "new" && signed(r.before ?? 0, r.after)}</span>
                  </>
                );
                return r.id === null ? (
                  <div key={r.path} className="it change">{body}</div>
                ) : (
                  <button key={r.path} className="it change" onClick={() => onSelect(r.id!)}>{body}</button>
                );
              })}
            </div>
          );
        })}
        {!!found?.hidden && <p className="pad">{t.moreChanges(found.hidden)}</p>}
      </div>
      {!!history?.past.length && (
        <div className="foot">
          {clearing ? (
            <>
              <p role="alert">{t.clearAsk}</p>
              {/* First, where the other button was: a double click must not clear anything. */}
              <button className="btn" autoFocus onClick={() => setClearing(false)}>{t.cancel}</button>
              <button className="btn main" onClick={() => void clear()}>{t.clearHistory}</button>
            </>
          ) : (
            <>
              <button className="btn" onClick={() => setClearing(true)}>{t.clearHistory}</button>
              <p>{t.historyNote}</p>
            </>
          )}
        </div>
      )}
    </section>
  );
}
