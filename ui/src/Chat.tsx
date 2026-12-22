import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, asError, type ApiError, type ChatStatus, type Proposed, type Usage } from "./api";
import { AiDialog, needsSetup } from "./AiDialog";
import { CleanFoot, type FootProps } from "./CleanFoot";
import { errorText, formatCost, useTexts, type Lang } from "./i18n";
import { Chip, Icon, NamePath } from "./icons";
import { markOne } from "./marks";

const LONGEST = 4000;

type Turn = { question: string; text: string; looked: number; proposed: Proposed[] };
type Talk = {
  /** Scan, server and model. Another one is another conversation. */
  of: string;
  turns: Turn[];
  usage: Usage | null;
  cost: number | null;
  /** The question that waits for an answer. */
  waiting: string | null;
  draft: string;
  error: ApiError | null;
};
const empty = (of: string): Talk => ({ of, turns: [], usage: null, cost: null, waiting: null, draft: "", error: null });

export type ChatState = ReturnType<typeof useChat>;

/** Lives in the main window, because an answer can arrive while another view is open. It is never saved. */
export function useChat(scan: number | null, lang: Lang) {
  const [talk, setTalk] = useState<Talk>(() => empty(""));
  const change = (of: string, f: (t: Talk) => Talk) => setTalk((now) => (now.of === of ? f(now) : now));

  async function ask(status: ChatStatus) {
    const { of, turns, draft } = talk;
    const question = draft.trim();
    if (scan === null || !question || talk.waiting) return;
    change(of, (t) => ({ ...t, waiting: question, draft: "", error: null }));
    try {
      const a = await api.chatAsk(scan, lang, status.server, status.model, question, turns.length === 0);
      change(of, (t) => ({
        ...t, usage: a.usage, cost: a.cost, waiting: null, error: a.error,
        // Without an answer the model forgets the question, so it goes back to its box.
        ...(a.text ? { turns: [...t.turns, { question, text: a.text, looked: a.looked, proposed: a.proposed }] } : { draft: t.draft || question }),
      }));
    } catch (e) {
      change(of, (t) => ({ ...t, waiting: null, error: asError(e), draft: t.draft || question }));
    }
  }
  return {
    talk, ask,
    open: (of: string) => setTalk((now) => (now.of === of ? now : { ...empty(of), draft: now.draft })),
    write: (draft: string) => setTalk((now) => ({ ...now, draft })),
    restart: () => setTalk((now) => empty(now.of)),
  };
}

type Props = FootProps & {
  scan: number; tabs: ReactNode; chat: ChatState; onSelect: (id: number) => void; onHide: () => void; onError: (e: unknown) => void;
};

