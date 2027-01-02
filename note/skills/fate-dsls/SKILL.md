---
name: fate-dsls
description: Canonical syntax guide for every Fate 4.0+ DSL including base statements, test/want, single-grammar multi-mode mine/mint mills, lace text and binary serializers, hold/rule/show verification, tree/fuse templates, view/look UI and stylesheets, tool/command subprocesses, hook CLIs, deck.fate manifests, and base/role.fate. Use whenever authoring or reviewing any Fate DSL file.
---

# Fate 4.0+ DSL Reference

Always use Fate's built-in declarative DSLs instead of hand-rolled dispatch loops, ad-hoc parsers, or string concatenation emitters. Every snippet below matches the Fate 4.0+ (`0.4.6`) grammar, formatter, and surface linter.

## Modern Fate 4.0+ Replacement Table

| Never Write | Always Write |
| --- | --- |
| Legacy two-word conditional branch heads or `hold` arms | `case <cond>` (single `if`) or `fork` / `case <cond>` / `miss` |
| Legacy two-word condition loop heads | `walk case, <cond>` |
| `case <variant>` / `link <field>` inside `sift` | `case <variant>` / `take <field>` (or `take <field>, name <alias>`) |
| `want` with legacy two-word assertion heads | `want is-same(a, b)` or `want not(is-same(a, b))` |
| Free wrappers `push(xs, v)`, `get(xs, i)`, `list-length(xs)`, `trim(s)` | Receiver methods `xs.push(v)`, `xs.get(i)`, `xs.length`, `s.trim()` |
| Comma-chained `bind`s or `make(...)` or `bind` under `back make` | `back` -> indented `make <form>` -> stacked sibling `bind` lines |
| Bare string `halt 'message'` | `mold my-fault, like defect` + `halt my-fault` / `bind ...` |
| Pre-4.0 contract verbs (`have` pre, `must`, `down`, `seat`, `base true`) | `lead`, `land`, `fall`, `hold`, `take`, `mark base`, `simplify`/`ring`/`linear`/`decide` |
| Separate hand-coded stream or text parser | One `mine.fate` + `mint.fate` compiled to `full`, `stream` (`mark stream`/`mark emit`), and `select` (`want`/`mark seek`) |
| `parts.push(...)` + `parts.join('\n')` emitter loops | Declarative `lace <name>` (`mark layout` / `mark bytes`) |
| Legacy `dock load` / `dock type` or inline host `role` code | `bind <alias>, name '<spec>'` (`mark type`, `mark async`) |
| `bind class, '...'`, manual `make-signal`, raw CSS color strings in `view` | `knit <preset>`, automatic `flex`/`save` reactivity, direct nested `bind`, typed `rgba`/`hex`/`oklch` colors |
| Abbreviations (`cfg`, `dir`, `pos`, `spec`, `char`) or `'a\nb'` strings | Full English `kebab-case`, `rune`, indented `role text` blocks, `#` comments |

## Canonical Templates

### 1. Base Syntax and Checked Faults

```fate
load @fate/base/exception
  find defect

mold invalid-port, like defect
  bind note, 'port must be between 1 and 65535'
  link port, like number

task normalize-ports
  take ports, like list number
  like list number

  flex out, like list number
    make list

  walk ports
    take port

    case or(is-below(port, 1), is-above(port, 65535))
      halt invalid-port
        bind port

    out.push(port)

  back out
```

### 2. Test DSL (`test` and `want`)

```fate
test 'normalizes valid port list'
  firm ports
    make list
      80
      443

  firm normalized, normalize-ports(ports)

  want
    and
      is-same(normalized.length, 2)
      is-same(normalized.get(0), 80)
      is-different(normalized.get(1), 80)

test 'matches rendered snapshot'
  want snapshot, lace render-page(sample-document())
```

### 3. Single-Grammar Multi-Mode Mill (`mine` and `mint`)

```fate
# mine.fate: one grammar compiles to full, stream, and selective (`want`) modes
mine log-stream
  mark stream
  mine list
    mine log-entry
      mark emit

mine log-entry
  mine timestamp
    send timestamp
  mine ' '
  mine payload
    mark seek
    send payload

# mint.fate: maps matched slots into typed forms
mint log-entry, like log-record
  case timestamp
    save timestamp
  case payload
    save payload
  make log-record
    bind timestamp, timestamp
    bind payload, payload
```

### 4. Streaming Serialization (`lace`)

```fate
lace gzip-header, mark bytes
  take modified-time, like number
  take flags, like number

  u8 0x1f
  u8 0x8b
  u8 8
  u8 flags
  u32-le modified-time
  u8 0
  u8 255
```

### 5. Proofs and Contracts (`lead`, `land`, `hold`, `fall`, `rule`, `show`)

```fate
task drain-counter
  take initial, like number
  like number
  lead is-minimum(initial, 0)
  land is-same(back, 0)

  flex remaining, initial

  walk case, is-above(remaining, 0)
    hold is-minimum(remaining, 0)
    fall remaining

    save remaining, subtract(remaining, 1)

  back remaining

rule cancel-order-idempotent
  take current, like order-state
  hold is-same(cancel-order(cancel-order(current)), cancel-order(current))
  show
    fold current
```

### 6. Compile-Time Templates (`tree` and `fuse`)

```fate
tree integer-field
  take field-name, like name
  take byte-width, like number
  take byte-order, like name
    fall big

  hook fuse
    mine int
      bind width, code {byte-width}
      bind order, term {byte-order}
      bind sign, term unsigned
      send {field-name}

mine header-table
  fuse integer-field, version, 4
  fuse integer-field, table-count, 2
```

### 7. UI Components and Stylesheets (`view`, `host`, `knit`, `mold`, `look`)

```fate
bear page

mold badge-pill, like block-bundle
  bind padding
    bind top, 4px
    bind right, 10px
    bind bottom, 4px
    bind left, 10px
  bind background, hex 'f4f4f5'

view page
  take title, like text

  flex expanded, false

  host block
    knit column
    bind gap, 16px

    host flow
      knit badge-pill
      '{title}'

    host button
      bind hint
        bind role, 'button'
        bind name, 'Toggle details'
      hook click
        save expanded, not(expanded)
      'Details'

# code/style/look.fate
host paper, tint hex, 'f8f7f4'
  case dark, tint hex, '111113'

look card
  have display, flex
  have padding, 16px
  case hover
    have opacity, 0.95
```

### 8. Subprocesses and Declarative CLIs (`tool` and `hook`)

```fate
# Zero-shell subprocess
firm backup, wait tool
  command
    pg_dump
    --host localhost
    --port {port}
    {database-name}
  bind timeout, 120s

# Declarative CLI (`hook` / `slot` / `take`)
# Greet a user
hook greet
  # Target name
  slot target
    like text
    need true

  # Uppercase output
  take loud
    code 'l'
    like boolean
    fall false

  task execute-greet
```

## Verification Workflow

Run `fate format <files>`, `fate lint --fix <files>`, `fate format --check <files>`, `fate check <file>`, `fate prove`, and `fate test` before finishing edits.
