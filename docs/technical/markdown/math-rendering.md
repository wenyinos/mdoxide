# Math Rendering in the Rendered Editor

Status: **implemented** (v0.9.7)

Rendered (V) mode draws `$...$` inline math and `$$...$$` display math as RaTeX textures. The source buffer keeps the dollar delimiters; clicking a formula block opens the regular formatted editor for that paragraph or list item.

## Pipeline

```
Markdown source
  └─ comrak (extension.math_dollars = true)
       └─ NodeValue::Math { literal, display_math }
            └─ MarkdownNodeType::Math { literal, display }
                 ├─ math_block::render_math_formatted_session (display / click-to-edit)
                 └─ inline::render_inline_content → math_widget::show_math_inline
                      └─ math_render::render_latex (ratex-parser → layout → PNG + baseline)
```

`comrak` produces Math nodes as inline children of paragraphs, including multi-line `$$...$$` blocks. There is no separate top-level Math block node.

## Key modules

| Module | Role |
|---|---|
| `src/markdown/parser.rs` | Enables `math_dollars` and maps `NodeValue::Math` |
| `src/markdown/editor/math_block.rs` | `node_contains_math` / `node_has_inline_math`; display/edit controller for math paragraphs and list items |
| `src/markdown/editor/blocks.rs` | Routes paragraphs and list items with Math into `render_math_formatted_session` |
| `src/markdown/editor/inline.rs` | Per-node inline display; sets the shared row ascent and aligns text to formula baselines |
| `src/markdown/math_render.rs` | `render_latex` returns PNG bytes plus logical width/height and baseline; `render_latex_png` stays for HTML/PDF export |
| `src/markdown/math_widget.rs` | `MathImage` texture cache keyed by formula/color/size/DPR; inline and display placement |

## Layout details

- **Inline math**: `render_inline_content` computes `row_ascent = max(text ascent, formula baseline)` and stores it in egui temp data. Text runs and formula textures are top-padded to that shared baseline.
- **Display math**: the formula ends the current wrapped row, is scaled down when wider than the available width, and is centred before starting a new row.
- **Cache**: 256 entries, keyed by `(latex, color, size, dpr)`. Failed parses are cached as negative results to avoid re-rendering every frame.
- **Line height**: rendered mode uses `RENDERED_LINE_HEIGHT_FACTOR = 1.8`; the raw editor uses `RAW_LINE_HEIGHT_FACTOR = 1.6`.

## Known limitations

- Math inside table cells still renders as source text because table cells use a `LayoutJob` and cannot embed textures.
- Math inside headings is not routed through `math_block`; headings use a single-line TextEdit.

## Tests

- `src/markdown/math_render.rs`: PNG output and logical metrics/baseline.
- `src/markdown/editor/math_block.rs`: inline vs display Math AST detection.
