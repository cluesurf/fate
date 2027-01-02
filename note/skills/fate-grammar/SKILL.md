---
name: fate-grammar
description: Design, implement, and verify declarative Fate mine and mint grammars and mills (mine.fate, mint.fate, form.fate, read.fate, lace.fate) for programming languages, DSLs, text formats, indentation-tree dialects, and binary container formats from formal specs, reference parsers, or example snippets. Use whenever creating or modifying any parser or dialect in Fate.
---

# Fate Grammar and Mill Engineering

Build every parser and dialect declaratively using `mine` and `mint` (`mine.fate` + `mint.fate`), paired with `lace` for symmetric serialization (`../fate-lace/SKILL.md`). Never hand-roll imperative character-loop parsers (`L069`) or multi-hundred-line imperative AST walkers. Use full English `kebab-case` rule names with zero abbreviations (`hex-digit`, `line-break`, `optional-space`, never `hexdig`, `crlf`, `ows`), stack sibling `bind` lines (never comma-chain `bind`s), and factor repeated rule patterns into compile-time `tree` / `fuse` templates.

## Stage 0: Pick the Right Substrate

| Target | Architecture | Runtime Engine |
| --- | --- | --- |
| Programming language, query language, markup, expression DSL (`sql`, `json`, `css`, `math`, `latex`, `lean`, `glsl`) | Text PEG grammar (`mine.fate` + `mint.fate` + `form.fate` + `read.fate` + `lace.fate`) | Packrat PEG `mine-text` (`make-mine-engine` + `run-mine`, O(N) memoized, first-rune lookahead, furthest-failure offsets) |
| Self-contained compiled text or byte reader | Compiled `mine.fate` + `code.fate` (outside `role mill`) | Lowered directly to `@fate/grammar/feed` (`text-cursor` or `feed-cursor`) with zero parser runtime |
| Indentation-based Fate dialect (`deck`, `role`, `view`, `code`, or custom `@scope/pkg/dialect`) | Tree-dialect mill (`mine.fate` + `mint.fate` + `form.fate` under `role mill`) | Fate's single tree parser + `mine` tree matcher + `mint` AST constructor |
| Binary format with relative seeks or dynamic format tables (`otf`, `elf`, `zip`, `gzip`, `http2`) | Binary `mine.fate` + `mint.fate` (or `@fate/grammar/feed` cursor for complex relative seeks) | Compiled bounds-checked `list u8` cursor (`read-int`, `read-bytes`, `seek`, `read-bits`) |

One `mine`/`mint` grammar supports three execution modes without duplicating rules:
- **Full AST mode (default):** parses full input into typed `form` values.
- **Streaming mode (`mark stream` and `mark emit`):** compiles a bounded-memory chunked parser yielding records incrementally.
- **Selective extraction mode (`want <path>` and `mark seek`):** parses only requested subtrees and skips untouched frames in O(1).

## Stage 1: Input Intake Protocol

### Formal Spec (EBNF, ABNF, ANTLR, Tree-sitter, Pest, Bison)

1. Separate lexical rules (trivia, comments, identifiers, keywords, numbers, strings, operators) from syntactic rules (expressions, types, statements, declarations).
2. Translate combinators mechanically:
   - Sequence `A B` -> sequential children under `mine <rule>`
   - Alternation `A | B` -> `mine any` ordered longest/most-specific first
   - Optional `A?` -> `mine maybe`
   - Zero-or-more `A*` -> `mine list`
   - One-or-more `A+` -> `A` followed by `mine list` of `A`
   - Exact count `A{n}` -> `mine mark` with `bind width, n`
   - Character range `[a-z]` -> `mine range` with stacked `bind base, 'a'` and `bind head, 'z'`
   - Negative lookahead `!A` -> `mine not`
3. Eliminate all direct and indirect left recursion (`E -> E op T | T` becomes `T` followed by `mine list` of `op T`).
4. Lower operator precedence into a clean ladder (`expr -> assign -> logic-or -> logic-and -> eq -> cmp -> add -> mul -> unary -> postfix -> primary`).

### Reference Parser Source

1. Extract maximal-munch tokenization, keyword boundaries, escapes, raw/multiline strings, and comment nesting first.
2. Map recursive-descent functions to `mine` rules, Pratt binding powers to a precedence ladder (right-associative via `mine maybe`, left-associative via `mine list`), and ad-hoc lookahead to ordered `mine any` + `mine not`.
3. Reuse the reference parser's positive and negative fixtures as your differential oracle corpus.

