#!/usr/bin/env python3
"""Extract text and pictures from a gamebook source into a workdir.

PDF needs pymupdf. EPUB, HTML, and text use the standard library.
The script writes text/, images/, images.json, and links.json under --out,
and prints a JSON summary. It stays mechanical: the agent builds the
section map from these outputs.
"""
from __future__ import annotations

import argparse
import importlib
import json
import posixpath
import re
import sys
import xml.etree.ElementTree as ET
import zipfile
from html.parser import HTMLParser
from pathlib import Path

LINK = re.compile(
    r"\b(?:turn to|go to|goto|reference|see section|section)\s+(\d{1,3})\b",
    re.IGNORECASE,
)
HEADING = re.compile(r"^\s*(\d{1,3})\s*$", re.MULTILINE)
BLOCK_TAGS = {
    "p", "div", "h1", "h2", "h3", "h4", "h5", "h6",
    "li", "br", "tr", "section", "article",
}
SKIP_TAGS = {"script", "style"}
PLAYER_FORMATS = {".png", ".pgm", ".ppm"}


def load_fitz(required: bool = True):
    for name in ("pymupdf", "fitz"):
        try:
            return importlib.import_module(name)
        except ImportError:
            continue
    if required:
        sys.exit(
            "PDF extraction needs pymupdf. Run: "
            "python3 -m venv .venv && .venv/bin/pip install pymupdf"
        )
    return None


class TextExtractor(HTMLParser):
    """Strip markup, keep paragraph breaks, and collect image sources."""

    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.parts: list[str] = []
        self.images: list[str] = []
        self._skip = 0

    def handle_starttag(self, tag, attrs):
        if tag in SKIP_TAGS:
            self._skip += 1
        if tag in BLOCK_TAGS:
            self.parts.append("\n")
        if tag == "img":
            for key, value in attrs:
                if key == "src" and value:
                    self.images.append(value)

    def handle_endtag(self, tag):
        if tag in SKIP_TAGS and self._skip:
            self._skip -= 1
        if tag in BLOCK_TAGS:
            self.parts.append("\n")

    def handle_data(self, data):
        if not self._skip:
            self.parts.append(data)

    def text(self) -> str:
        lines = [line.strip() for line in "".join(self.parts).splitlines()]
        out: list[str] = []
        blank = False
        for line in lines:
            if line:
                out.append(line)
                blank = False
            elif out and not blank:
                out.append("")
                blank = True
        return "\n".join(out).strip() + "\n"


