"""Builds the benchmark script (checklist 0.07) in Word and EPUB from its one source, so every tool is compared on
the same text: fixtures/benchmark/the-lamplighters-ledger.md -> .docx and .epub beside it.

The source is deliberately simple Markdown: "# " the title, "## " a section (Prologue, Chapter One, Chapter Two),
a line of "* * *" a scene break, anything else a paragraph. The text is original to this project (Apache 2.0), so it
is rights-cleared for any benchmark or recording.

Run:  python tools/make_benchmark.py      (needs python-docx: pip install python-docx)
"""

import html
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "fixtures" / "benchmark" / "the-lamplighters-ledger.md"
SCENE_BREAK = "* * *"
# Fixed, so the EPUB is byte-for-byte the same each time it is built.
BOOK_ID = "urn:uuid:5b0f5e0e-6a1c-4c38-9a2e-0d5b6c1e4242"
MODIFIED = "2026-11-27T00:00:00Z"


def parse(text):
    """Returns (title, [(heading, [block, ...]), ...]); a block is a paragraph or SCENE_BREAK."""
    title, sections = None, []
    para = []

    def flush():
        if para:
            sections[-1][1].append(" ".join(para))
            para.clear()

    for line in text.splitlines():
        s = line.strip()
        if s.startswith("# "):
            title = s[2:]
        elif s.startswith("## "):
            flush()
            sections.append((s[3:], []))
        elif s == SCENE_BREAK:
            flush()
            sections[-1][1].append(SCENE_BREAK)
        elif not s:
            flush()
        else:
            para.append(s)
    flush()
    return title, sections


def make_docx(title, sections, out):
    import docx
    from docx.enum.text import WD_ALIGN_PARAGRAPH

    d = docx.Document()
    d.core_properties.title = title
    d.core_properties.author = "OpenStage Narrate benchmark"
    d.add_heading(title, level=0)
    for heading, blocks in sections:
        d.add_heading(heading, level=1)
        for b in blocks:
            p = d.add_paragraph(b)
            if b == SCENE_BREAK:
                p.alignment = WD_ALIGN_PARAGRAPH.CENTER
    d.save(out)


def make_epub(title, sections, out):
    def xhtml(t, body):
        return (
            '<?xml version="1.0" encoding="utf-8"?>\n<!DOCTYPE html>\n'
            '<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" lang="en" xml:lang="en">\n'
            f"<head><title>{html.escape(t)}</title></head>\n<body>\n{body}\n</body>\n</html>\n"
        )

    chapters = []
    for i, (heading, blocks) in enumerate(sections, 1):
        body = [f'<section epub:type="chapter"><h1>{html.escape(heading)}</h1>']
        for b in blocks:
            body.append('<hr class="scene-break"/>' if b == SCENE_BREAK else f"<p>{html.escape(b)}</p>")
        body.append("</section>")
        chapters.append((f"ch{i}.xhtml", heading, xhtml(heading, "\n".join(body))))

    nav_items = "\n".join(f'<li><a href="{f}">{html.escape(h)}</a></li>' for f, h, _ in chapters)
    nav = xhtml("Contents", f'<nav epub:type="toc" id="toc"><h1>Contents</h1><ol>\n{nav_items}\n</ol></nav>')
    manifest = "\n".join(f'<item id="c{i}" href="{f}" media-type="application/xhtml+xml"/>' for i, (f, _, _) in enumerate(chapters, 1))
    spine = "\n".join(f'<itemref idref="c{i}"/>' for i in range(1, len(chapters) + 1))
    opf = f"""<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="bookid" xml:lang="en">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
<dc:identifier id="bookid">{BOOK_ID}</dc:identifier>
<dc:title>{html.escape(title)}</dc:title>
<dc:creator>OpenStage Narrate benchmark</dc:creator>
<dc:language>en</dc:language>
<dc:rights>Apache License 2.0</dc:rights>
<meta property="dcterms:modified">{MODIFIED}</meta>
</metadata>
<manifest>
<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
{manifest}
</manifest>
<spine>
{spine}
</spine>
</package>
"""
    container = """<?xml version="1.0" encoding="utf-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
<rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>
"""

    def add(z, name, data, compress=True):
        info = zipfile.ZipInfo(name, date_time=(2026, 11, 27, 0, 0, 0))
        info.compress_type = zipfile.ZIP_DEFLATED if compress else zipfile.ZIP_STORED
        z.writestr(info, data)

    with zipfile.ZipFile(out, "w") as z:
        add(z, "mimetype", "application/epub+zip", compress=False)  # must be first and stored
        add(z, "META-INF/container.xml", container)
        add(z, "OEBPS/content.opf", opf)
        add(z, "OEBPS/nav.xhtml", nav)
        for f, _, x in chapters:
            add(z, f"OEBPS/{f}", x)


def main():
    title, sections = parse(SRC.read_text(encoding="utf-8"))
    if not title or not sections:
        sys.exit("the benchmark source has no title or sections")
    make_docx(title, sections, SRC.with_suffix(".docx"))
    make_epub(title, sections, SRC.with_suffix(".epub"))
    words = sum(len(b.split()) for _, bs in sections for b in bs if b != SCENE_BREAK)
    print(f"Built {SRC.with_suffix('.docx').name} and {SRC.with_suffix('.epub').name}: {len(sections)} sections, {words} words")


if __name__ == "__main__":
    main()
