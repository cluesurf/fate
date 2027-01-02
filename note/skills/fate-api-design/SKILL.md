---
name: fate-api-design
description: Design and audit clean, minimal Fate public APIs across modules and decks including English kebab-case naming, zero abbreviations, receiver methods, cohesive option forms, typed mode unions, failure semantics, and mark private encapsulation. Use before publishing or refactoring any Fate module or package API.
---

# Fate Public API Design

Design every public `task`, method, `form`, `take` parameter, and `link` field in a Fate module so call sites read like crisp, unambiguous English across all target languages.

## Base Naming Rules

1. **Zero module-prefix or suffix stutter:** rely on module-scoped imports (`load @fate/base/path` -> `resolve`, `load @fate/base/toml` -> `parse`), never `path/resolve-path` or `toml/parse-toml` in new APIs.
2. **Full English `kebab-case` everywhere:** never abbreviate identifiers, parameters, or fields (`configuration` not `config`/`cfg`, `directory` not `dir`, `position` not `pos`, `argument` not `arg`, `maximum` not `max`, `minimum` not `min`, `specification` not `spec`, `milliseconds` not `ms`, `source` not `src`, `buffer` not `buf`, `value` not `val`, `index` not `idx`, `context` not `ctx`, `options` not `opts`, `rune` not `char`). Reserve single-letter names strictly for math or geometry coordinates (`x`, `y`, `z`).
3. **Tasks are verbs, forms and values are nouns, exceptions never end in `-error`:**
   - Good tasks: `read`, `write`, `parse`, `format`, `resolve`, `verify`, `normalize-ports`
   - Good forms: `request`, `response`, `command`, `work-item`
   - Good exceptions: `absence`, `excess`, `mismatch`, `timeout`, `invalid-port` (never `port-error`)
4. **Keep public verbs concise:** keep public `task` names to 1 to 3 hyphen-separated words. Hide internal implementation helpers with `mark private` and constructor details with `mark hide`.
5. **Prefer receiver methods on forms:** expose collection and type operations as methods (`items.push(v)`, `items.get(i)`, `items.length`, `text.trim()`, `table.has(k)`, `table.get(k)`) instead of free wrapper functions.
6. **Consistent vocabulary:** use `length` (not `size`/`count`), `has`/`get`/`set`/`remove` on maps (not `holds`/`lookup`/`drop`/`delete`/`erase`), `copy` (not `clone`), `is-same`/`is-different` (not `is-equal-to`), and `format`/`parse`/`make` for conversions instead of `to-*`/`as-*`/`into-*` proliferation.
7. **Collapse directional or variant sprawl:** prefer one public verb with a typed `side` or `scope` union parameter over multiplying `trim-start` / `trim-end` / `pad-start` / `pad-end` / `push-front` / `pop-back` exports when designing a new module.
8. **Zero leaked internal suffixes:** never export public names ending in `-raw`, `-shim`, `-bridge`, `-face`, `-fallback`, `-helper`, or `-internal`.

## Signature and Parameter Discipline

- **Cap positional parameters:** keep public `task` signatures to 1 to 4 non-`self` `take` parameters. Group 5+ related inputs into a named option `form` with `fall` defaults.
- **No boolean flag soup:** never accept 2+ positional `boolean` `take` parameters on one public task. Replace flags with a small tagged union `form` (`case strict` / `case lenient`) or an option `form`.
- **Predictable parameter order:** `self` first, primary subject next, natural pairs `(host, port)`, `(from, to)`, `(start, end)`, callbacks and `options` last.
- **Call-site clarity:** callers use positional syntax for 1 or 2 obvious arguments (`add(1, 2)`, `items.get(0)`) and stacked `bind <param>, <value>` for 3+ arguments or non-obvious flags (`fate lint` checks `L064`).

## Failure and Type Semantics

- **Expected absence:** return `maybe <T>` (`@fate/base/maybe`), never `-1`, `""`, or `false` sentinels.
- **Parse, I/O, or domain failure:** declare a typed `mold <name>, like <parent>` exception and raise with `halt <name>` (or return `result <T>, <E>` when failure values are stored in data structures).
- **Closed string sets:** never accept `like text` for a closed set of modes (`'fast' | 'safe'`). Define a sum `form` (`case fast` / `case safe`) so callers get compile-time exhaustiveness via `sift`.
- **Cross-backend parity:** every public API must behave identically on TypeScript, Rust, Swift, and Kotlin (or fail closed explicitly on unsupported host capabilities).

## Four-Question Pre-Ship API Audit

Before shipping any new module or deck, run `fate lint <files>` (checks `L001`, `L064`, `L070`, `L082`, `L087`, `L093`) and check these four questions:

1. **Call-site readability:** write three realistic call sites. Does each read cleanly without jumping to the callee definition?
2. **Parameter order:** does every signature put `self`, primary subject, natural pairs, and trailing callbacks/options in standard order?
3. **Failure semantics:** is absence `maybe`, external error a typed `mold` or `result`, and programmer defect consistent across all four targets?
4. **Encapsulation:** are every helper task (`mark private`) and internal constructor (`mark hide`) hidden from the public surface?
