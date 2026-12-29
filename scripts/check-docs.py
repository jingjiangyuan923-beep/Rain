#!/usr/bin/env python3
"""Check relative links and anchors in the repository's Markdown files.

Usage: python3 scripts/check-docs.py [file.md ...]

Without arguments, every Markdown file outside build output and dependency
folders is checked. For each Markdown link, image, or HTML href/src that does
not point to an external URL, the script verifies that the target file or
directory exists and, when a #fragment is present, that the target Markdown
file contains a heading (GitHub slug rules) or an explicit id/name anchor with
that name. Exits with status 1 and lists every broken link if any are found.
Uses only the Python standard library.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path
from urllib.parse import unquote

ROOT = Path(__file__).resolve().parent.parent
SKIP_DIRS = {".build", ".git", ".swiftpm", "dist", "node_modules", "target", "__pycache__"}
EXTERNAL = re.compile(r"^(?:[a-z][a-z0-9+.-]*:|//)", re.IGNORECASE)

FENCE = re.compile(r"^\s*(```|~~~)")
INLINE_CODE = re.compile(r"`[^`\n]*`")
MD_LINK = re.compile(r"!?\[(?:[^\[\]]|\[[^\]]*\])*\]\(\s*<?([^)\s>]+)>?(?:\s+\"[^\"]*\")?\s*\)")
HTML_LINK = re.compile(r"\b(?:href|src)\s*=\s*\"([^\"]+)\"", re.IGNORECASE)
HEADING = re.compile(r"^\s{0,3}(#{1,6})\s+(.*?)\s*#*\s*$")
HTML_ANCHOR = re.compile(r"<a\s+[^>]*\b(?:id|name)\s*=\s*\"([^\"]+)\"", re.IGNORECASE)


def markdown_files() -> list[Path]:
    files = []
    for path in ROOT.rglob("*.md"):
        if not SKIP_DIRS.intersection(path.relative_to(ROOT).parts):
            files.append(path)
    return sorted(files)


def prose_lines(text: str):
    """Yield (line number, line) pairs outside fenced code blocks, with inline code removed."""
    fence = None
    for number, line in enumerate(text.splitlines(), 1):
        match = FENCE.match(line)
        if match:
            marker = match.group(1)
            if fence is None:
                fence = marker
            elif fence == marker:
                fence = None
            continue
        if fence is None:
            yield number, INLINE_CODE.sub("", line)


def github_slug(heading: str) -> str:
    """Approximate GitHub's heading anchor: rendered text, lowercased, punctuation dropped."""
    text = re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", heading)  # links and images keep their text
    text = re.sub(r"<[^>]+>", "", text)  # inline HTML
    text = text.replace("`", "").replace("*", "")
    text = text.strip().lower()
    text = "".join(ch for ch in text if ch.isalnum() or ch in " -_" or _is_mark(ch))
    return text.replace(" ", "-")


def _is_mark(ch: str) -> bool:
    import unicodedata

    return unicodedata.category(ch).startswith("M")


_anchor_cache: dict[Path, set[str]] = {}


def anchors(path: Path) -> set[str]:
    if path in _anchor_cache:
        return _anchor_cache[path]
    found: set[str] = set()
    counts: dict[str, int] = {}
    text = path.read_text(encoding="utf-8")
    fence = None
    for line in text.splitlines():
        match = FENCE.match(line)
        if match:
            marker = match.group(1)
            fence = marker if fence is None else (None if fence == marker else fence)
            continue
        if fence is not None:
            continue
        found.update(HTML_ANCHOR.findall(line))
        heading = HEADING.match(line)
        if heading:
            slug = github_slug(heading.group(2))
            n = counts.get(slug, 0)
            counts[slug] = n + 1
            found.add(slug if n == 0 else f"{slug}-{n}")
    _anchor_cache[path] = found
    return found


def display(path: Path) -> str:
    return str(path.relative_to(ROOT)) if path.is_relative_to(ROOT) else str(path)


def check(path: Path) -> list[str]:
    errors = []
    text = path.read_text(encoding="utf-8")
    for number, line in prose_lines(text):
        targets = MD_LINK.findall(line) + HTML_LINK.findall(line)
        for target in targets:
            if EXTERNAL.match(target):
                continue
            file_part, _, fragment = target.partition("#")
            file_part = unquote(file_part)
            resolved = (path.parent / file_part).resolve() if file_part else path
            where = f"{display(path)}:{number}"
            if not resolved.exists():
                errors.append(f"{where}: missing target {target}")
                continue
            if fragment and resolved.suffix.lower() == ".md":
                if unquote(fragment).lower() not in anchors(resolved):
                    errors.append(f"{where}: missing anchor {target}")
    return errors


def main(argv: list[str]) -> int:
    files = [Path(arg).resolve() for arg in argv] if argv else markdown_files()
    errors = [error for path in files for error in check(path)]
    for error in errors:
        print(error, file=sys.stderr)
    print(f"Checked {len(files)} Markdown files: {len(errors)} broken link(s).")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
