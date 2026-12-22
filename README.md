# MDOxide

**English** | [简体中文](README.zh-CN.md)

A native WYSIWYG Markdown editor written in Rust, built with `egui`/`eframe` — no WebView, no Electron, no JavaScript runtime.

MDOxide reimplements [MarkText](https://github.com/marktext/marktext)'s editing experience in Rust. It started from an MIT-licensed egui editor; full attribution is in [`NOTICE`](NOTICE).

The name: **Oxide** (Rust's oxidized-iron identity) + **MD** (Markdown).

## Status

**v0.9.5 released.** Completes the full-repo v0.9.2 audit remediation (Phases 1–4, PR #11): eliminates verified UTF-8/indexing panics and Mermaid/Vim/IME/view bounds bugs; hardens HTML/PDF export (layered trust roots, magic-byte image checks, AST-stage math, URL allowlist), single-instance IPC (256-bit random token), updater URLs, terminal layout validation, save/recovery state machine, i18n (`scripts/check_i18n.py`), and Windows NSIS upgrades; adds bounded LRU caches across editor/images/PDF/math/Mermaid, eliminates all 4 font `Box::leak` sites via `Arc<FontData>`, caches HarfRust `ShaperData`, and moves search/PDF/pipeline I/O off the UI thread; removes dead code and 5 stub locales, hardens CI/release workflows (`Quality & Lint`, MSRV 1.92, stripped Linux packages, AppStream metainfo), removes `impl DerefMut for Tab` in favor of explicit transaction APIs, and splits 7 monolithic modules while preserving public paths. Verified across Linux (`1782` passed) and Windows (`1783` passed) in GitHub Actions CI. Release artifacts are built by GitHub Actions for Linux x86_64/aarch64 and Windows x64/ARM64.

## What works today

- WYSIWYG markdown editing (per-block rendered/editing switch, commit-boundary undo)
- Raw / Rendered / Split view modes
- MarkText-style chrome: 32px frameless title bar with hamburger application menu, quick view-mode switch, focus and settings shortcuts, centred document path, 28px tab strip with accent underline, selection format toolbar, typewriter mode
- Text context menus in Raw and Rendered modes: copy / cut / paste / select all, plus "Copy All (Plain Text)" and "Copy as Markdown" in preview
- Focus mode dims inactive blocks; Zen mode hides the sidebar and status bar but keeps the tab strip visible
- Typography tuned to MarkText: 15px body text at 1.6× line height; table cells wrap and grow to fit their content
- Bundled Source Han Sans for reliable CJK rendering; fcitx5 IME verified on Wayland (preedit, candidate window, backspace, commit, Esc)
- CommonMark + GFM via `comrak`; syntax highlighting via `syntect`
- Native Mermaid rendering (11 diagram types) and Mermaid SVG in HTML export
- RaTeX math rendering in the editor and in HTML/PDF exports
- HTML and PDF export with embedded CJK fonts, tables, code blocks, links, and formula images
- File tree, workspace mode, find & replace (regex)
- Revision-driven editor/cache invalidation; one external-change entry point
- Single `Document` owner for body, path, encoding and undo history (`Tab` exposes explicit transaction methods with `DerefMut` removed)
- Rich Markdown blocks: `<details>/<summary>`, aligned `<div>`, `kbd`/`sup`/`sub`, click-to-open Mermaid popup, full gitGraph attributes
- Rendered-view keyboard navigation, preview lock and frontmatter property cards
- Independent editor/rendered/terminal fonts, including custom system fonts and Nerd Font glyph fallback
- Per-row settings search, runtime stats (fonts/Mermaid cache/terminal), native title bar option and Linux primary-selection paste
- Raw edits are recorded as operations (no per-keystroke full-document conversion or diff)
- Durable atomic writes for config, session and recovery files; previous config kept as backup
- Crash-recovery snapshots are serialized on a background writer; workspace indexing is debounced and single-worker
- Code execution capped at 2 MB with process-tree termination; HTML active content is opt-in; terminal layout auto-load is off by default
- 10 UI languages (1006 aligned translation keys)

## Known limitations

- PDF v1: Mermaid blocks render as code blocks, images are placeholders, and bidi reordering is not applied
- Preview text selection is per block; cross-block selection is not supported (use "Copy All" for the whole document)
- macOS is not supported

## Build

Requirements: stable Rust (specified in `rust-toolchain.toml`), plus the usual Linux GUI dev packages (`gtk3-devel`, `libxkbcommon-devel`, `wayland-devel` on Fedora).

```bash
cargo run --release        # run
cargo test --release       # full test suite
cargo build --release      # binary at target/release/mdoxide
```

## License

MIT. MDOxide reimplements the UX of MarkText and contains code derived from an MIT-licensed upstream project; see [`NOTICE`](NOTICE) for attribution details.
