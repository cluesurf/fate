---
name: fate
description: Compiler-aligned quick reference for authoring, checking, formatting, linting, proving, testing, and refactoring Fate 4.0+ (.fate) code (0.4.6), linking the full skill pack under note/skills/.
---

# Fate 4.0+ Agent Skill Reference

Concise, compiler-aligned quick reference for authoring, verifying, proving, and refactoring `.fate` code (`0.4.6`). For the complete flagship skill with `@fate/base` signatures, 51-deck catalog, references, verified examples, and specialist sub-skills, see [note/skills/readme.md](./note/skills/readme.md) and [note/skills/fate/SKILL.md](./note/skills/fate/SKILL.md).

## Instant Agent Setup and Offline Guides

Connect through zero-login hosted MCP (`https://fate.surf/call`), local stdio compiler MCP (`fate serve mcp`, 17 tools, `--bridge` for the stateful language-server bridge, `--setup --write` to update `.mcp.json`), or the resident incremental daemon (`fate serve daemon`) for parallel agents:

```sh
fate guide traps                    # high-signal pitfalls and Fate 4.0+ traps checklist
fate inspect <file> --map --json    # signatures, dependencies, effects, callers, outline
fate teach --print                  # complete single-file authoring spec
fate teach <topic> --print          # focused slice: traps, syntax, proofs, dsl, stdlib, mcp, cli
fate teach --guide                  # compact syntax and CLI guide (<= 2,500 UTF-8 bytes)
fate teach --api-reference          # compact @fate/base API guide (<= 5,120 UTF-8 bytes)
fate show expanded <file>           # expanded tree, fuse, and lace definitions
fate show diagnostic <id>           # explain error code, name, or lint rule
fate serve mcp --setup --write      # register fate serve mcp in .mcp.json
fate serve daemon                   # keep warm in-memory syntax and module graph
```

## Write This vs Not This

Never emit pre-4.0 syntax or JavaScript/Rust idioms:

| Concept | Write this | Not this |
| --- | --- | --- |
| Single `if` | `case is-above(x, 0)` | `if (x > 0) {}`, legacy two-word branch heads |
| Multi-branch `if` / `else` | `fork` / `case cond` / `miss` | `if` / `else if`, legacy `hook` or `hold` branch arms |
| While loop | `walk case, is-below(i, n)` | `while (...) {}`, legacy two-word condition loop heads |
| List loop | `walk items` / `take item` | `for (x of xs)`, verbose `walk list` / `hook next` |
| Pattern match | `sift val` / `case tag` / `take field` | `match x {}`, binding variant fields with `link` |
| Bindings | `firm x, 1` (immutable), `flex n, 0` (mutable), `save n, 2` | `const`, `let`, shadowing via `save` |
| Generics | `suit t`, `suit t, need scorer` | `head t`, `<T>` |
| Receiver methods | `xs.push(v)`, `xs.get(i)`, `xs.length`, `s.trim()` | `push(xs, v)`, `get(xs, i)`, `list-length(xs)` |
| Constructors | `make point` over stacked `bind` lines | Comma-chained `bind`s or `make(...)` |
| Return record | `back` -> indented `make point` -> indented `bind` | `back make point` + indented `bind` |
| Multi-arg calls | Stacked `bind p, v` for 3+ args or ambiguous flags | Positional stacks of booleans or magic numbers |
| Test assertions | `want is-same(a, b)`, `want not(flag)`, `want snapshot, s` | `assert(...)`, legacy two-word `want` forms |
| Checked errors | `mold bad-port, like defect` + `halt bad-port` / `bind ...` | `halt 'message'`, `throw` |
| Contracts and proofs | `lead` (pre), `land` (post), `hold` (inv/goal), `fall` (measure), `mark base` (axiom), `take` | Pre-4.0 contract names, `seat`, `base true` |
| Effects | `mask my-effect`, `need my-effect`, `mark pure` | Ambient global disk, clock, or network access |
| Grammars and writers | Single-grammar `mine`/`mint` (`mark stream`, `mark emit`, `mark seek`, `want`) and `lace` | Hand-rolled character loops or string-join emitters |
| UI and styling | `view` + `host` + `knit` + `mold` + auto `flex`/`save` + typed `rgba`/`hex`/`oklch` | `bind class`, manual `make-signal`, raw CSS color strings |
| Host FFI | `bind <alias>, name '<spec>'` (`mark type`, `mark async`) | Legacy `dock load` / `dock type`, inline multi-line host code |
| Multi-line strings and docs | Indented `role text` blocks and `#` comments | `'a\nb'` escaped blobs or `note '...'` doc lines |
| Identifiers and layout | Full English `kebab-case`, `rune` (not `char`), blank line after multi-line blocks | Abbreviations (`cfg`, `pos`, `dir`, `char`) |

