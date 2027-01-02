---
name: fate-clean-codegen
description: Enforce clean, idiomatic, human-readable Rust, TypeScript, Swift, and Kotlin code generation from Fate across rules G001 through G010 including zero framework/double-underscore prefixes, verb-first host naming, Fate width budgets, Six-Law Vertical Rhythm, separate imported runtime modules, and named constants. Use whenever editing any Fate backend emitter or auditing generated output.
---

# Fate Clean Codegen (`G001` through `G010`)

Every file emitted by Fate for Rust (`.rs`), TypeScript (`.ts`), Swift (`.swift`), and Kotlin (`.kt`) must read like idiomatic, hand-crafted target code. These ten rules port Fate's own formatter (`layout.fate`) and style guide directly to every backend target.

## The Ten Codegen Rules

### `G001` Zero Single-Line Crammed Blocks

Expand every `if`, `else`, `for`, `while`, `loop`, `match`, `when`, `switch`, `guard`, `try`, `catch`, `finally`, function, `impl`, `extension`, `struct`, `class`, `interface`, `protocol`, `enum`, and `object` body onto properly indented multi-line braced blocks. Never separate statements on one line, never cram nested declarations onto one line, and never close two blocks on the same line (`} }`). Empty marker blocks (`impl std::error::Error for Exception {}`) and short single-expression closures stay concise.

### `G002` Verb-First Idiomatic Host Naming

Generated identifiers use natural, verb-first target naming with zero compiler-brand or double-underscore prefixes (`Fate*`, `fate_*`, `FATE_*`, `__fate_*`, `__Fate_*`, `__at0`, `__walked0`, `__got`, `__item`). Never emit marker comments or brand-prefixed error names into user output.

- Bad: `fun fateListWriteDefect(...)`, `fn __fate_ring()`, `class FateException`
- Good: `fun throwListWriteDefect(...)`, `fn wake_executor()`, `class RaisedError` / `struct Exception`

### `G003` Width Budgets Across Code and Comments

- Wrap `//` comments cleanly at 64 to 88 columns (hard cap 88, excluding bare URLs).
- Wrap code lines cleanly at 88 columns (hard cap 100, excluding URLs and single long string literals).
- Place one field per line on multi-field `struct`/`class`/`interface` declarations (3+ fields or > 88 chars) and stack 4+ parameter signatures over 88 chars.

### `G004` Reusable Helper Extraction and Zero Statement Ternaries

Never paste repeated bounds-checking blocks, inline `.let`/`.also` bounds closures, or inline `(() => { ... })()` IIFEs at call sites. Factor reusable logic into named helpers and emit one clean call (`read_at(&items, index)`, `readAt(items, index)`). Never emit statement-level or side-effect `? :` ternaries (emit explicit multi-line `if` / `else` blocks instead).

### `G005` Six-Law Vertical Rhythm

- Leave one blank line after every multi-line control or declaration block before the next sibling statement.
- Leave one blank line before a multi-line loop or branch block when preceded by a sibling statement.
- Leave one blank line between multi-line `match`/`when`/`switch` arms.
- Leave one blank line before a closing `return`, `throw`, or process `exit` after multi-line setup.

### `G006` Named Constants and Full Parameter Names

Extract magic numeric limits and sentinels (`9223372036854775808.0`, `9007199254740991`, `1048576`, `64` frame caps) into `UPPER_SNAKE_CASE` constants (`MIN_INT64_DOUBLE`, `MAX_PREALLOC_CAPACITY`, `FRAME_LIMIT`). Use descriptive parameter names (`longValue`, `doubleValue`, `index`, `value`) rather than opaque single-letter placeholders (`l`, `d`, `v`).

### `G007` Expression-Bodied Function Line Breaks

Never cram `= when (`, `= if (`, `= try {`, `= match`, or `= switch` onto a function signature line. Break right after `=` onto the next indented line or use a braced block body.

### `G008` Consistent Indentation and Braced Control Flow

Use 4 spaces in Rust and 2 spaces in TypeScript, Swift, and Kotlin, with zero tabs and zero mixed indent widths. Always brace `if`, `for`, and `while` bodies.

### `G009` Separate Imported Runtime Module

User output files import shared runtime helpers from a dedicated `runtime` module (`mod runtime;`, `import { ... } from './runtime'`, `import runtime.*`) instead of pasting runtime classes or math wrappers inline into every generated file. Emit direct native math calls (`Math.sin`, `f64::sin`, `Foundation.sin`, `kotlin.math.sin`), deduplicate imports, and emit zero stray trailing punctuation in Swift or Kotlin.

### `G010` Paragraph Density and Whitespace Hygiene

- Cap consecutive blank lines at `1`.
- Never emit 30 or more unbroken consecutive non-blank statement lines inside a function body.
- Emit zero trailing spaces on any line.

## Target Summary Matrix

| Rule | Rust (`.rs`) | TypeScript (`.ts`) | Swift (`.swift`) | Kotlin (`.kt`) |
| --- | --- | --- | --- | --- |
| `G002` Naming | `snake_case`, verb-first (`exit_unhandled`, `Exception`) | `camelCase`/`PascalCase` (`throwListReadDefect`, `RaisedError`) | `camelCase`/`PascalCase` (`valueEquals`, `RaisedError`) | `camelCase`/`PascalCase` (`throwListWriteDefect`, `normalizeKey`) |
| `G008` Indent | 4 spaces, zero tabs | 2 spaces, braced blocks | 2 spaces, braced blocks | 2 spaces, braced blocks |
| `G009` Runtime | `mod runtime;` + `f64::sin` | `import { ... } from './runtime'` + `Math.sin` | Shared runtime + single `import Foundation` | `import runtime.*` + `kotlin.math.sin` |

## Inspecting Emitted Output

Emit all four targets from one `.fate` module to inspect code quality directly:

```sh
fate build --emit node code/app.fate --output tmp/app.ts
fate build --emit rust code/app.fate --output tmp/app.rs
fate build --emit swift code/app.fate --output tmp/app.swift
fate build --emit kotlin code/app.fate --output tmp/app.kt
```