/** The model only looks and proposes. The user marks, and the list to confirm is the same as always. */
export function Chat({ scan, tabs, chat, onSelect, onHide, onError, ...foot }: Props) {
  const { t, lang, count } = useTexts();
  const { talk, open } = chat;
  const [status, setStatus] = useState<ChatStatus | null>(null);
  const [missing, setMissing] = useState(false);
  const [setup, setSetup] = useState(false);
  const [asked, setAsked] = useState(0);
  const end = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let old = false;
    api.chatStatus().then((s) => {
      if (old) return;
      setStatus(s);
      setMissing(false);
      open(`${scan}|${s.server}|${s.model}`);
    }, (e) => {
      if (old) return;
      setStatus(null);
      if (needsSetup.includes(asError(e).code)) setMissing(true);
      else onError(e);
    });
    return () => {
      old = true;
    };
  }, [scan, asked]); // eslint-disable-line
  useEffect(() => {
    // Newer versions return a promise, which React would take for a clean-up function.
    void end.current?.scrollIntoView?.({ block: "nearest" });
  }, [talk.turns.length, talk.waiting, talk.error]);

  const ready = status?.accepted;
  const noTools = talk.error?.code === "no-tools";
  const send = () => status && void chat.ask(status);
  return (
    <section className="pane">
      <div className="ph">
        {tabs}
        <span className="grow" />
        <button className="btn icon" title={t.hideRecs} aria-label={t.hideRecs} onClick={onHide}><Icon name="right" /></button>
      </div>
      <div className="scroll">
        {missing ? (
          <div className="intro">
            <p>{t.chatAbout}</p>
            <button className="btn main" onClick={() => setSetup(true)}>{t.aiSetup}</button>
          </div>
        ) : !status ? (
          <p className="pad">{t.loading}</p>
        ) : !status.accepted ? (
          <>
            <div className="intro"><p>{t.chatAbout}</p></div>
            <div className="warn inpane">
              <Icon name="warn" />
              <div className="intro bare">
                <p>{t.chatNotice(status.server)}</p>
                <button className="btn main" onClick={() => void api.chatAccept(status.server).then(setStatus, onError)}>{t.chatAgree}</button>
                <button className="link" onClick={() => setSetup(true)}>{t.aiChange}</button>
              </div>
            </div>
          </>
        ) : (
          <>
            <div className="intro">
              {talk.turns.length === 0 && !talk.waiting && <p>{t.chatAbout}</p>}
              <p>
                {t.aiModel}: <code>{status.model}</code>. {status.local ? t.aiStays : t.chatSends(status.server)}{" "}
                <button className="link" disabled={!!talk.waiting} onClick={() => setSetup(true)}>{t.aiChange}</button>
              </p>
            </div>
            <div role="log" aria-label={t.chat}>
              {talk.turns.map((x, i) => (
                <div key={i}>
                  <Question text={x.question} />
                  <div className="said-ai">
                    <p><b className="tag">{t.ai}</b> {x.text}</p>
                    {x.looked === 0 && <small>{t.chatNoLook}</small>}
                  </div>
                  {x.proposed.length > 0 && <Proposal items={x.proposed} marks={foot.marks} onMarks={foot.onMarks} onSelect={onSelect} />}
                </div>
              ))}
              {talk.waiting && (
                <>
                  <Question text={talk.waiting} />
                  <Waiting />
                </>
              )}
            </div>
            {talk.error && <div className="warn inpane" role="alert"><Icon name="warn" /><span>{errorText(talk.error, lang)}</span></div>}
          </>
        )}
        <div ref={end} />
      </div>
      {ready && (
        <form className="chatbox" onSubmit={(e) => { e.preventDefault(); send(); }}>
          <textarea aria-label={t.chatQuestion} placeholder={t.chatQuestion} rows={2} maxLength={LONGEST} value={talk.draft} disabled={noTools}
            onChange={(e) => chat.write(e.target.value)}
            onKeyDown={(e) => {
              if (e.key !== "Enter" || e.shiftKey || e.nativeEvent.isComposing) return;
              e.preventDefault();
              send();
            }} />
          <div className="line">
            <button className="btn" disabled={!!talk.waiting || noTools || !talk.draft.trim()}>{t.chatSend}</button>
            <span className="grow" />
            {talk.turns.length > 0 && <button type="button" className="link" disabled={!!talk.waiting} onClick={chat.restart}>{t.chatNew}</button>}
          </div>
          {talk.usage && (
            <p>
              {t.aiUsed(count(talk.usage.input), count(talk.usage.output))}{" "}
              {status.local ? t.aiLocalCost : talk.cost === null ? t.aiNoPrice : t.aiCost(formatCost(talk.cost, lang))}
            </p>
          )}
        </form>
      )}
      {foot.marks.items.size + foot.marks.commands.size > 0 && <CleanFoot {...foot} />}
      {setup && <AiDialog scan={scan} onlySetup onClose={() => { setSetup(false); setAsked((n) => n + 1); }} />}
    </section>
  );
}

function Question({ text }: { text: string }) {
  const { t } = useTexts();
  return <p className="asked"><span className="hide">{t.chatYou}: </span>{text}</p>;
}

function Waiting() {
  const { t } = useTexts();
  const [stopping, setStopping] = useState(false);
  return (
    <div className="intro">
      <p role="status">{stopping ? t.aiStopping : t.chatWaiting}</p>
      <div className="track"><i className="busy" /></div>
      <button className="btn" disabled={stopping} onClick={() => { setStopping(true); void api.aiCancel(); }}>{t.stop}</button>
    </div>
  );
}

function Proposal({ items, marks, onMarks, onSelect }: { items: Proposed[]; onSelect: (id: number) => void } & Pick<FootProps, "marks" | "onMarks">) {
  const { t, size } = useTexts();
  return (
    <div className="group">
      <div className="ghead"><div className="t"><h3>{t.chatProposal}</h3><p>{t.chatProposalHint}</p></div></div>
      {items.map((p) => (
        <label key={p.id} className="it copy" onClick={() => onSelect(p.id)}>
          <input type="checkbox" checked={marks.items.has(p.id)}
            onChange={(e) => { const want = e.target.checked; onMarks((m) => markOne(m, p.id, { size: p.size, verdict: p.verdict, rule: p.rule }, want)); }} />
          <span className="p">
            <NamePath path={p.path} />
            <span className="risk"><Chip verdict={p.verdict} /> {t[p.verdict]}</span>
            {p.synced && <small><b>{t.synced}</b></small>}
          </span>
          <span className="num">{size(p.size)}</span>
        </label>
      ))}
    </div>
  );
}
