// The guides that ship beside the program (checklist 8.06): docs/backup-and-recovery.md and docs/acx-upload.md,
// turned into plain, self-contained web pages when the window is built (build.mjs), so they open in any browser,
// with real headings, lists and tables for a screen reader. Only the Markdown those two files use is understood:
// headings, paragraphs, lists (with indented continuation lines), tables, `code`, **bold** and [links](...).
// No colours are set: the browser's own, light or dark, apply.

export interface Guide {
  /** The Markdown file, under docs/. */
  source: string;
  /** The page's file name in the install folder. */
  page: string;
  title: string;
}

export const GUIDES: Guide[] = [
  { source: "backup-and-recovery.md", page: "Keeping a book safe.html", title: "Keeping a book safe: backup and recovery" },
  { source: "acx-upload.md", page: "Handing the book to ACX.html", title: "Handing the book to ACX" },
];

const escape = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** Inline Markdown: code first (its contents are never read as markup), then links and bold. A link to the other
 * guide goes to its page; a link to a web address stays; a link to a file that does not ship keeps only its words. */
export function inline(text: string): string {
  const parts = text.split(/(`[^`]*`)/);
  return parts
    .map((p) => {
      if (p.startsWith("`") && p.endsWith("`") && p.length >= 2) return `<code>${escape(p.slice(1, -1))}</code>`;
      let s = escape(p);
      s = s.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (_, words: string, href: string) => {
        const target = href.startsWith("http://") || href.startsWith("https://") ? href : GUIDES.find((g) => g.source === href.replace(/^.*\//, ""))?.page;
        return target ? `<a href="${target.replace(/ /g, "%20")}">${words}</a>` : words;
      });
      return s.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
    })
    .join("");
}

const cells = (row: string) => row.trim().replace(/^\|/, "").replace(/\|$/, "").split("|").map((c) => c.trim());

/** The body of a page from its Markdown. */
export function body(md: string): string {
  const lines = md.replace(/\r\n/g, "\n").split("\n");
  const at = (n: number) => lines[n] ?? "";
  const out: string[] = [];
  const item = /^(- |\d+\. )/;
  let i = 0;
  while (i < lines.length) {
    const line = at(i);
    if (line.trim() === "") {
      i++;
      continue;
    }
    const h = /^(#{1,6}) (.*)$/.exec(line);
    if (h) {
      const level = (h[1] ?? "#").length;
      out.push(`<h${level}>${inline(h[2] ?? "")}</h${level}>`);
      i++;
      continue;
    }
    if (line.startsWith("|") && at(i + 1).trim().startsWith("|---")) {
      const head = cells(line);
      i += 2;
      const rows: string[][] = [];
      while (i < lines.length && at(i).startsWith("|")) rows.push(cells(at(i++)));
      out.push(
        `<table>\n<thead><tr>${head.map((c) => `<th scope="col">${inline(c)}</th>`).join("")}</tr></thead>\n<tbody>\n${rows
          .map((r) => `<tr>${r.map((c) => `<td>${inline(c)}</td>`).join("")}</tr>`)
          .join("\n")}\n</tbody>\n</table>`,
      );
      continue;
    }
    if (item.test(line)) {
      const ordered = /^\d/.test(line);
      const items: string[] = [];
      while (i < lines.length && (item.test(at(i)) || (/^\s+\S/.test(at(i)) && items.length > 0))) {
        if (item.test(at(i))) items.push(at(i).replace(item, ""));
        else items[items.length - 1] += ` ${at(i).trim()}`;
        i++;
      }
      const tag = ordered ? "ol" : "ul";
      out.push(`<${tag}>\n${items.map((x) => `<li>${inline(x)}</li>`).join("\n")}\n</${tag}>`);
      continue;
    }
    const para: string[] = [];
    while (i < lines.length && at(i).trim() !== "" && !/^(#{1,6} |\||- |\d+\. )/.test(at(i))) para.push(at(i++).trim());
    out.push(`<p>${inline(para.join(" "))}</p>`);
  }
  return out.join("\n");
}

/** A whole page: its own title, the language, and a little layout; nothing loaded from anywhere. */
export function page(guide: Guide, md: string, version: string): string {
  const content = body(md).replace(/^<h1>.*<\/h1>\n?/, "");
  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escape(guide.title)} (OpenStage Narrate)</title>
<style>
:root { color-scheme: light dark; }
body { font-family: "Segoe UI", system-ui, sans-serif; font-size: 1.05rem; line-height: 1.55; max-width: 46rem; margin: 2rem auto; padding: 0 1.25rem; }
table { border-collapse: collapse; margin: 1rem 0; }
th, td { border: 1px solid; padding: 0.35rem 0.55rem; text-align: left; vertical-align: top; }
code { font-family: Consolas, monospace; font-size: 0.95em; }
li { margin: 0.3rem 0; }
</style>
</head>
<body>
<main>
<h1>${escape(guide.title)}</h1>
${content}
<p><small>OpenStage Narrate ${escape(version)}.</small></p>
</main>
</body>
</html>
`;
}
