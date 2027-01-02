# Fate 4.0+ Language and DSL Reference

Concise, complete reference for modern Fate 4.0+ (`0.4.6`). Concise syntax is active everywhere by default with zero opt-in flag.

## Tree Layout Rules

Every `.fate` file parses with one indentation-tree parser that knows no keywords:

1. **A space** nests the next word under the previous word.
2. **A comma** closes one level to a sibling (never past the line head or outside parentheses `(...)`).
3. **2-space indentation** opens children under the line above.

Literals (`'...'`, `42`) and closed calls `f(a, b)` open no depth level. Always parenthesize nested calls in value and condition positions (`add(double(n), 1)`, `case is-above(x, 0)`). Comments start with `#`. Leave one blank line after any multi-line block before the next sibling statement.

## Literals and Text Scopes

| Syntax | Type | Behavior |
| --- | --- | --- |
| `'hello {name}'` | `text` | Single-quoted text with `{expr}` interpolation and escapes (`\n`, `\t`, `\\`, `\'`, `\u(hhhh)`, `\x(hh)`) |
| `text Hello {name}` | `text` | Inline text scope to end of line |
| `text(Hello (nested))` | `text` | Balanced-paren text scope preserving inner parens |
| `role text` + indented block | `text` | Dedented multi-line text preserving blank lines and interpolation (never use `'a\nb'` blobs) |
| `role fate` / `role code` | `text` | Verbatim embedded block with zero escaping and zero interpolation |
| `42`, `-7`, `0x1f`, `0b1010`, `0o17`, `0u03bb` | `number` | Checked signed whole integer (`i64` native, safe 53-bit on JS) |
| `1.5`, `-3.5` | `float` | IEEE-754 64-bit float (`number` widens to `float`, never vice versa) |
| `true`, `false` | `boolean` | Truth value |
| `void` | `void` | Unit / no value |

Grammar literals delegate to declarative mills under `@fate/grammar/text/*`: `math(x^2 + 1)` / `$x^2$`, `pattern([0-9]{2,4})`, `glob(**/*.(ts|js))`, `query(select * from users where id = {{user-id}})`, `schedule(0 9 * * 1-5)`.

## Scalar and Container Types

- Scalars: `text`, `number` (aliases `integer`, `size`), `natural-number` (`>= 0` in proofs, saturating natural subtraction), `float`, `boolean`, `void`, `bytes`.
- Fixed-width integers (`u8`, `u16`, `u32`, `u64`, `u128`, `i8`, `i16`, `i32`, `i64`, `i128`): literal-checked and width-checked by default (`FATE_WIDTH_RANGES=1`). Use `@fate/base/integer/big` (`big-integer`) and `@fate/base/decimal` (`big-decimal`) for unbounded integer or exact base-10 arithmetic.
- Containers: single-argument generics write `like list text` or `like list, like text`. Multi-argument generics write `like hash text, number` or indented sibling `like` children:

```fate
take headers
  like hash
    like text
    like text
```

- `unknown` is unconditionally strict and requires narrowing via `sift` (with `miss`) or type predicates (`is-text`, `is-number`, `is-float`, `is-boolean`) before typed use. `dynamic` is reserved for unchecked FFI boundaries.

## Bindings and Access

- `firm x, 1` declares an immutable binding or compile-time module constant.
- `flex n, 0` declares a mutable local binding.
- `save n, add(n, 1)` reassigns an existing `flex` binding (never shadows inside `case`/`miss`/`walk`).
- Dot reads fields, receiver methods, and indices: `user.name`, `items.0`, `items.{index}`, `xs.push(v)`, `xs.length`, `s.trim()`, `m.has(k)`. Slash `/` stays strictly for imports, paths, globs, URL routes, and math division.
- Hash literals use `make hash` with indented `save <key>, <value>` entries (never `bind`).
- Built-in value heads (`text`, `code`, `read`, `make`, `bind`, `link`, `wait`, `hook`, `term`) match before local names. Reference a colliding local with `read <name>`.

## Forms and Immutable Record Updates

```fate
form shape
  mark tag, name kind
  case circle
    link radius, like float
  case rectangle
    link width, like float
    link height, like float

form user
  mark hide
  mark sole
  link name, like text
  link role, like text, fall 'member'
  link age, like number, need false
  task greet
    take self
    like text

    back 'hi, {self.name}'
```

- `link` declares named fields constructed with `make <form>` over stacked `bind <field>, <value>` lines (shorthand `bind field` when the local shares the field name). `slot` declares positional fields (`make point, 3, 4`).
- Construct union variants by case name (`make circle` + `bind radius, 2.0`), never by parent form name.
- Returning a constructed record puts `make <form>` indented beneath `back`, then `bind` lines indented beneath `make <form>`.
- Immutable record update copies omitted fields via `base <source>` (Perceus promotes uniquely owned last-use updates to in-place reuse):

