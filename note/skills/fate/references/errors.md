# Fate Error Architecture and Diagnostics

Fate separates expected data absence (`maybe`), stored failure values (`result` + `draw`), typed control-flow exceptions (`mold` + `halt`), and uncatchable program stops (overflow and unguarded bounds traps).

## Choosing the Right Failure Model

| Situation | Use | Why |
| --- | --- | --- |
| Optional lookup or missing value | `maybe` (`@fate/base/maybe`) | Explicit `some`/`none` handled by `sift` or `draw`, zero `null` |
| Value-level failure stored in data or pipelines | `result` (`@fate/base/result`) + `draw` | Explicit `okay`/`error` values without stack unwinding |
| Typed domain or I/O failure across call frames | `mold <name>, like <parent>` + `halt` | Tracked in static raise sets across call graphs and exhaustively matched in `sift` |
| Arithmetic overflow or unguarded OOB trap | Fatal stop (`@fate/base/stop`) | Uncatchable across every backend so corrupted state never continues silently |

## Declaring and Raising Checked Exceptions

Declare custom faults by extending one of the 17 standard exception forms from `@fate/base/exception` (`defect`, `omission`, `excess`, `shortage`, `mismatch`, `exclusion`, `absence`, `conflict`, `refusal`, `anonymity`, `denial`, `overload`, `outage`, `timeout`, `overage`, `failure`, `bundle`). Exception names are plain nouns, never `-error`.

```fate
load @fate/base/exception
  find excess

mold port-excess, like excess
  bind note, 'port out of range'
  bind thing, 'port'

task check-port
  take raw, like number
  like number
  halt port-excess

  case is-above(raw, 65535)
    halt port-excess
      bind limit, 65535
      bind actual, raw

  back raw
```

- Top-level `halt <form>` on a `task` declares a checked raise bound verified across the call graph. Omitting `halt` lets the compiler infer the exact raise set automatically.
- `mark pure` forbids raising exceptions (`halt`) as well as performing I/O. Extract pure boolean checks into `mark pure` helpers and keep throwing validators without `mark pure`.
- Avoid bare `halt 'message'` strings (lint rule `L070`). Define a typed `mold` so callers can match it exhaustively.

## Guarding and Recovering Exceptions

Guard fallible calls inside `fork` + `mark unsafe` paired with `halt take` and `take problem` (note: `fate lint` rule `L095` also recognizes structured `risk` / `hook halt` / `hook end` blocks, while `fork` / `mark unsafe` + `halt take` remains universally accepted across compiler tooling):

```fate
task safe-port
  take raw, like number
  like number

  fork
    mark unsafe
    back check-port(raw)
  halt take
    take problem
    sift problem
      case port-excess
        back problem.link.limit
```

- `sift problem` matches caught exceptions exhaustively by exact form identity (`kind`), with no `like`-chain subtyping.
- Access custom fields on `problem.link.<field>` and standard envelope metadata on `problem.form`, `problem.note`, `problem.code`, `problem.host`, `problem.time`, and `problem.flow` (`.fate` call frames `<task> <file>:<line>`, up to 64 frames).
- Rethrow an exception unchanged with `halt kink` (or `halt kink, problem`).

## Concise `result` and `maybe` Propagation (`draw`)

```fate
load @fate/base/result
  find result

task load-port
  take raw, like text
  like result number, text

  firm parsed, draw parse-port(raw)
  firm checked, draw validate-port(parsed)
    miss
      take problem
      back make error, 'invalid port: {problem}'

  back make okay, checked
```

- `draw expr` unwraps `okay`/`some` or early-returns `error`/`none`.
- An indented `miss` block intercepts failure and must diverge (`back`, `halt`, or `turn next`).
- Parenthesized `draw(...)` always parses as a normal task call.

## Cross-Backend Trap Boundaries

| Operation | TypeScript | Rust | Swift | Kotlin | Catchable? |
| --- | --- | --- | --- | --- | --- |
| Integer overflow (`+`, `-`, `*`, `-x`) | Uncatchable stop past `±(2^53 - 1)` | Checked panic past `i64` | Fatal stop past `Int` | Uncatchable stop past `Long` | Never |
| Integer `divide` truncation | Toward zero | Toward zero | Toward zero | Toward zero | Never fails |
| Unproved div/rem by zero | Catchable `defect` | Native panic | Native trap | Catchable `defect` | TS/Kotlin only (`fate prove` blocks before build) |
| Unproved list OOB read/write | Catchable `defect` | Native panic | Native trap | Catchable `defect` | TS/Kotlin only (`fate prove` blocks before build) |

## Inspecting Diagnostics and Applying Repairs

Every diagnostic carries a stable code, `file:line:col` span, explanation, and confidence-graded `fixes[]`:

```sh
fate show diagnostic <id-or-name>        # explain any compiler error code or lint rule (e.g. L056, unproven)
fate check code/boot.fate --format json  # machine diagnostics with zero-indexed spans and fixes
fate check code/boot.fate --fix          # apply only compiler-verified sure fixes
fate fix code/boot.fate --dry-run        # preview verified repairs across files
```

Use `hole` in any value expression when uncertain of the required type or in-scope bindings. The checker emits `typed-hole` with the expected type and matching local bindings and returning tasks.
