import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, asError, type ApiError, type Cleaned, type Done, type PlanView } from "./api";
import { errorText, reasonText, useTexts } from "./i18n";
import { Chip, Icon, PathText } from "./icons";

type Props = { scan: number; plan: PlanView; onCancel: () => void; onDone: () => void };

/** Shows the exact list, and only then sends its token. */
export function CleanDialog({ scan, plan, onCancel, onDone }: Props) {
  const { t, lang, size } = useTexts();
  const [running, setRunning] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [count, setCount] = useState(0);
  const [result, setResult] = useState<Cleaned | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const dialog = useRef<HTMLDialogElement>(null);
  const safeButton = useRef<HTMLButtonElement>(null);
  const actions = plan.items.length + plan.commands.length;

  useEffect(() => {
    if (!dialog.current?.open) dialog.current?.showModal();
    safeButton.current?.focus();
  }, []);
  useEffect(() => {
    if (!running) return;
    const timer = setInterval(() => api.cleanProgress().then(setCount, () => {}), 200);
    return () => clearInterval(timer);
  }, [running]);

  async function start() {
    setRunning(true);
    try {
      setResult(await api.clean(scan, plan.token));
    } catch (e) {
      setError(asError(e));
    } finally {
      setRunning(false);
    }
  }

  const over = result || error;
  let body: ReactNode;
  if (over) {
    body = <Result result={result} error={error} plan={plan} onDone={onDone} />;
  } else if (running) {
    body = (
      <>
        <header>
          <h2 id="clean-title">{t.cleaning}</h2>
          <p role="status">{stopping ? t.stopping : t.progress(count, actions)}</p>
        </header>
        <div className="list"><div className="track" style={{ width: "100%", margin: "12px 0" }}><i style={{ width: `${(count / actions) * 100}%` }} /></div></div>
        <footer>
          <button className="btn" disabled={stopping} onClick={() => { setStopping(true); void api.cancelClean(); }}>{t.stop}</button>
        </footer>
      </>
    );
  } else {
    const text = plan.items.length ? t.confirmText(plan.items.length, size(plan.size)) : plan.commands.length ? t.onlyCommands : t.emptyPlan;
    body = (
      <>
        <header><h2 id="clean-title">{t.confirmTitle}</h2><p>{text}</p></header>
        <div className="list">
          {plan.commands.length > 0 && (
            <>
              <h3>{t.commands}</h3>
              <div className="warn"><Icon name="warn" /><b>{t.commandWarning}</b></div>
              {plan.commands.map((c) => (
                <div key={c.line} className="li"><Icon name="command" /><span className="p"><code>{c.line}</code><small>{c.warning[lang]}</small></span></div>
              ))}
            </>
          )}
          {plan.items.length > 0 && <h3>{t.toBin}</h3>}
          {plan.items.map((i) => (
            <div key={i.path} className="li">
              <Chip verdict={i.verdict} />
              <span className="p"><PathText path={i.path} /><small>{i.ai && <b>{t.ai}: </b>}{i.copy ? <>{t.copyStays} <PathText path={i.copy} /></> : i.effect[lang]}</small>{i.synced && <small><b>{t.synced}</b></small>}</span>
              <span className="num">{size(i.size)}</span>
            </div>
          ))}
          {plan.refused.length > 0 && <h3>{t.skipped}</h3>}
          {plan.refused.map((r) => (
            <div key={r.path} className="li"><Icon name="warn" /><span className="p"><PathText path={r.path} /><small>{reasonText(r.reason, lang)}</small></span></div>
          ))}
        </div>
        <footer>
          <button ref={safeButton} className="btn" onClick={onCancel}>{t.back}</button>
          {actions > 0 && (
            <button className="btn main" onClick={start}>
              {!plan.commands.length ? t.moveToBin : plan.items.length ? t.moveAndRun : t.runCommand}
            </button>
          )}
        </footer>
      </>
    );
  }
  return (
    <dialog ref={dialog} aria-labelledby="clean-title" onCancel={(e) => { e.preventDefault(); if (over) onDone(); else if (!running) onCancel(); }}>
      {body}
    </dialog>
  );
}

function Result({ result, error, plan, onDone }: { result: Cleaned | null; error: ApiError | null; plan: PlanView; onDone: () => void }) {
  const { t, lang, size } = useTexts();
  const done = result?.done ?? [];
  const pick = (f: (d: Done) => boolean) => done.filter(f);
  const moved = pick((d) => "recycled" in d.outcome);
  const skipped = pick((d) => "skipped" in d.outcome);
  const ran = pick((d) => "command-done" in d.outcome);
  const bad = pick((d) => "failed" in d.outcome || "partial" in d.outcome || "not-in-bin" in d.outcome);
  const problem = error ? errorText(error, lang) : result?.error;
  const title = moved.length ? t.inBin(size(moved.reduce((n, d) => n + d.size, 0))) : ran.length && !plan.items.length ? t.commandsDone : t.nothingMoved;
  const why = (d: Done) => {
    const o = d.outcome;
    if ("skipped" in o) return reasonText(o.skipped, lang);
    if ("partial" in o) return `${t.partial} ${o.partial}`;
    if ("not-in-bin" in o) return `${t.notInBin} ${o["not-in-bin"]}`;
    if ("failed" in o) return o.failed;
    return "";
  };
  const line = (d: Done, icon: "safe" | "warn") => (
    <div key={d.what} className="li"><Icon name={icon} /><span className="p"><PathText path={d.what} />{why(d) && <small>{why(d)}</small>}</span>{d.size > 0 && <span className="num">{size(d.size)}</span>}</div>
  );
  return (
    <>
      <header><h2 id="clean-title">{title}</h2>{moved.length > 0 && <p>{t.binResult}</p>}</header>
      <div className="list">
        {problem && <div className="warn" role="alert"><Icon name="warn" /><span>{problem}</span></div>}
        {bad.length > 0 && <h3>{t.failed}</h3>}
        {bad.map((d) => line(d, "warn"))}
        {skipped.length > 0 && <h3>{t.skipped}</h3>}
        {skipped.map((d) => line(d, "warn"))}
        {ran.length > 0 && <h3>{t.commands}</h3>}
        {ran.map((d) => {
          const o = d.outcome as Extract<Done["outcome"], { "command-done": unknown }>;
          const c = o["command-done"];
          return (
            <div key={d.what} className="li"><Icon name={c.code === 0 ? "safe" : "warn"} />
              <span className="p">{d.what}<small>{t.exit(c.code)}{c.freed > 0 && `. ${t.freed(size(c.freed))}`}</small>{c.code !== 0 && <small>{c.output}</small>}</span>
            </div>
          );
        })}
        {moved.length > 0 && <h3>{t.moved}</h3>}
        {moved.map((d) => line(d, "safe"))}
      </div>
      <footer>
        {moved.length > 0 && <button className="btn" onClick={() => void api.openBin()}>{t.openBin}</button>}
        <button className="btn main" autoFocus onClick={onDone}>{t.close}</button>
      </footer>
    </>
  );
}
