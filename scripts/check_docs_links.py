#!/usr/bin/env python3
"""Validate relative Markdown links in docs/ and the repository root docs."""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
INLINE_LINK_RE = re.compile(r"\[[^\]]*\]\(([^)\s]+)\)")
CODE_FENCE_RE = re.compile(r"^```|^~~~")
# Inline code spans (e.g. `[text](url)` examples or `![](...)`) are not real links.
# Handles multi-backtick spans such as `` `code` ``.
INLINE_CODE_RE = re.compile(r"(`+)(?:(?!\1).)*?\1")


def iter_markdown_files():
    for path in sorted((ROOT / "docs").rglob("*.md")):
        yield path
    for name in ("README.md", "README.zh-CN.md", "CONTRIBUTING.md", "CHANGELOG.md", "ROADMAP.md"):
        path = ROOT / name
        if path.is_file():
            yield path


def strip_code(text: str) -> str:
    lines = []
    in_fence = False
    for line in text.splitlines():
        if CODE_FENCE_RE.match(line.strip()):
            in_fence = not in_fence
            lines.append("")
            continue
        if in_fence:
            lines.append("")
            continue
        lines.append(INLINE_CODE_RE.sub("", line))
    return "\n".join(lines)


def check_link(source: Path, target: str) -> str | None:
    if not target or target.startswith("#"):
        return None
    if re.match(r"^[a-zA-Z][a-zA-Z0-9+.-]*:", target):
        return None
    path_part = target.split("#", 1)[0].split("?", 1)[0]
    if not path_part:
        return None
    resolved = (source.parent / path_part).resolve()
    if not resolved.exists():
        return target
    return None


def main() -> int:
    errors: list[str] = []
    checked = 0
    for md in iter_markdown_files():
        text = strip_code(md.read_text(encoding="utf-8", errors="replace"))
        for match in INLINE_LINK_RE.finditer(text):
            checked += 1
            target = match.group(1)
            missing = check_link(md, target)
            if missing is not None:
                errors.append(f"{md.relative_to(ROOT)}: broken link -> {missing}")

    if errors:
        print(f"FAILED: {len(errors)} broken relative link(s):", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1
    print(f"OK: checked {checked} relative links in docs and root Markdown files.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
