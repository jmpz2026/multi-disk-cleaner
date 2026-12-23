import { useEffect, useRef, useState, type FormEvent, type KeyboardEvent, type ReactNode } from "react";
import { api, asError, type AiOffer, type AiProvider, type AiResult, type AiSettings, type ApiError } from "./api";
import { errorText, formatCost, useTexts } from "./i18n";
import { Icon } from "./icons";

type Props = { scan: number; /** Only to choose the provider. */ onlySetup?: boolean; onClose: (explained: boolean) => void };

/** Scheme, host and port, like Rust does it. Rust checks it again. */
export function serverOf(url: string): string | null {
  try {
    const u = new URL(url.trim());
    return u.protocol === "https:" || u.protocol === "http:" ? u.origin : null;
  } catch {
    return null;
  }
}
const isLocal = (server: string | null) => !!server && /^https?:\/\/(localhost|127\.0\.0\.1|\[::1\])(:\d+)?$/.test(server);
export const needsSetup = ["bad-url", "no-key", "not-accepted", "model-not-found"];

/** Nothing is sent until the user has seen how many folders go, where and for how much. */
export function AiDialog({ scan, onlySetup, onClose }: Props) {
  const { t, lang, size, count } = useTexts();
  const [settings, setSettings] = useState<AiSettings | null>(null);
  const [setup, setSetup] = useState(false);
  const [offer, setOffer] = useState<AiOffer | null>(null);
  const [running, setRunning] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [done, setDone] = useState(0);
  const [result, setResult] = useState<AiResult | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const dialog = useRef<HTMLDialogElement>(null);

  async function ask() {
    setError(null);
    setOffer(null);
    try {
      setOffer(await api.aiEstimate(scan, lang));
      setSetup(false);
    } catch (e) {
      const x = asError(e);
      if (needsSetup.includes(x.code)) setSetup(true);
      else setError(x);
    }
  }
  useEffect(() => {
    if (!dialog.current?.open) dialog.current?.showModal();
    api.aiSettings().then((s) => {
      setSettings(s);
      if (s.current && !onlySetup) void ask();
      else setSetup(true);
    }, (e) => setError(asError(e)));
  }, []); // eslint-disable-line
  useEffect(() => {
    if (!running) return;
    const timer = setInterval(() => api.aiProgress().then(setDone, () => {}), 300);
    return () => clearInterval(timer);
  }, [running]);

  async function start(o: AiOffer) {
    setRunning(true);
    setError(null);
    try {
      setResult(await api.aiAnalyze(scan, lang, o.server, o.model));
    } catch (e) {
      setError(asError(e));
    } finally {
      setRunning(false);
    }
  }

  const close = () => onClose(!!result?.explained);
  const cost = (c: number | null, local: boolean) => (local ? t.aiLocalCost : c === null ? t.aiNoPrice : t.aiCost(formatCost(c, lang)));
  let title = t.aiTitle;
  let body: ReactNode;
  let foot: ReactNode = <button className="btn" onClick={close}>{t.close}</button>;
  if (result) {
    title = result.cancelled ? t.aiStopped : t.aiDone(result.explained);
    body = (
      <>
        {result.error && <div className="warn" role="alert"><Icon name="warn" /><span>{errorText(result.error, lang)}</span></div>}
        {result.unanswered > 0 && <p>{t.aiUnanswered(result.unanswered)}</p>}
        {result.from_cache > 0 && <p>{t.aiFromCache(result.from_cache)}</p>}
        <p>{t.aiUsed(count(result.usage.input), count(result.usage.output))} {offer && cost(result.cost, offer.local)}</p>
        {result.cancelled && <p>{t.aiStoppedCost}</p>}
        <p>{t.aiMayFail}</p>
      </>
    );
    foot = <button className="btn main" autoFocus onClick={close}>{t.close}</button>;
  } else if (running && offer) {
    title = t.aiRunning;
    body = (
      <>
        <p role="status">{stopping ? t.aiStopping : t.progress(done, offer.folders)}</p>
        <div className="track" style={{ width: "100%", margin: "12px 0" }}><i style={{ width: `${(done / Math.max(1, offer.folders)) * 100}%` }} /></div>
      </>
    );
    foot = <button className="btn" disabled={stopping} onClick={() => { setStopping(true); void api.aiCancel(); }}>{t.stop}</button>;
  } else if (setup && settings) {
    return (
      <Frame dialog={dialog} title={t.aiSetup} onCancel={close}>
        <Setup settings={settings} save={onlySetup ? t.save : t.aiSave} onClose={close} onSaved={(s) => { if (onlySetup) return close(); setSettings(s); void ask(); }} />
      </Frame>
    );
  } else if (offer) {
    const fresh = offer.folders - offer.cached;
    body = offer.folders === 0 ? <p>{t.aiNothing}</p> : (
      <>
        <p>{t.aiFolders(offer.folders, size(offer.size))}</p>
        {offer.cached > 0 && <p>{t.aiFromCache(offer.cached)}</p>}
        <p><b>{fresh ? cost(offer.estimate.cost, offer.local) : t.aiNoSend}</b> {fresh > 0 && !offer.local && offer.estimate.cost !== null && t.aiRough}</p>
        <p>{offer.local ? t.aiStays : t.aiSends(offer.server)}</p>
        <p>{t.aiModel}: <code>{offer.model}</code> <button className="link" onClick={() => setSetup(true)}>{t.aiChange}</button></p>
      </>
    );
    foot = (
      <>
        <button className="btn" autoFocus onClick={close}>{t.close}</button>
        {offer.folders > 0 && <button className="btn main" onClick={() => void start(offer)}>{t.aiStart}</button>}
      </>
    );
  } else if (!error) {
    body = <p>{t.loading}</p>;
  }
  return (
    <Frame dialog={dialog} title={title} onCancel={() => { if (!running) close(); }}>
      <div className="list ai">
        {error && <div className="warn" role="alert"><Icon name="warn" /><span>{errorText(error, lang)}</span></div>}
        {body}
      </div>
      <footer>{foot}</footer>
    </Frame>
  );
}