```fate
firm updated
  make user
    base current
    bind role, 'admin'
```

- Structural equality (`is-same`, `is-equal`) is the default on all forms across all backends. Add `mark shared` to opt a form into identity equality and aliased field writes (`save obj.field, val`).
- `mark hide` restricts constructing a form to its declaring file (plus package `test/` files) while keeping type names, field reads, and `sift` public.

## Tasks Generics Masks and Effects

```fate
mask scorer
  task score
    take self
    like number

form player
  link points, like number
  wear scorer
    task score
      take self
      like number

      back self.points

task double-score
  suit item, need scorer
  take entry, like item
  like number

  back multiply(score(entry), 2)
```

- `task <name>` declares optional `mark` modifiers (`async`, `private`, `pure`, `roam`, `unsafe`, `deprecated`, `worker`), generic parameters via `suit <param>` (with optional `need <mask>`), inputs via `take <name>, like <type>` (optional `fall <default>` or trailing `mark rest` on `like list` for variadics called with `rest xs`), ambient effects via `need <effect-mask>`, return type via standalone `like <type>`, contracts (`lead`, `land`, `hold halt`, `fall`), and `back <value>`.
- Use positional `f(a, b)` for 1 or 2 obvious arguments and stacked `bind <param>, <value>` lines for 3+ arguments or ambiguous flags. Bare `f` is the task value, while `f()` invokes zero arguments.
- Calling a `mark async` Fate task awaits automatically without `wait`. Higher-order task types accepting async callbacks declare `mark async` inside `like task`. Only unmarked host promises require `wait`. Spawn concurrently with `tick f(x)`.

## Control Flow Pattern Matching and `draw`

- **Single branch:** `case <bool-expr>` with indented body.
- **Multi-branch:** `fork` with `case <bool-expr>` arms and optional `miss` (required in value position under `back`, `firm`, `flex`, `save`).
- **Exhaustive matching (`sift`):** supports nested constructors (`case some(okay(value))`), inline guards (`test <cond>`), comma alternatives (`case 200, 201, 204`), `case or p1, p2`, inclusive literal ranges (`case band 400, 499`), and `miss`. Bind variant fields with `take <field>` or `take <field>, name <alias>`.
- **Early propagation (`draw`):** `firm x, draw expr` unwraps `result` (`okay` / early-return `error`) or `maybe` (`some` / early-return `none`). An optional indented `miss` block (with optional `take problem`) intercepts failure and must diverge (`back`, `halt`, `turn next`).
- **Loops (`walk`):** `walk items` (`take item`, optional `take index`), `walk size` (`take index`, `bind base, 0`, `bind head, count`, optional `bind step`, `hook next`), and `walk case, <cond>` (with optional `hold <inv>` and `fall <measure>`). `turn next` continues and `halt` breaks (label outer loops with `name outer` and jump via `halt, name outer` or `turn next, name outer`).

## Ownership and Borrows

- `mark sole` enforces affine single-use ownership across all backends and omits `Clone` in Rust.
- Spending an outer `mark sole` binding inside a `walk` loop is refused. Spending once in each branch of `fork`/`sift` is permitted.
- Closures capturing a `mark sole` binding become one-shot closures.
- Borrow `mark sole` handles safely without copying via `@fate/base/loan` (`loan`, `loan-mutable`, `reborrow`, `downgrade-loan`).

## Modules and Declarative DSLs

- **Modules:** `load @fate/base/list` with indented `find list` and `find get, name fetch-item` (never `as`). Re-export with `bear ./sub` or `bear <symbol>`.
- **Tests:** `test '<phrase>'` with `want <bool-expr>`, `want snapshot, <text>`, `skip '<reason>'`, sampled property tests (`take x, like number`), and corpus walks (`take f, like text` + `walk tree-files('...')`).
- **Templates:** `tree <name>` + `take` holes (`like name|number|text|boolean`) + `hook fuse` (`{hole}`, `site <slot>`), expanded at CST time with `fuse <name>, ...` (`beam <slot>`).
- **Grammars and serializers:** single-grammar multi-mode `mine`/`mint` (`mark stream`, `mark emit`, `mark seek`, `want`) and streaming `lace <name>` (`mark layout`, `mark bytes`).
- **CLI and Web:** `hook <verb>` + `slot` + `take` for CLIs, `hook /path` + `view` + `host` + `knit` + `mold` + `look` for SSR web and native UI, and `tool` + `command` for zero-shell subprocesses.
