import { useEffect, useRef, useState } from "react";
import { Frame } from "./AiDialog";
import { api, asError, type ApiError, type UpdateStatus } from "./api";
import { errorText, useTexts } from "./i18n";
import { Icon } from "./icons";

type Props = { found: string | null; onFound: (version: string | null) => void; onClose: () => void };

/** Nothing is downloaded until the user asks for it. */
export function UpdateDialog({ found, onFound, onClose }: Props) {
  const { t, lang, size } = useTexts();
  const [status, setStatus] = useState<UpdateStatus | null>(null);
  const [looking, setLooking] = useState(false);
  /** Looked and there was nothing newer. */
  const [latest, setLatest] = useState(false);
  const [at, setAt] = useState<[number, number] | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const dialog = useRef<HTMLDialogElement>(null);
  const installing = at !== null;

  useEffect(() => {
    if (!dialog.current?.open) dialog.current?.showModal();
    api.updateStatus().then(setStatus, (e) => setError(asError(e)));
  }, []);
  useEffect(() => {
    if (!installing) return;
    const timer = setInterval(() => api.updateProgress().then(setAt, () => {}), 200);
    return () => clearInterval(timer);
  }, [installing]);

  async function look() {
    setError(null);
    setLatest(false);
    setLooking(true);
    try {
      const v = await api.updateCheck();
      onFound(v);
      setLatest(!v);
    } catch (e) {
      setError(asError(e));
    } finally {
      setLooking(false);
    }
  }
  async function auto(on: boolean) {
    try {
      await api.updateAuto(on);
      setStatus((s) => s && { ...s, auto: on });
    } catch (e) {
      setError(asError(e));
    }
  }
  async function install(version: string) {
    setError(null);
    setAt([0, 0]);
    try {
      // The program closes here if it goes well.
      await api.updateInstall(version);
    } catch (e) {
      setError(asError(e));
      setAt(null);
    }
  }

  return (
    <Frame dialog={dialog} title={t.updates} onCancel={() => { if (!installing) onClose(); }}>
      <div className="list ai">
        {error && <div className="warn" role="alert"><Icon name="warn" /><span>{errorText(error, lang)}</span></div>}
        {status && <p>{t.updateNow(status.version)}</p>}
        {installing ? (
          <>
            <p role="status">{at[1] ? t.updateGetting(size(at[0]), size(at[1])) : t.updateStarting}</p>
            <div className="track"><i style={{ width: `${at[1] ? (at[0] / at[1]) * 100 : 0}%` }} /></div>
          </>
        ) : (
          <>
            {found && <><p><b>{t.updateFound(found)}</b></p><p>{t.updateHow}</p></>}
            {latest && !found && <p role="status">{t.updateNone}</p>}
            {status && <label className="tick"><input type="checkbox" checked={status.auto} onChange={(e) => void auto(e.target.checked)} />{t.updateAuto}</label>}
            <p>{t.updateSends}</p>
          </>
        )}
      </div>
      <footer>
        <button className="btn" autoFocus disabled={installing} onClick={onClose}>{t.close}</button>
        {found
          ? <button className="btn main" disabled={installing} onClick={() => void install(found)}>{t.updateInstall}</button>
          : <button className="btn main" disabled={looking} onClick={() => void look()}>{looking ? t.updateLooking : t.updateLook}</button>}
      </footer>
    </Frame>
  );
}
