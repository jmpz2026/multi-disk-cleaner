import type { Advice, Verdict } from "./api";
import { useTexts } from "./i18n";

export const paths = {
  safe: "M3 8.5l3.2 3L13 4.5",
  review: "M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8zM8 6.4a1.6 1.6 0 100 3.2 1.6 1.6 0 000-3.2z",
  keep: "M3.5 7.2h9v6h-9zM5.3 7V5.2a2.7 2.7 0 015.4 0V7",
  none: "M4 8h8",
  chevron: "M6 3.5L10.5 8 6 12.5",
  left: "M2 3h12v10H2zM6 3v10",
  right: "M2 3h12v10H2zM10 3v10",
  up: "M8 13V3.5M4 7.2l4-4 4 4",
  update: "M8 2v7.5M4.5 6.5L8 10l3.5-3.5M2.5 13.5h11",
  theme: "M8 2a6 6 0 100 12A6 6 0 008 2zM8 2v12",
  warn: "M8 2.2L14.5 13.5h-13zM8 6.5v3.2M8 11.6v.1",
  command: "M2 3h12v10H2zM4.5 6l2 2-2 2M8.5 10h3",
  close: "M4 4l8 8M12 4l-8 8",
};

export function Icon({ name }: { name: keyof typeof paths }) {
  return (
    <svg className="i" viewBox="0 0 16 16" aria-hidden="true">
      <path d={paths[name]} />
    </svg>
  );
}

export function Chip({ verdict }: { verdict: Verdict | null }) {
  const { t } = useTexts();
  const v = verdict ?? "none";
  return (
    <span className={`chip ${v}`} title={t[v]} role="img" aria-label={t[v]}>
      <Icon name={v} />
    </span>
  );
}

/** Always plain text, and always labelled as coming from the AI. */
export function AdviceText({ advice }: { advice: Advice }) {
  const { t } = useTexts();
  return (
    <div className="advice">
      <p><b className="tag">{t.ai}</b> {advice.what} <small>({t.aiConfidence[advice.confidence]})</small></p>
      {advice.program && <p>{t.aiProgram}: {advice.program}</p>}
      <p>{t.ifDeleted}: {advice.consequence}</p>
    </div>
  );
}

/** The name first, and its folder below. */
export function NamePath({ path }: { path: string }) {
  const at = path.replace(/\\$/, "").lastIndexOf("\\") + 1;
  return (
    <>
      <b>{path.slice(at)}</b>
      {at > 0 && <small><PathText path={path.slice(0, at)} /></small>}
    </>
  );
}

/** A path that can break after each folder. Always plain text. */
export function PathText({ path }: { path: string }) {
  return path.split("\\").map((part, i) => (
    <span key={i}>
      {i > 0 && <>{"\\"}<wbr /></>}
      {part}
    </span>
  ));
}