export function Frame(p: { dialog: React.RefObject<HTMLDialogElement | null>; title: string; onCancel: () => void; children: ReactNode }) {
  return (
    <dialog ref={p.dialog} aria-labelledby="ai-title" onCancel={(e) => { e.preventDefault(); p.onCancel(); }}>
      <header><h2 id="ai-title">{p.title}</h2></header>
      {p.children}
    </dialog>
  );
}

function Setup({ settings, save: label, onSaved, onClose }: { settings: AiSettings; save: string; onSaved: (s: AiSettings) => void; onClose: () => void }) {
  const { t, lang } = useTexts();
  const first = settings.providers.find((p) => p.id === settings.current) ?? settings.providers[0]!;
  const [now, setNow] = useState<AiProvider>(first);
  const [url, setUrl] = useState(first.base_url);
  const [model, setModel] = useState(first.model);
  const [key, setKey] = useState("");
  const [forget, setForget] = useState(false);
  const [agreed, setAgreed] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<ApiError | null>(null);
  /** What the list of models was asked with. It changes when a field is left, not on every letter. */
  const [asked, setAsked] = useState({ url: first.base_url, key: "", again: 0 });
  const [list, setList] = useState<{ ids?: string[]; error?: ApiError } | null>(null);

  const server = serverOf(url);
  const local = isLocal(server);
  /** What is saved belongs to one server. */
  const same = server === now.server;
  const hasKey = same && now.has_key;
  const notice = !!server && !local && !(same && now.accepted);
  /** Whether the list was asked with what is written now. */
  const fresh = asked.url === url && asked.key === key.trim();
  const canAsk = !!server && (local || hasKey || !!key.trim());
  const found = fresh && canAsk ? list : null;
  const options = found?.ids ?? now.models;
  const offered = options.includes(model);
  const ready = !!server && offered && (!notice || agreed === server);

  useEffect(() => {
    setList(null);
    if (!canAsk || !fresh) return;
    let old = false;
    api.aiModels(now.id, asked.url, asked.key || null).then((ids) => old || setList({ ids }), (x) => old || setList({ error: asError(x) }));
    return () => { old = true; };
    // Only what the user left written, not every change of the form.
  }, [now.id, asked]);

  function look() {
    if (!fresh) setAsked({ url, key: key.trim(), again: 0 });
  }
  /** Enter asks for the models before it can save. */
  function enter(e: KeyboardEvent) {
    if (e.key !== "Enter" || fresh) return;
    e.preventDefault();
    look();
  }
  function choose(id: string) {
    const p = settings.providers.find((x) => x.id === id)!;
    setNow(p);
    setUrl(p.base_url);
    setModel(p.model);
    setKey("");
    setAsked({ url: p.base_url, key: "", again: 0 });
    setForget(false);
    setAgreed(null);
    setError(null);
  }
  async function save(e: FormEvent) {
    e.preventDefault();
    setSaving(true);
    setError(null);
    try {
      const change = { provider: now.id, base_url: url, model, key: forget ? "" : key.trim() || null, accept: notice ? server : null };
      onSaved(await api.aiSave(change));
    } catch (x) {
      setError(asError(x));
    } finally {
      setSaving(false);
    }
  }
  return (
    <form onSubmit={save}>
      <div className="list ai">
        {error && <div className="warn" role="alert"><Icon name="warn" /><span>{errorText(error, lang)}</span></div>}
        <label>{t.aiProvider}
          <select className="btn" value={now.id} onChange={(e) => choose(e.target.value)}>
            {settings.providers.map((p) => <option key={p.id} value={p.id}>{t.aiNames[p.id] ?? p.id}</option>)}
          </select>
        </label>
        {!now.fixed_url && (
          <label>{t.aiUrl}
            <input value={url} spellCheck={false} placeholder="https://" onBlur={look} onKeyDown={enter} onChange={(e) => { setUrl(e.target.value); setForget(false); }} />
          </label>
        )}
        <label>{t.aiModel}
          <select className="btn" value={offered ? model : ""} disabled={!options.length} onChange={(e) => setModel(e.target.value)}>
            {!offered && <option value="" disabled>{options.length || found?.error ? t.aiPick : !server ? t.aiNeedUrl : !canAsk ? t.aiNeedKey : t.aiLoading}</option>}
            {options.map((m) => <option key={m} value={m}>{m}</option>)}
          </select>
        </label>
        {found?.ids && model && !offered && <p role="status">{t.aiGone(model)}</p>}
        {found?.error && (
          <div className="warn" role="alert">
            <Icon name="warn" />
            <div>
              <p>{errorText(found.error, lang)}</p>
              <button type="button" className="btn" onClick={() => setAsked({ ...asked, again: asked.again + 1 })}>{t.aiRetry}</button>
            </div>
          </div>
        )}
        <label>{local ? t.aiKeyOptional : t.aiKey}
          <input type="password" autoComplete="off" value={key} disabled={forget} placeholder={hasKey ? t.aiKeySaved : ""} onBlur={look} onKeyDown={enter} onChange={(e) => setKey(e.target.value)} />
        </label>
        <p>{t.aiKeyPlace}</p>
        {hasKey && <label className="tick"><input type="checkbox" checked={forget} onChange={(e) => setForget(e.target.checked)} />{t.aiForget}</label>}
        {notice && (
          <div className="warn">
            <Icon name="warn" />
            <div>
              <p>{t.aiNotice(server)}</p>
              {model === "claude-opus-5-6" && <p>{t.aiRetention}</p>}
              <label className="tick"><input type="checkbox" checked={agreed === server} onChange={(e) => setAgreed(e.target.checked ? server : null)} />{t.aiAgree}</label>
            </div>
          </div>
        )}
      </div>
      <footer>
        <button type="button" className="btn" onClick={onClose}>{t.cancel}</button>
        <button className="btn main" disabled={!ready || saving}>{label}</button>
      </footer>
    </form>
  );
}