### Example Snippets Only

Run a 6-pass synthesis loop:
1. Inventory all token shapes, comments, trivia rules, literals, identifiers, keywords, and operators sorted longest-first.
2. Map top-level framing, block delimiters, and separator rules.
3. Build the expression precedence lattice and document any ambiguous precedence choices in header comments.
4. Factor recurring nonterminals (`parameter-list`, `type-expression`, `block`).
5. Implement bottom-up (`mine.fate` + `form.fate` + `mint.fate`) and parse every example immediately.
6. Synthesize at least 15 adversarial boundary fixtures (keyword prefixes like `returnValue`, left-associative chains `a - b - c`, nested delimiters, trailing tokens, unclosed strings/comments, Unicode identifiers) and fix every ambiguity.

## Stage 2: Seven PEG Correctness Invariants

Every `mine.fate` grammar must satisfy all seven invariants before shipping:

1. **Zero left recursion:** no rule may reach itself without consuming at least one rune or byte.
2. **Zero nullable `mine list`:** every iteration of `mine list` must consume at least one unit (never put `mine maybe` or `mine not` as the sole child of `mine list`).
3. **Longest-match ordering in `mine any`:** place `!==` before `!=` before `!`, `float-literal` before `integer-literal`, and `keyword` before `identifier`.
4. **Word-boundary guards on keywords:** terminate every keyword rule with `mine not` + `identifier-continue` so `if` never consumes the prefix of `iffy`.
5. **Explicit trivia discipline:** keep `optional-space` (zero or more) separate from `required-gap` (one or more or non-identifier boundary).
6. **Interpolation disjointness:** ensure `{expr}` or `{{expr}}` never collides with native set braces or regex quantifiers.
7. **Deterministic error offsets:** check closing delimiters and required clauses after committing prefixes so furthest-failure diagnostics point to the exact error site.

## Stage 3: Canonical `mine.fate` and `mint.fate` Templates

### Text PEG Grammar

```fate
mine assignment-line
  mine optional-space
  mine assignment-key
  mine '='
  mine optional-space
  mine assignment-value

mine keyword-let
  mine 'let'
  mine not
    mine identifier-continue

mine add-expression
  mine multiply-expression
  mine list
    mine optional-space
    mine any
      mine '+'
      mine '-'
    mine optional-space
    mine multiply-expression
```

```fate
mint assignment-line, like config-entry
  case assignment-key
    save key
  case assignment-value
    save value
  make config-entry
    bind key, key
    bind value, value
```

Note: `mine '<literal>'` matches a single rune or literal text automatically. Use `mine form, <name>` only when a rule name collides with a built-in combinator (`list`, `any`, `maybe`, `not`, `range`, `until`, `at`, `case`, `bits`, `byte`, `int`, `bytes`, `tag`, `fixed`, `skip`, `let`, `mark`, `check`). Always check that the matched end offset equals total input length so trailing garbage fails closed.

### Tree-Dialect Mill (`role mill`)

```fate
# mine.fate
mine config-file
  mine maybe
    mine term, term version
      mine text
        site version
  mine list
    mine form, like config-entry
      site entry

# mint.fate
mint config-file, like config-document
  case version
    site version
  case entry, mint config-entry
    site entry
  hook make
    make config-document
      bind version, read version
      bind entry, read entry
```

## Stage 4: Five-Class Verification Gate

Never ship a grammar without passing all five test classes plus `fate format --check` and `fate lint`:

1. **Positive coverage:** every production, keyword, escape, and operator parses to exact expected AST forms.
2. **Precedence and associativity:** verify `a + b * c`, `a - b - c`, `a ^ b ^ c`, unary/postfix, and parenthesized overrides.
3. **Negative and diagnostic accuracy:** malformed inputs (missing delimiter, trailing tokens, bad escape, unclosed comment, keyword as identifier) fail closed at the expected rune/byte offset.
4. **Streaming and round-trip parity:** chunk-split streaming (`chunk_size = 1`) matches full parse, and when `lace.fate` exists, `parse(render(parse(src)))` equals `parse(src)`.
5. **Cross-backend check:** run `fate test` on native Rust and Node (`fate test <suite>` and `fate test <suite> --environment node`), typing empty `make none` bindings explicitly (`like maybe <T>`).
