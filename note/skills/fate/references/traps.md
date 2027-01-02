# High-Frequency Fate Coding Agent Traps

Concrete mistakes agents make when writing `.fate` code, paired with verified Fate 4.0+ replacements. Run `fate guide traps` anytime offline for a short summary.

## 1. Receiver Methods Over Free Functions

```fate
# Wrong
push(items, value)
firm total, list-length(items)
firm cleaned, trim(raw)

# Right
items.push(value)
firm total, items.length
firm cleaned, raw.trim()
```

## 2. Stacked `bind` Under `make` and `back`

Never comma-chain 2+ `bind` clauses on one line (the second `bind` nests inside the first), never write `make(...)`, and never indent `bind` directly beneath inline `back make <form>`.

```fate
# Wrong
back make point, bind x, 1, bind y, 2

# Right
back
  make point
    bind x, 1
    bind y, 2
```

## 3. Text Interpolation Over Numeric `add`

`add` is strictly numeric or operator-mask dispatch. Multi-line text uses `role text` blocks, never `'line1\nline2'`.

```fate
# Wrong
firm greeting, add('hello, ', name)
firm config, 'host=localhost\nport=8080\n'

# Right
firm greeting, 'hello, {name}'

firm config
  role text
    host=localhost
    port=8080
```

## 4. Import Aliasing Uses `name` Not `as`

```fate
# Wrong
load @fate/base/list
  find get as fetch-item

# Right
load @fate/base/list
  find get, name fetch-item
```

## 5. Parenthesize Nested Calls in Value and Condition Positions

A comma closes only one nesting level, so `add double n, 1` parses as `add(double(n, 1))`.

```fate
# Wrong
firm next, add double n, 1
case is-above x, 0
  back true

# Right
firm next, add(double(n), 1)
case is-above(x, 0)
  back true
```

## 6. `firm` vs `flex` and `save` Non-Shadowing

`save` updates an existing `flex` binding across inner blocks and never creates a branch-local variable. Attempting `save` on a `firm` binding is a compile error.

```fate
# Wrong
firm count, 0
save count, 1

# Right
flex count, 0
save count, add(count, 1)
```

## 7. Multi-Argument Generics and `make hash` Entries

Multi-argument generics take comma siblings (`like hash text, number`) or indented `like` children. Hash literals use `save` entries, never `bind`.

```fate
# Wrong
take table, like hash, like text, like number
firm defaults
  make hash
    bind limit, 10

# Right
take table, like hash text, number
firm defaults
  make hash
    save 'limit', 10
```

## 8. Explicit Type on `make none` for Native Rust

An unannotated `make none` cannot infer its inner `T` on native Rust (`Maybe<()>`). Always annotate the binding type.

```fate
# Wrong
flex found, make none

# Right
flex found, like maybe text
  make none
```

## 9. `sift` Variant Fields Use `take`

Match tagged unions exhaustively with `sift` and bind declared field names using `take <field>` or `take <field>, name <alias>`, never `link`.

```fate
# Wrong
sift box
  case full
    link value
    back value

# Right
sift box
  case full
    take value
    back value
  case empty
    back 0
```

## 10. `mark pure` Forbids `halt` Raises

Raising an exception is a tracked effect. Keep pure predicates `mark pure` and leave raising validators without `mark pure`.

```fate
# Wrong
task validate-port, mark pure
  take port, like number
  like number
  halt invalid-port
  back port

# Right
task is-valid-port, mark pure
  take port, like number
  like boolean

  back and(is-minimum(port, 1), is-maximum(port, 65535))

task validate-port
  take port, like number
  like number
  halt invalid-port

  case not(is-valid-port(port))
    halt invalid-port
      bind port

  back port
```

## 11. Built-In Value Heads Outrank Local Names

Value heads (`text`, `code`, `read`, `make`, `bind`, `link`, `wait`, `hook`, `term`) match before locals. Read a colliding local with `read <name>`.

```fate
# Wrong
task bump-code
  take code, like number
  like number

  back add(code, 1)

# Right
task bump-code
  take code, like number
  like number

  firm current, read code
  back add(current, 1)
```

## 12. Task Values vs Zero-Argument Calls

A bare task name `build-default` evaluates to the task value itself. Write `build-default()` to invoke it.

## 13. Numeric Literals Cannot Receive Methods

```fate
# Wrong
firm delta, 24.subtract(hours)

# Right
firm delta, subtract(24, hours)
```

## 14. Dot for Fields and Dynamic Indices (Never Slash)

```fate
# Wrong
back account/name

# Right
back '{account.name}: {labels.{index}}'
```

## 15. Loop Invariants Need Lower Bounds for `fall` Measures

When proving a `walk case` loop with `fall subtract(limit, index)`, include `hold is-minimum(index, 0)` and `hold is-maximum(index, limit)` so the solver knows the measure stays non-negative and strictly decreases.

## 16. Named `bind` Arguments for 3+ Args or Opaque Flags

```fate
# Wrong
firm updated, refill-bucket(4, 10, 10)

# Right
firm updated
  refill-bucket
    bind tokens, 4
    bind added, 10
    bind capacity, 10
```

## 17. Full English Names and `rune`

Spell out every identifier and flag in full English `kebab-case` (`configuration`, `directory`, `position`, `specification`, `rune` instead of `cfg`, `dir`, `pos`, `spec`, `char`). Run `fate lint --fix` to catch abbreviations (`L093`) and structural style issues (`L056` through `L096`) automatically.
