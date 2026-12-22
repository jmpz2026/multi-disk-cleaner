import type { Cell, Verdict } from "./api";
import { paths } from "./icons";
import type { Mark } from "./marks";

type Options = {
  selected: number; marks: ReadonlyMap<number, Mark>; insideMark: boolean; colorBy: "verdict" | "kind"; size: (n: number) => string; small: string;
};

/** The deepest cell under a point. Folders come before their content, so the last one wins. */
export function hitCell(cells: Cell[], x: number, y: number): Cell | null {
  for (let i = cells.length - 1; i >= 0; i--) {
    const c = cells[i]!;
    if (x >= c.x && y >= c.y && x < c.x + c.w && y < c.y + c.h) return c;
  }
  return null;
}

const slots = { programs: "t0", media: "t1", code: "t2", other: "none" };

export function paint(canvas: HTMLCanvasElement, box: { w: number; h: number }, cells: Cell[], o: Options) {
  const g = canvas.getContext("2d");
  if (!g) return;
  const ratio = window.devicePixelRatio || 1;
  canvas.width = Math.round(box.w * ratio);
  canvas.height = Math.round(box.h * ratio);
  g.setTransform(ratio, 0, 0, ratio, 0, 0);
  const css = getComputedStyle(document.documentElement);
  const cache = new Map<string, string>();
  const color = (name: string) => {
    let c = cache.get(name);
    if (c === undefined) cache.set(name, (c = css.getPropertyValue(`--${name}`).trim()));
    return c;
  };
  const write = (s: string, x: number, y: number, max: number) => {
    if (g.measureText(s).width > max) {
      let n = s.length;
      while (n > 0 && g.measureText(`${s.slice(0, n)}…`).width > max) n = n > 40 ? n >> 1 : n - 1;
      if (n < 3) return false;
      s = `${s.slice(0, n)}…`;
    }
    g.fillText(s, x, y);
    return true;
  };

  let chosen: Cell | undefined;
  for (const c of cells) {
    const [x, y, w, h] = [c.x + 1, c.y + 1, c.w - 2, c.h - 2];
    if (c.id === o.selected) chosen = c;
    if (w < 1 || h < 1) continue;
    if (c.open) {
      g.strokeStyle = color("line");
      g.lineWidth = 1;
      g.strokeRect(x + 0.5, y + 0.5, w - 1, h - 1);
      g.fillStyle = color("ink");
      g.font = "600 12.5px Bahnschrift, 'Segoe UI'";
      write(c.name, x + 6, y + 14, w - 12);
      continue;
    }
    const v = c.verdict ?? "none";
    const byKind = o.colorBy === "kind";
    g.fillStyle = color(byKind ? slots[c.kind] : v);
    g.fillRect(x, y, w, h);
    if (v === "keep") {
      g.save();
      g.beginPath();
      g.rect(x, y, w, h);
      g.clip();
      g.strokeStyle = byKind ? `${color("ink")}40` : "#ffffff26";
      g.lineWidth = 2;
      g.beginPath();
      for (let i = -h; i < w; i += 9) {
        g.moveTo(x + i, y + h);
        g.lineTo(x + i + h, y);
      }
      g.stroke();
      g.restore();
    }
    if (!byKind && !c.verdict) {
      // Too small to open: show what is inside, or it would look unclassified.
      const band = Math.min(7, h / 3);
      let at = x;
      for (const k of ["keep", "review", "safe"] as Verdict[]) {
        if (!c.mix[k]) continue;
        const part = Math.min(x + w - at, Math.max(5, (w * c.mix[k]) / c.size));
        g.fillStyle = color(k);
        g.fillRect(at, y + h - band, part, band);
        at += part;
      }
    }
    let ink = byKind && c.kind !== "other" ? "#0B1217" : color(`on-${byKind ? "none" : v}`);
    if (o.insideMark || (c.id !== null && o.marks.has(c.id))) {
      g.globalAlpha = 0.68;
      g.fillStyle = color("free");
      g.fillRect(x, y, w, h);
      g.globalAlpha = 1;
      ink = color("ink");
      g.strokeStyle = ink;
      g.lineWidth = 2;
      g.setLineDash([5, 4]);
      g.strokeRect(x + 1, y + 1, w - 2, h - 2);
      g.setLineDash([]);
    }
    let left = x + 6;
    if (c.verdict && w > 22 && h > 20) {
      g.save();
      g.translate(x + 4, y + 4);
      g.scale(0.85, 0.85);
      g.strokeStyle = ink;
      g.lineWidth = 1.7;
      g.lineCap = g.lineJoin = "round";
      g.stroke(new Path2D(paths[c.verdict]));
      g.restore();
      left += 14;
    }
    if (w > 44 && h > 20) {
      g.fillStyle = ink;
      g.font = "13px 'Segoe UI Variable Text', 'Segoe UI'";
      if (write(c.id === null ? o.small : c.name, left, y + 15, w - (left - x) - 5) && h > 38) {
        g.font = "13px Bahnschrift, 'Segoe UI'";
        write(o.size(c.size), x + 6, y + 32, w - 10);
      }
    }
  }
  if (chosen) {
    for (const [name, width] of [["raise", 5], ["focus", 3]] as const) {
      g.strokeStyle = color(name);
      g.lineWidth = width;
      g.strokeRect(chosen.x + 2, chosen.y + 2, chosen.w - 4, chosen.h - 4);
    }
    if (chosen.id !== null && o.marks.has(chosen.id) && chosen.w > 16 && chosen.h > 16) {
      // The ring covers the dashes of a marked tile, so draw them again just inside it, clear of the name.
      g.strokeStyle = color("ink");
      g.lineWidth = 2;
      g.setLineDash([5, 4]);
      g.strokeRect(chosen.x + 4.5, chosen.y + 4.5, chosen.w - 9, chosen.h - 9);
      g.setLineDash([]);
    }
  }
}
