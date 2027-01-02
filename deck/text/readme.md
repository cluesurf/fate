# `@fate/text`

Headless, universal multi-cursor text and code engine in 100% pure Fate 4.0+, compiling identically to Rust (native desktop), Swift (iOS), Kotlin (Android), TypeScript/WASM (browser), and terminal TUI.

## Architecture

- `code/rope.fate`: Chunked immutable `text-rope` with cached per-chunk rune counts and line-break summaries for fast O(chunks) `offset <-> (row, column)` translation and structural sharing on edits.
- `code/script.fate`: Full universal script support covering LTR, RTL, Vertical-RL (Japanese/Chinese/Mongolian-style), Vertical-LR, UAX #9 First-Strong BiDi line detection, writing-mode-aware visual arrow mapping, and grapheme-cluster-safe deletion/stepping across Latin, Arabic harakat, Hebrew niqqud, Devanagari/Indic matras, Thai, Tibetan, variation selectors, and ZWJ sequences.
- `code/selection.fate`: Directional multi-cursor `text-selection` (sorted, merged, non-overlapping ranges), atomic `text-transaction` changes, `map-position` / `map-selection`, and exact `invert-transaction`.
- `code/history.fate`: Bounded lossless multi-cursor undo and redo stack (`edit-history`).
- `code/search.fate`: Case-sensitive, case-insensitive, and whole-word search plus atomic undoable replace-all transactions.
- `code/multi-buffer.fate`: Composable excerpts across multiple buffers (`multi-buffer`) for project search, diffs, and live emit previews.
- `code/state.fate`: Level-6 headless `editor-controller` owning buffers, cursors, commands, diagnostics, proof/trace gutter annotations, viewport snapshots, and a sliding `ime-mirror-window` for browser and mobile OS IMEs.
- `code/interface.fate`: Canonical `@fate/text/interface` swappable skins (declarative `lace` HTML/CSS/ARIA skin + headless plain/TUI frame renderer) driven purely by `editor-viewport-snapshot`.
- `code/base.fate`: Public barrel.