def extract_pdf(src: Path, out: Path, min_area: int, notes: list[str]):
    fitz = load_fitz()
    doc = fitz.open(src)
    counts: dict[int, int] = {}
    for page in doc:
        for img in page.get_images(full=True):
            counts[img[0]] = counts.get(img[0], 0) + 1
    repeat_limit = max(2, len(doc) // 2)
    units, images = [], []
    seen: set[int] = set()
    for i, page in enumerate(doc):
        name = f"page-{i + 1:04d}"
        (out / "text" / f"{name}.txt").write_text(
            page.get_text("text"), encoding="utf-8"
        )
        units.append({"unit": name, "kind": "page"})
        for img in page.get_images(full=True):
            xref = img[0]
            if xref in seen or counts[xref] > repeat_limit:
                continue
            seen.add(xref)
            try:
                pix = fitz.Pixmap(doc, xref)
                if pix.width * pix.height < min_area:
                    continue
                if pix.colorspace is None or pix.colorspace.n > 3:
                    pix = fitz.Pixmap(fitz.csRGB, pix)
                if pix.alpha:
                    pix = fitz.Pixmap(pix, 0)
                fname = f"img-p{i + 1:04d}-x{xref}.png"
                pix.save(str(out / "images" / fname))
                images.append(
                    {"file": fname, "unit": name,
                     "width": pix.width, "height": pix.height}
                )
            except Exception as error:  # noqa: BLE001 - report and continue
                notes.append(f"image xref {xref} on {name}: {error}")
    return units, images


def extract_epub(src: Path, out: Path, notes: list[str]):
    archive = zipfile.ZipFile(src)
    container = archive.read("META-INF/container.xml").decode("utf-8")
    match = re.search(r'full-path="([^"]+)"', container)
    if not match:
        sys.exit("EPUB has no rootfile in META-INF/container.xml")
    opf_path = match.group(1)
    opf_dir = posixpath.dirname(opf_path)
    root = ET.fromstring(archive.read(opf_path))
    manifest: dict[str, str] = {}
    spine: list[str] = []
    for element in root.iter():
        tag = element.tag.split("}")[-1]
        if tag == "item" and element.get("id"):
            manifest[element.get("id")] = element.get("href")
        elif tag == "itemref" and element.get("idref"):
            spine.append(element.get("idref"))
    units, images = [], []
    seen: set[str] = set()
    for n, idref in enumerate(spine, 1):
        href = manifest.get(idref)
        if not href or not re.search(r"\.x?html?$", href, re.IGNORECASE):
            continue
        path = posixpath.normpath(posixpath.join(opf_dir, href))
        try:
            data = archive.read(path)
        except KeyError:
            notes.append(f"spine file missing: {path}")
            continue
        parser = TextExtractor()
        parser.feed(data.decode("utf-8", "replace"))
        name = f"chapter-{n:04d}"
        (out / "text" / f"{name}.txt").write_text(parser.text(), encoding="utf-8")
        units.append({"unit": name, "kind": "chapter", "href": path})
        base = posixpath.dirname(path)
        for image_src in parser.images:
            clean = image_src.split("#")[0].split("?")[0]
            ipath = posixpath.normpath(posixpath.join(base, clean))
            if ipath in seen:
                continue
            seen.add(ipath)
            try:
                idata = archive.read(ipath)
            except KeyError:
                notes.append(f"image missing: {ipath}")
                continue
            ext = posixpath.splitext(ipath)[1].lower() or ".png"
            fname = f"img-c{n:04d}-{len(images) + 1:02d}{ext}"
            (out / "images" / fname).write_bytes(idata)
            images.append({"file": fname, "unit": name, "source": ipath})
    return units, images


def extract_text(src: Path, out: Path, notes: list[str]):
    raw = src.read_text(encoding="utf-8", errors="replace")
    images = []
    if src.suffix.lower() in {".html", ".htm", ".xhtml"} or raw.lstrip().startswith("<"):
        parser = TextExtractor()
        parser.feed(raw)
        text = parser.text()
        for n, image_src in enumerate(parser.images, 1):
            clean = image_src.split("#")[0].split("?")[0]
            ipath = (src.parent / clean).resolve()
            if not ipath.is_file():
                notes.append(f"image missing: {clean}")
                continue
            fname = f"img-f-{n:02d}{ipath.suffix.lower() or '.png'}"
            (out / "images" / fname).write_bytes(ipath.read_bytes())
            images.append({"file": fname, "unit": "chapter-0001", "source": clean})
    else:
        text = raw
    (out / "text" / "chapter-0001.txt").write_text(text, encoding="utf-8")
    return [{"unit": "chapter-0001", "kind": "file"}], images


def normalize_images(out: Path, images: list[dict], min_area: int, notes: list[str]):
    """Convert pictures to a player format and drop tiny decorations."""
    fitz = load_fitz(required=False)
    if fitz is None:
        notes.append(
            "pymupdf absent: non-PNG pictures keep their format. "
            "Convert them to PNG before the bundle."
        )
        return
    kept = []
    for entry in images:
        path = out / "images" / entry["file"]
        if path.suffix.lower() in PLAYER_FORMATS:
            kept.append(entry)
            continue
        try:
            pix = fitz.Pixmap(str(path))
            if pix.width * pix.height < min_area:
                path.unlink()
                continue
            if pix.colorspace is None or pix.colorspace.n > 3:
                pix = fitz.Pixmap(fitz.csRGB, pix)
            if pix.alpha:
                pix = fitz.Pixmap(pix, 0)
            new = path.with_suffix(".png")
            pix.save(str(new))
            path.unlink()
            entry["file"] = new.name
            entry["width"] = pix.width
            entry["height"] = pix.height
            kept.append(entry)
        except Exception as error:  # noqa: BLE001 - report and continue
            notes.append(f"convert {path.name}: {error}")
            kept.append(entry)
    images[:] = kept


def find_links(out: Path) -> list[dict]:
    hits = []
    for path in sorted((out / "text").glob("*.txt")):
        text = path.read_text(encoding="utf-8")
        for match in LINK.finditer(text):
            context = text[max(0, match.start() - 40):match.end() + 20]
            hits.append(
                {"unit": path.stem, "kind": "link",
                 "target": int(match.group(1)),
                 "context": " ".join(context.split())}
            )
        for match in HEADING.finditer(text):
            hits.append(
                {"unit": path.stem, "kind": "heading",
                 "target": int(match.group(1))}
            )
    return hits


def detect_format(src: Path) -> str:
    suffix = src.suffix.lower()
    if suffix == ".pdf" or src.read_bytes()[:5] == b"%PDF-":
        return "pdf"
    if suffix == ".epub":
        return "epub"
    if suffix in {".html", ".htm", ".xhtml"}:
        return "html"
    return "text"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--min-image-area", type=int, default=10000)
    args = parser.parse_args()
    if not args.source.is_file():
        sys.exit(f"source is not a file: {args.source}")
    out = args.out
    (out / "text").mkdir(parents=True, exist_ok=True)
    (out / "images").mkdir(parents=True, exist_ok=True)
    notes: list[str] = []
    kind = detect_format(args.source)
    if kind == "pdf":
        units, images = extract_pdf(args.source, out, args.min_image_area, notes)
    elif kind == "epub":
        units, images = extract_epub(args.source, out, notes)
        normalize_images(out, images, args.min_image_area, notes)
    else:
        units, images = extract_text(args.source, out, notes)
        normalize_images(out, images, args.min_image_area, notes)
    links = find_links(out)
    (out / "images.json").write_text(json.dumps(images, indent=2), encoding="utf-8")
    (out / "links.json").write_text(json.dumps(links, indent=2), encoding="utf-8")
    print(json.dumps(
        {"format": kind, "units": units, "images": images,
         "link_candidates": len(links), "notes": notes},
        indent=2,
    ))


if __name__ == "__main__":
    main()
