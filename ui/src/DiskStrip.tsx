import type { Summary } from "./api";
import { useTexts } from "./i18n";
import { Icon } from "./icons";
import { diskParts, type Marks } from "./marks";

export function DiskStrip({ summary, marks }: { summary: Summary; marks: Marks }) {
  const { t, size, count } = useTexts();
  const parts = diskParts(summary.total, summary.free, summary.size, summary.mix, marks);
  return (
    <div className="disk">
      <div className="strip" role="img" aria-label={parts.map(([k, v]) => `${t[k]} ${size(v)}`).join(", ")}>
        {parts.map(([k, v]) => (
          <span key={k} className={k} title={`${t[k]}: ${size(v)}`} style={{ flex: `${v} 0 0` }} data-zero={v === 0 ? "" : undefined} />
        ))}
      </div>
      <div className="legend">
        {parts.filter(([, v]) => v > 0).map(([k, v]) => (
          <span key={k}>
            <span className={k === "cut" ? "chip cutchip" : `chip ${k}`}>{k !== "cut" && k !== "free" && k !== "unseen" && <Icon name={k} />}</span>
            {t[k]}
            <b className="num">{size(v)}</b>
          </span>
        ))}
        {summary.unreadable > 0 && <span>{t.noAccess(summary.unreadable)}</span>}
        <span>{t.files(count(summary.files))}</span>
      </div>
    </div>
  );
}
