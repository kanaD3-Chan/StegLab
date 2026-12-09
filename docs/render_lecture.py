#!/usr/bin/env python3
"""Render the StegLab lecture Markdown to a print-ready HTML and PDF."""
from __future__ import annotations

import html
import subprocess
import sys
from pathlib import Path

import markdown

HERE = Path(__file__).resolve().parent
MD = HERE / "跨模态隐写术原理讲稿.md"
HTML = HERE / "跨模态隐写术原理讲稿.html"
PDF = HERE / "跨模态隐写术原理讲稿.pdf"
EDGE = Path(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe")

CSS = r"""
@page { size: A4; margin: 16mm 15mm 18mm; }
html { -webkit-print-color-adjust: exact; print-color-adjust: exact; }
body {
  font-family: "Microsoft YaHei", "Segoe UI", "Noto Sans CJK SC", sans-serif;
  font-size: 10.4pt;
  line-height: 1.72;
  color: #182430;
  margin: 0;
}
h1 {
  font-size: 22pt;
  text-align: center;
  color: #083f3d;
  margin: 0 0 8pt;
  letter-spacing: 0.02em;
}
h2 {
  font-size: 15pt;
  color: #0b6b68;
  border-bottom: 1.5px solid #9fd7d3;
  padding-bottom: 4px;
  margin: 18pt 0 8pt;
  page-break-before: always;
  page-break-after: avoid;
}
h2:first-of-type { page-break-before: avoid; }
h3 {
  font-size: 12pt;
  color: #12595a;
  margin: 12pt 0 4pt;
  page-break-after: avoid;
}
p { margin: 5pt 0; }
strong { color: #0b4545; }
blockquote {
  margin: 7pt 0;
  padding: 6pt 10pt;
  background: #f2fbfa;
  border-left: 4px solid #40e7d9;
  color: #31525a;
}
code {
  font-family: "Cascadia Code", "Consolas", monospace;
  font-size: 9.2pt;
  background: #eef4f7;
  padding: 0 2px;
  border-radius: 3px;
}
pre {
  background: #f4f7f9;
  border-left: 3px solid #40e7d9;
  padding: 7pt 9pt;
  white-space: pre-wrap;
  word-break: break-word;
  font-size: 8.8pt;
  line-height: 1.5;
}
pre code { background: none; padding: 0; }
table {
  width: 100%;
  border-collapse: collapse;
  font-size: 8.8pt;
  margin: 8pt 0 10pt;
  page-break-inside: avoid;
}
th, td {
  border: 1px solid #cfd8e3;
  padding: 4pt 5pt;
  vertical-align: top;
}
th { background: #eaf6f5; color: #083f3d; }
tr:nth-child(even) td { background: #fafcfd; }
ul, ol { margin: 4pt 0 7pt; padding-left: 20pt; }
li { margin: 2pt 0; }
hr { border: none; border-top: 1px solid #dbe4ec; margin: 12pt 0; }
a { color: #0b6b68; text-decoration: none; }
.title-block {
  border: 2px solid #b9e6e2;
  border-radius: 10px;
  padding: 12pt 14pt;
  margin-bottom: 14pt;
  background: linear-gradient(135deg, #f3fffd, #f7fbff);
}
.title-block .sub {
  text-align: center;
  color: #456;
  font-size: 9.5pt;
}
@media print {
  a { color: #0b6b68; }
  h2 { break-before: page; }
}
"""


def main() -> int:
    source = MD.read_text(encoding="utf-8")
    body = markdown.markdown(
        source,
        extensions=["tables", "fenced_code", "sane_lists", "attr_list"],
        output_format="html5",
    )
    doc = f"""<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8" />
<title>跨模态隐写与 CTF 取证 · 授课讲稿</title>
<style>{CSS}</style>
</head>
<body>
<div class="title-block">
  <div class="sub">StegLab · 图像 / 音频 / 文本隐写与 CTF 取证 · 授课讲稿</div>
</div>
{body}
</body>
</html>
"""
    HTML.write_text(doc, encoding="utf-8")
    if not EDGE.exists():
        print(f"Edge not found: {EDGE}", file=sys.stderr)
        return 1
    if PDF.exists():
        PDF.unlink()
    cmd = [
        str(EDGE),
        "--headless=new",
        "--disable-gpu",
        "--no-pdf-header-footer",
        "--print-to-pdf-no-header",
        f"--print-to-pdf={PDF}",
        HTML.as_uri(),
    ]
    subprocess.run(cmd, check=False)
    if not PDF.exists() or PDF.stat().st_size < 1000:
        print("PDF generation failed", file=sys.stderr)
        return 1
    print(f"HTML: {HTML}")
    print(f"PDF : {PDF} ({PDF.stat().st_size} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
