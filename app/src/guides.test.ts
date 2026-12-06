import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { body, GUIDES, inline, page } from "./guides.ts";

test("inline markup: code is kept as written, bold and links become HTML", () => {
  assert.equal(inline("Run `a **b** <c>` now"), "Run <code>a **b** &lt;c&gt;</code> now");
  assert.equal(inline("**Close the book** first"), "<strong>Close the book</strong> first");
  assert.equal(inline("[ACX](https://www.acx.com/x?a=1&b=2)"), '<a href="https://www.acx.com/x?a=1&amp;b=2">ACX</a>');
});

test("a link to the other guide goes to its page; a link to a file that does not ship keeps its words", () => {
  assert.equal(inline("see [this](backup-and-recovery.md)"), 'see <a href="Keeping%20a%20book%20safe.html">this</a>');
  assert.equal(inline("in [checks.md](checks.md)"), "in checks.md");
});

test("headings, paragraphs, lists with continuation lines, and tables", () => {
  const html = body("# T\n\n## Part\n\nOne line\nand the next.\n\n1. First\n   continued.\n2. Second\n\n- a\n- b\n\n| A | B |\n|---|---|\n| 1 | **2** |\n");
  assert.equal(
    html,
    [
      "<h1>T</h1>",
      "<h2>Part</h2>",
      "<p>One line and the next.</p>",
      "<ol>\n<li>First continued.</li>\n<li>Second</li>\n</ol>",
      "<ul>\n<li>a</li>\n<li>b</li>\n</ul>",
      '<table>\n<thead><tr><th scope="col">A</th><th scope="col">B</th></tr></thead>\n<tbody>\n<tr><td>1</td><td><strong>2</strong></td></tr>\n</tbody>\n</table>',
    ].join("\n"),
  );
});

test("each shipped guide becomes a whole page with no Markdown left in it", () => {
  for (const g of GUIDES) {
    const md = readFileSync(new URL(`../../docs/${g.source}`, import.meta.url), "utf-8");
    const html = page(g, md, "9.9.9");
    assert.match(html, /^<!DOCTYPE html>\n<html lang="en">/);
    assert.equal((html.match(/<h1>/g) ?? []).length, 1, `${g.source}: one main heading, the page's title`);
    assert.ok(html.includes(`<title>${g.title} (OpenStage Narrate)</title>`));
    const text = html.replace(/<code>[^<]*<\/code>/g, "");
    for (const left of ["**", "](", "\n|", "\n#", "\n- "]) assert.ok(!text.includes(left), `${g.source}: Markdown left over: ${JSON.stringify(left)}`);
    for (const [, href = ""] of html.matchAll(/href="([^"]+)"/g)) {
      assert.ok(href.startsWith("https://") || GUIDES.some((o) => o.page.replace(/ /g, "%20") === href), `${g.source}: a link to ${href}, which does not ship`);
    }
    assert.ok(!/src=|<script|<link/.test(html), `${g.source}: nothing is loaded from anywhere`);
  }
});