## Tree Layout and Base Patterns

Three layout rules parse every `.fate` file: a space nests one level, a comma closes one level to a sibling (never past the line head or outside parens), and 2-space indentation opens children. Literals (`'...'`, `42`) and closed calls `f(a, b)` open no depth level.

```fate
load @fate/base/exception
  find defect

mold invalid-port, like defect
  bind note, 'port out of range (1..65535)'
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

test 'normalizes valid ports'
  firm normalized
    normalize-ports
      make list
        80
        443

  want is-same(normalized.length, 2)
  want is-same(normalized.get(0), 80)
```

Key syntax reminders:
- Concatenate text with `'{a}{b}'` interpolation, never `add(a, b)`.
- Import aliases use `, name <alias>`, never `as`.
- Hash literals use `make hash` with indented `save <key>, <value>` entries, never `bind`.
- `deck.fate` is the only top-level `.fate` file in a project. Standalone scripts run directly via `fate run ./script.fate`.
- `unknown` is unconditionally strict and requires narrowing via `sift` or type predicates before flowing into typed code.
- `mark pure` forbids raising exceptions (`halt`) as well as I/O.
- `mark sole` enforces affine single-use ownership across values, one-shot closures, `@fate/base/loan` borrows, and ownership-propagating containers (`list`, `maybe`, `pair`, `result`, `hash` values).

## Typed Effects Proofs and DSLs

- **Typed effects:** declare effect masks with `mask`, require them with `need <mask>`, and inject deterministic test layers from `@fate/base/capability/*` (`memory-fs`, `fixed-clock`, `seeded-random`, `loopback-http`, `fault-disk`, `deterministic-tasks`).
- **Proofs:** `lead` (precondition), `land` (postcondition on `back`), `hold` (loop invariant or theorem goal), `fall` (decreasing measure), `hold halt` (exceptional postcondition), `rule <name>` (`take`, `lead`, `hold`, `mark base`, `show`). Run `fate prove` (add `--lean` for Lean 4 dual check, `--emit-proof` / `fate verify --replay-only` for replayable certificates, `--lock-specs` to freeze immutable spec files).
- **DSLs:** `test`/`want` (tests), `mine`/`mint` (single-grammar multi-mode full/stream/select parsers), `lace` (`mark layout` text and `mark bytes` binary streaming writers), `tree`/`fuse` (compile-time templates), `view`/`host`/`knit`/`mold`/`look` (UI and stylesheets), `hook`/`slot`/`take` (CLIs and HTTP routes), `tool`/`command` (zero-shell subprocesses).

## Hosted and Local MCP (`https://fate.surf/call` and `fate serve mcp`)

Use hosted zero-login MCP at `https://fate.surf/call` or start the in-process JSON-RPC 2.0 stdio MCP server with `fate serve mcp` (`--bridge` for the stateful language-server MCP bridge). Use the four-step guarded edit loop:

1. `fate_context`: fetch target declaration, signatures, contracts, and SHA-256 slice hash within a token budget.
2. `fate_speculate`: preview a candidate edit in memory and inspect diagnostic, proof, capability-firewall, and `--lock-specs` deltas without rewriting files.
3. `fate_patch`: verify expected SHA-256 hash and syntax scope, gating disk writes on a passing type check.
4. `fate_prove`: verify bounds, divisors, termination, contracts, and `--lock-specs` invariants.

