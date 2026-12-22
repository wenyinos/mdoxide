#!/usr/bin/env python3
"""Validate MDOxide i18n locale files against t!(...) calls in src/."""

from __future__ import annotations

import re
import sys
from pathlib import Path

import yaml

ENABLED_LOCALES = ["en", "zh_Hans", "ja", "de", "es"]
COMPLETE_LOCALES = {"en", "zh_Hans"}
T_CALL_RE = re.compile(r'\bt!\(\s*"([^"]+)"')
BARE_PLACEHOLDER_RE = re.compile(r"(?<!%)\{([a-zA-Z_][a-zA-Z0-9_]*)\}")
PERCENT_PLACEHOLDER_RE = re.compile(r"%\{([a-zA-Z_][a-zA-Z0-9_]*)\}")


def flatten_yaml(data: object, prefix: str = "") -> dict[str, object]:
    out: dict[str, object] = {}
    if isinstance(data, dict):
        for k, v in data.items():
            key = f"{prefix}.{k}" if prefix else str(k)
            out.update(flatten_yaml(v, key))
    else:
        out[prefix] = data
    return out


def collect_used_keys(src_dir: Path) -> set[str]:
    used: set[str] = set()
    for rs_file in sorted(src_dir.rglob("*.rs")):
        text = rs_file.read_text(encoding="utf-8")
        for match in T_CALL_RE.finditer(text):
            used.add(match.group(1))
    return used


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    locales_dir = root / "locales"
    src_dir = root / "src"

    locales: dict[str, dict[str, object]] = {}
    for lang in ENABLED_LOCALES:
        path = locales_dir / f"{lang}.yaml"
        if not path.is_file():
            print(f"ERROR: missing locale file: {path}", file=sys.stderr)
            return 1
        with path.open(encoding="utf-8") as fh:
            parsed = yaml.safe_load(fh) or {}
        locales[lang] = flatten_yaml(parsed)

    used_keys = collect_used_keys(src_dir)
    errors: list[str] = []

    # 1. Missing keys for complete locales (en, zh_Hans); report fallback count for partial locales.
    for lang in ENABLED_LOCALES:
        missing = sorted(k for k in used_keys if k not in locales[lang])
        if lang in COMPLETE_LOCALES:
            for k in missing:
                errors.append(f"[{lang}] missing key used in src/: {k}")
        elif missing:
            print(f"INFO: [{lang}] {len(missing)} keys fall back to en")

    # 2. Empty string values across all enabled locales.
    for lang in ENABLED_LOCALES:
        for k, v in sorted(locales[lang].items()):
            if isinstance(v, str) and v.strip() == "":
                errors.append(f"[{lang}] empty string value for key: {k}")

    # 3. Bare {var} placeholders missing leading '%'.
    for lang in ENABLED_LOCALES:
        for k, v in sorted(locales[lang].items()):
            if not isinstance(v, str):
                continue
            bare = BARE_PLACEHOLDER_RE.findall(v)
            if bare:
                errors.append(
                    f"[{lang}] bare placeholder(s) {bare} (expected %{{...}}) in key: {k}"
                )

    # 4. Non-English placeholders must be a subset of en.yaml placeholders.
    en_data = locales["en"]
    for lang in ENABLED_LOCALES:
        if lang == "en":
            continue
        for k, v in sorted(locales[lang].items()):
            if not isinstance(v, str):
                continue
            en_val = en_data.get(k)
            if not isinstance(en_val, str):
                continue
            en_ph = set(PERCENT_PLACEHOLDER_RE.findall(en_val))
            lang_ph = set(PERCENT_PLACEHOLDER_RE.findall(v))
            extra = sorted(lang_ph - en_ph)
            if extra:
                errors.append(
                    f"[{lang}] extra placeholder(s) {extra} not in en ({sorted(en_ph)}) for key: {k}"
                )

    if errors:
        print(f"FAILED: {len(errors)} i18n check error(s):", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    print(
        f"OK: checked {len(used_keys)} src/ keys across {len(ENABLED_LOCALES)} enabled locales "
        f"({', '.join(ENABLED_LOCALES)})."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
