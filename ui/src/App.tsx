import { useCallback, useEffect, useState } from "react";
import { api, asError, type ApiError, type Drive, type PlanView, type Summary } from "./api";
import { AiDialog } from "./AiDialog";
import { Changes } from "./Changes";
import { Chat, useChat } from "./Chat";
import { CleanDialog } from "./CleanDialog";
import { DiskStrip } from "./DiskStrip";
import { Duplicates } from "./Duplicates";
import { FolderTree } from "./FolderTree";
import { errorText, LangContext, texts, formatSize, useTexts, type Lang } from "./i18n";
import { Icon } from "./icons";
import { MapPane, type ColorBy } from "./MapPane";
import { noMarks, type Marks } from "./marks";
import { Recommendations } from "./Recommendations";
import { UpdateDialog } from "./UpdateDialog";

type Theme = "light" | "dark";

function remembered<T extends string>(key: string, allowed: readonly T[], otherwise: T): T {
  const v = localStorage.getItem(key) as T | null;
  return v && allowed.includes(v) ? v : otherwise;
}

export function App() {
  const [lang, setLang] = useState<Lang>(() => remembered("lang", ["es", "en"], navigator.language.startsWith("es") ? "es" : "en"));
  const [theme, setTheme] = useState<Theme>(() =>
    remembered("theme", ["light", "dark"], window.matchMedia?.("(prefers-color-scheme: dark)").matches ? "dark" : "light"),
  );
  const [drives, setDrives] = useState<Drive[]>([]);
  const [letter, setLetter] = useState("C");
  const [fast, setFast] = useState(true);
  const [scanning, setScanning] = useState(false);
  const [summary, setSummary] = useState<Summary | null>(null);
  /** Changes after each cleanup, so every panel asks again. */
  const [version, setVersion] = useState(0);
  const [error, setError] = useState<ApiError | null>(null);
  const [selected, setSelected] = useState(0);
  const [root, setRoot] = useState(0);
  const [colorBy, setColorBy] = useState<ColorBy>("verdict");
  const [marks, setMarks] = useState<Marks>(noMarks);
  const [asking, setAsking] = useState(false);
  /** Changes when there are new AI answers. */
  const [answers, setAnswers] = useState(0);
  const [plan, setPlan] = useState<PlanView | null>(null);
  const [preparing, setPreparing] = useState(false);
  const [showTree, setShowTree] = useState(true);
  const [showRecs, setShowRecs] = useState(true);
  const [side, setSide] = useState<"recs" | "changes" | "duplicates" | "chat">("recs");
  /** Kept here because the search goes on while another view is open. */
  const [searching, setSearching] = useState(false);
  const [newer, setNewer] = useState<string | null>(null);
  const [hideNewer, setHideNewer] = useState(false);
  const [updating, setUpdating] = useState(false);
  const chat = useChat(summary?.scan ?? null, lang);
  const t = texts[lang];

  useEffect(() => {
    document.documentElement.lang = lang;
    localStorage.setItem("lang", lang);
  }, [lang]);
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    localStorage.setItem("theme", theme);
  }, [theme]);

  const fail = useCallback((e: unknown) => {
    const x = asError(e);
    if (x.code !== "cancelled") setError(x);
  }, []);

  useEffect(() => {
    api.drives().then((d) => {
      setDrives(d);
      setLetter((now) => (d.some((x) => x.letter === now) ? now : (d[0]?.letter ?? now)));
    }, fail);
  }, [fail]);

  useEffect(() => {
    // Without a connection there is nothing to say. The button in the dialog does tell.
    api.updateStatus().then((s) => (s.auto ? api.updateCheck() : null)).then(setNewer, () => {});
  }, []);

  const ntfs = drives.find((d) => d.letter === letter)?.ntfs ?? false;

  async function scan(quick: boolean) {
    setFast(quick);
    setError(null);
    setScanning(true);
    try {
      const s = await api.scan(letter, quick && ntfs);
      setSummary(s);
      setMarks(noMarks);
      setSelected(0);
      setRoot(0);
      setVersion((v) => v + 1);
    } catch (e) {
      fail(e);
    } finally {
      setScanning(false);
    }
  }

  async function review() {
    if (!summary) return;
    setPreparing(true);
    try {
      const list = [...marks.items].map(([id, m]) => ({ id, ack: m.ack }));
      setPlan(await api.prepare(summary.scan, list, [...marks.commands]));
    } catch (e) {
      fail(e);
    } finally {
      setPreparing(false);
    }
  }

  async function search() {
    if (!summary) return;
    setError(null);
    setSearching(true);
    try {
      await api.findDuplicates(summary.scan);
    } catch (e) {
      fail(e);
    } finally {
      setSearching(false);
    }
  }

  async function cleaned() {
    setPlan(null);
    setMarks(noMarks);
    if (!summary) return;
    try {
      setSummary(await api.summary(summary.scan));
      // The selected folder may be in the bin now.
      setSelected(0);
      setRoot(0);
      setVersion((v) => v + 1);
    } catch (e) {
      fail(e);
    }
  }

  const tabs = <Choice label={t.view} value={side} onChange={setSide} options={[["recs", t.recs], ["changes", t.changes], ["duplicates", t.duplicates], ["chat", t.chat]]} />;
  const ready = summary && !scanning;
  const columns = [showTree ? "" : "noL", showRecs ? "" : "noR"].join(" ").trim();

  return (
    <LangContext value={lang}>
      <div className="bar">
        <h1>Multi Disk Cleaner</h1>
        <select className="btn" aria-label={t.drive} value={letter} disabled={scanning} onChange={(e) => setLetter(e.target.value)}>
          {drives.map((d) => (
            <option key={d.letter} value={d.letter}>
              {`${d.letter}: ${d.label} (${formatSize(d.total, lang)})`}
            </option>
          ))}
        </select>
        {ready && (
          <>
            <Choice label={t.mode} value={fast && ntfs ? "fast" : "normal"} onChange={(v) => setFast(v === "fast")}
              options={ntfs ? [["fast", t.fast], ["normal", t.normal]] : [["normal", t.normal]]} />
            <button className="btn" disabled={searching} onClick={() => scan(fast)}>{t.scanAgain}</button>
          </>
        )}
        <span className="grow" />
        <Choice label={t.language} value={lang} onChange={setLang} options={[["es", "ES"], ["en", "EN"]]} />
        <button className="btn icon" aria-label={t.updates} title={t.updates} onClick={() => setUpdating(true)}><Icon name="update" /></button>
        <button className="btn icon" aria-label={t.theme} title={t.theme} onClick={() => setTheme(theme === "dark" ? "light" : "dark")}>
          <Icon name="theme" />
        </button>
      </div>

      <div>
        {error && (
          <div className="notice bad" role="alert">
            <Icon name="warn" />
            <span>{errorText(error, lang)}</span>
            <button className="btn icon" aria-label={t.dismiss} onClick={() => setError(null)}><Icon name="close" /></button>
          </div>
        )}
        {newer && !hideNewer && (
          <div className="notice" role="status">
            <Icon name="update" />
            <span>{t.updateFound(newer)}</span>
            <button className="btn" onClick={() => setUpdating(true)}>{t.updateSee}</button>
            <button className="btn icon" aria-label={t.dismiss} onClick={() => setHideNewer(true)}><Icon name="close" /></button>
          </div>
        )}
        {ready && summary.changed && (
          <div className="notice" role="status"><Icon name="warn" /><span>{t.changed}</span></div>
        )}
        {ready && <DiskStrip summary={summary} marks={marks} />}
      </div>

      <main className={ready ? columns : ""}>
        {scanning ? (
          <Scanning letter={letter} />
        ) : !summary ? (
          <div className="over">
            <h2>{t.startTitle}</h2>
            <p>{t.startText}</p>
            <div className="modes">
              <button className="btn main" disabled={!ntfs} onClick={() => scan(true)}>{t.startFast}</button>
              <button className="btn" disabled={!drives.length} onClick={() => scan(false)}>{t.startNormal}</button>
            </div>
            <p>{drives.length > 0 && !ntfs ? t.onlyNtfs : t.startHint}</p>
          </div>
        ) : (
          <>
            {showTree && (
              <FolderTree key={`tree-${summary.scan}-${version}`} scan={summary.scan} selected={selected} onSelect={setSelected}
                onEnter={setRoot} onHide={() => setShowTree(false)} onError={fail} />
            )}
            <MapPane scan={summary.scan} version={version + answers} root={root} selected={selected} marks={marks} colorBy={colorBy}
              onColorBy={setColorBy} onSelect={setSelected} onRoot={setRoot} onError={fail}
              onShowTree={showTree ? null : () => setShowTree(true)} onShowRecs={showRecs ? null : () => setShowRecs(true)} />
            {showRecs && side === "changes" && (
              <Changes key={`changes-${summary.scan}-${version}`} scan={summary.scan} fast={summary.fast} tabs={tabs} onSelect={setSelected}
                onHide={() => setShowRecs(false)} onError={fail} />
            )}
            {showRecs && side === "recs" && (
              <Recommendations key={`recs-${summary.scan}-${version}`} scan={summary.scan} tabs={tabs} marks={marks} onMarks={setMarks} onSelect={setSelected}
                onReview={review} answers={answers} onAskAi={() => setAsking(true)} busy={preparing || searching} onHide={() => setShowRecs(false)} onError={fail} />
            )}
            {showRecs && side === "duplicates" && (
              <Duplicates key={`duplicates-${summary.scan}-${version}`} scan={summary.scan} tabs={tabs} marks={marks} onMarks={setMarks} onSelect={setSelected}
                onReview={review} busy={preparing || searching} searching={searching} onSearch={search} onHide={() => setShowRecs(false)} onError={fail} />
            )}
            {showRecs && side === "chat" && (
              <Chat key={`chat-${summary.scan}`} scan={summary.scan} tabs={tabs} chat={chat} marks={marks} onMarks={setMarks} onSelect={setSelected}
                onReview={review} busy={preparing || searching} onHide={() => setShowRecs(false)} onError={fail} />
            )}
          </>
        )}
      </main>

      {updating && <UpdateDialog found={newer} onFound={setNewer} onClose={() => setUpdating(false)} />}
      {asking && summary && <AiDialog scan={summary.scan} onClose={(any) => { setAsking(false); if (any) setAnswers((n) => n + 1); }} />}
      {plan && summary && <CleanDialog scan={summary.scan} plan={plan} onCancel={() => setPlan(null)} onDone={cleaned} />}
    </LangContext>
  );
}

export function Choice<T extends string>(p: { label: string; value: T; options: [T, string][]; onChange: (v: T) => void }) {
  return (
    <div className="seg" role="group" aria-label={p.label}>
      {p.options.map(([v, text]) => (
        <button key={v} className="tab" aria-pressed={v === p.value} onClick={() => p.onChange(v)}>{text}</button>
      ))}
    </div>
  );
}

function Scanning({ letter }: { letter: string }) {
  const [at, setAt] = useState({ files: 0, bytes: 0 });
  const [stopping, setStopping] = useState(false);
  const { t, size, count } = useTexts();
  useEffect(() => {
    const timer = setInterval(() => api.scanProgress().then(setAt, () => {}), 250);
    return () => clearInterval(timer);
  }, []);
  return (
    <div className="over">
      <h2>{t.scanning(`${letter}:`)}</h2>
      <div className="track" role="progressbar" aria-label={t.scanning(`${letter}:`)}><i className="busy" /></div>
      <p className="num">{t.read(count(at.files), size(at.bytes))}</p>
      <p>{t.classifying}</p>
      <button className="btn" disabled={stopping} onClick={() => { setStopping(true); void api.cancelScan(); }}>{t.cancel}</button>
    </div>
  );
}
