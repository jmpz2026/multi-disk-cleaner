import { readFileSync } from "node:fs";
import { expect, test } from "vitest";
import { errorText, formatCost, formatSize, reasons, reasonText, texts } from "./i18n";

const kebab = (s: string) => s.replace(/([a-z])([A-Z])/g, "$1-$2").toLowerCase();

function variants(file: string, name: string) {
  const body = readFileSync(file, "utf8").split(`pub enum ${name} {`)[1]!.split("\n}")[0]!;
  return [...body.matchAll(/^ {4}([A-Z]\w+)/gm)].map((m) => kebab(m[1]!));
}

test("both languages have every text, and none is empty", () => {
  expect(Object.keys(texts.en).sort()).toEqual(Object.keys(texts.es).sort());
  for (const t of [texts.es, texts.en]) for (const v of Object.values(t)) if (typeof v === "string") expect(v.trim()).not.toBe("");
});

test("every reason and error of the Rust code has a text", () => {
  const all = variants("../crates/cleaner/src/lib.rs", "Reason");
  expect(all.length).toBeGreaterThan(10);
  expect(Object.keys(reasons).sort()).toEqual(all.sort());
  for (const code of variants("../crates/session/src/lib.rs", "Error").filter((c) => c !== "other" && c !== "cancelled"))
    expect(errorText({ code }, "en"), code).not.toContain("Something failed");
});

test("every AI error has a text", () => {
  const all = variants("../crates/ai/src/lib.rs", "Error");
  expect(all).toContain("bad-key");
  for (const code of all) for (const lang of ["es", "en"] as const) expect(errorText({ code }, lang), code).not.toMatch(/Something failed|Algo falló/);
  expect(errorText({ code: "http", detail: 500 }, "en")).toContain("500");
});

test("small costs are not shown as zero", () => {
  expect(formatCost(0.0175, "es")).toBe("0,018 USD");
  expect(formatCost(0.7, "en")).toBe("0.70 USD");
  expect(formatCost(0.00001, "en")).toBe("< 0.0001 USD");
});

test("reasons with a detail show it", () => {
  expect(reasonText("gone", "es")).toBe("Ya no existe.");
  expect(reasonText({ changed: "C:\\a" }, "en")).toContain("(C:\\a)");
});

test("sizes", () => {
  expect(formatSize(0, "en")).toBe("0 B");
  expect(formatSize(1536, "es")).toBe("1,5 KiB");
  expect(formatSize(250 * 2 ** 30, "en")).toBe("250 GiB");
});
