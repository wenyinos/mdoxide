# MDOxide

**English** | [简体中文](README.zh-CN.md)

A native WYSIWYG Markdown editor written in Rust, built with `egui`/`eframe` — no WebView, no Electron, no JavaScript runtime.

MDOxide reimplements [MarkText](https://github.com/marktext/marktext)'s editing experience in Rust. It started from an MIT-licensed egui editor; full attribution is in [`NOTICE`](NOTICE).

The name: **Oxide** (Rust's oxidized-iron identity) + **MD** (Markdown).

## Status

**v0.9.10 released.** Follow-up hotfix on top of v0.9.9: fixes escape-aware caret mapping when clicking visible punctuation, cleans empty "Untitled" tabs on single-instance IPC opens, unescapes backslash escapes in link labels and wikilink aliases, reads Linux private memory from `smaps_rollup`, computes per-frame line offsets lazily, and drops the retired marker-folding test module. Release artifacts are built by GitHub Actions for Linux x86_64/aarch64 and Windows x64/ARM64.

## What works today

- WYSIWYG markdown editing (per-block rendered/editing switch, commit-boundary undo)
- Raw / Rendered / Split view modes
- MarkText-style chrome: 32px frameless title bar with hamburger application menu, quick view-mode switch, focus and settings shortcuts, centred document path, 28px tab strip with accent underline, selection format toolbar, typewriter mode
- Text context menus in Raw and Rendered modes: copy / cut / paste / select all, plus "Copy All (Plain Text)" and "Copy as Markdown" in preview
- Focus mode dims inactive blocks; Zen mode hides the sidebar and status bar but keeps the tab strip visible
- Typography tuned to MarkText: 15px body text, 1.8× line height in Rendered view and 1.6× in Raw view; table cells wrap and grow to fit their content
- Bundled Source Han Sans for reliable CJK rendering; fcitx5 IME verified on Wayland (preedit, candidate window, backspace, commit, Esc)
- CommonMark + GFM via `comrak`; syntax highlighting via `syntect`
- Native Mermaid rendering (11 diagram types) in the editor; HTML export embeds SVG for Flowchart and falls back to code blocks for other diagram types
- RaTeX math rendering (inline `$...$` and display `$$...$$`, click-to-edit) in the Rendered view and in HTML/PDF exports
- HTML and PDF export with embedded CJK fonts, tables, code blocks, links, and formula images
- File tree, workspace mode, find & replace (regex)
- Revision-driven editor/cache invalidation; one external-change entry point
- Single `Document` owner for body, path, encoding and undo history (`Tab` exposes explicit transaction methods with `DerefMut` removed)
- Rich Markdown blocks: `<details>/<summary>`, aligned `<div>`, `kbd`/`sup`/`sub`, click-to-open Mermaid popup, full gitGraph attributes
- Rendered-view keyboard navigation, preview lock and frontmatter property cards
- Independent editor/rendered/terminal fonts, including custom system fonts and Nerd Font glyph fallback
- Per-row settings search, runtime stats in the Outline/Stats panel (CJK fonts, complex scripts, Mermaid cache, terminal sessions), native title bar option and Linux primary-selection paste
- Raw edits are recorded as operations (no per-keystroke full-document conversion or diff)
- Durable atomic writes for config, session and recovery files; previous config kept as backup
- Crash-recovery snapshots are serialized on a background writer; workspace indexing is debounced and single-worker
- Code execution capped at 2 MB with process-tree termination; HTML active content is opt-in; terminal layout auto-load is off by default
- 5 UI languages (`en`, `zh_Hans`, `ja`, `de`, `es`; 991 translation keys, `en`/`zh_Hans` complete)

## Known limitations

- Math inside table cells and headings renders as formula images in Rendered view; inside a formula cell, single-token inline markup (e.g. `**bold**`) still renders, while markup spanning whitespace may fall back to plain text
- PDF v1: Mermaid blocks render as code blocks, images are placeholders, and bidi reordering is not applied
- Cross-block drag selection and inline-marker folding are hard-disabled in v0.9.10 (no user-facing toggle yet); formatted-block editing uses the standard `TextEdit` layouter until the galley/rich-style rewrite lands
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
