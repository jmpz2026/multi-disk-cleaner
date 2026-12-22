import type { ReactNode } from "react";
import { useTexts } from "./i18n";
import { markedSize, noMarks, type Marks } from "./marks";

export type FootProps = { marks: Marks; onMarks: (f: (m: Marks) => Marks) => void; onReview: () => void; busy: boolean };

/** Leads to the list to confirm. The marks are the same in every view. `children` shows while nothing is marked. */
export function CleanFoot({ marks, onMarks, onReview, busy, children }: FootProps & { children?: ReactNode }) {
  const { t, size } = useTexts();
  const any = marks.items.size + marks.commands.size > 0;
  const total = markedSize(marks);
  return (
    <div className="foot">
      {any ? <button className="link" onClick={() => onMarks(() => noMarks)}>{t.unmark}</button> : children}
      <button className="btn main" disabled={!any || busy} onClick={onReview}>{!any ? t.nothing : total ? t.clean(size(total)) : t.reviewClean}</button>
      <p>{t.binNote}</p>
    </div>
  );
}