All 17 local MCP tools: `fate_check`, `fate_test`, `fate_prove`, `fate_inspect`, `fate_diff`, `fate_format`, `fate_fix`, `fate_patch`, `fate_speculate`, `fate_context`, `fate_read_window`, `fate_run`, `fate_port_analyze`, `fate_port_worth_it`, `fate_port_diff`, `fate_port_gate`, `fate_verify_selftest`.

## Canonical CLI Verbs

Pinned 1-to-1 to `deck/command/code/line/base.fate`:

- **Build:** `create`, `run`, `replay`, `develop`, `stop`, `serve`, `interact`, `build`, `bundle`, `package`, `release`, `bind`, `clean`
- **Verify:** `check`, `fix`, `status`, `format`, `lint`, `refactor`, `test`, `prove`, `fuzz`, `synthesize`, `port`
- **Measure:** `benchmark`, `profile`, `trace`, `debug`
- **Packages:** `install`, `add`, `remove`, `link`, `unlink`, `audit`, `publish`, `login`, `logout`, `bump`, `trust`, `untrust`, `ping`
- **Inspect:** `inspect`, `list`, `compare`, `document`, `convert`, `show`
- **Toolchain:** `upgrade`, `rollback`, `use`, `default`, `fetch`, `pin`, `unpin`, `prune`, `verify`, `search`, `teach`, `remember`, `recall`, `forget`
- **Workspace:** `wrap`, `zone`, `set`, `get`, `pull`, `push`, `load`, `complete`, `host`, `grammar`, `work`, `contract`, `diagnose`, `help`

## Unified `@fate/*` Monorepo (51 Decks)

All compiler, standard library, infrastructure, and domain packages live under `deck/` in one unified `@fate/*` namespace:

- **Compiler and runtime:** `@fate/base`, `@fate/compiler`, `@fate/command`, `@fate/package`, `@fate/proof`, `@fate/grammar`, `@fate/machine`, `@fate/audit`, `@fate/runtime`, `@fate/platform`, `@fate/native`, `@fate/language-server`, `@fate/data`, `@fate/math`, `@fate/device`, `@fate/test`, `@fate/benchmark`, `@fate/logic`
- **Platform and infrastructure:** `@fate/web`, `@fate/network`, `@fate/database`, `@fate/display`, `@fate/graphics`, `@fate/interface`, `@fate/security`, `@fate/secret`, `@fate/identity`, `@fate/storage`, `@fate/workspace`, `@fate/cluster`, `@fate/messaging`, `@fate/provider`, `@fate/container`, `@fate/call`, `@fate/media`, `@fate/telemetry`, `@fate/infrastructure`
- **Domain and research:** `@fate/algebra`, `@fate/book`, `@fate/cinema`, `@fate/earth`, `@fate/farm`, `@fate/game`, `@fate/intelligence`, `@fate/lean`, `@fate/physics`, `@fate/plot`, `@fate/robotics`, `@fate/sound`, `@fate/space`, `@fate/world`

## Skill Pack and Verification Checklist

Read specialist skills in [note/skills/](./note/skills/readme.md):
- Flagship: [note/skills/fate/SKILL.md](./note/skills/fate/SKILL.md) (plus `references/{language,errors,traps,packages}.md` and 6 verified `examples/*.fate`)
- Sub-skills: [fate-dsls](./note/skills/fate-dsls/SKILL.md), [fate-grammar](./note/skills/fate-grammar/SKILL.md), [fate-lace](./note/skills/fate-lace/SKILL.md), [fate-proofs](./note/skills/fate-proofs/SKILL.md), [fate-pure-code](./note/skills/fate-pure-code/SKILL.md), [fate-clean-codegen](./note/skills/fate-clean-codegen/SKILL.md), [fate-sound-by-construction](./note/skills/fate-sound-by-construction/SKILL.md), [fate-api-design](./note/skills/fate-api-design/SKILL.md)

```sh
fate format <files>
fate lint --fix <files>
fate format --check <files>
fate check <file> --format json
fate prove
fate test
fate audit --capabilities --unsafe --format json
fate list --diff tmp/before.json --strict
```

Full specs: [note/readme.md](./note/readme.md), [THREAT_MODEL.md](./THREAT_MODEL.md), [SECURITY.md](./SECURITY.md).
