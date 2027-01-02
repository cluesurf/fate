---
name: fate
description: Write, check, format, lint, prove, test, and ship Fate 4.0+ (.fate) code across TypeScript, Rust, Swift, Kotlin, and WebAssembly. Use for any .fate file, deck.fate manifest, base/role.fate dialect config, mine/mint grammar, lace serializer, hold/rule proof, hook CLI, view/look UI, or Fate MCP and CLI workflows.
---

# Fate

Statically typed, formally verified language in `.fate` indentation-tree syntax (`0.4.6`). One pure `.fate` source compiles to clean, zero-prefix TypeScript, Rust, Swift, Kotlin, and WebAssembly with zero VM overhead.

- **Before coding:** run `fate teach --guide`, `fate inspect <file> --map --json`, and check [Already Exists](#already-exists) before writing any reusable helper. Connect to `https://fate.surf/call` (remote zero-login MCP) or `fate serve mcp` (17 local tools), and run `fate serve daemon` for instant cached checks across parallel agents.
- **No upfront dump:** do not read whole `references/*.md` files up front. Search one section when blocked.
- **Inner loop:** edit -> `fate format` -> `fate lint --fix` -> `fate check <file> --format json` -> `fate test`.
- **Finish:** `fate format --check`, `fate build`, `fate prove`, and `fate audit --capabilities --unsafe --format json`.

## Write This

| Write | Not |
| --- | --- |
| `firm x, 1` (immutable), `flex n, 0` (mutable), `save n, 2` | `const`, `let`, shadowing via `save` |
| `case is-above(x, 0)` (single `if`) | `if (x > 0) {}`, legacy two-word branch heads |
| `fork` / `case cond` / `miss` (multi-branch) | `if` / `else if`, legacy `hold` branch arms |
| `sift val` / `case tag` / `take field` / `miss` | `match x {}`, binding variant fields with `link` |
| `walk xs` / `take x`, `walk case, cond`, `walk size` | `for (x of xs)`, `while (...) {}` |
| `suit t`, `suit t, need scorer` | `head t`, `<T>` |
| `xs.push(v)`, `xs.get(i)`, `xs.length`, `s.trim()`, `m.has(k)` | `push(xs, v)`, `get(xs, i)`, `list-length(xs)`, `trim(s)` |
| `make point` over stacked `bind` lines, `back` over indented `make` | Comma-chained `bind`s, `make(...)`, indented `bind` under `back make` |
| `mold bad-port, like defect` + `halt bad-port` / `bind ...` | `halt 'message'`, `throw` |
| `lead` (pre), `land` (post on `back`), `hold` (inv/goal), `fall` (measure), `rule`, `mark base` | Pre-4.0 contract verbs, `seat`, `base true` |
| `mask cap`, `need cap`, `mark pure`, `mark sole`, `@fate/base/loan` | Ambient global disk/clock/network access |
| Single-grammar `mine`/`mint` (`mark stream`, `mark emit`, `mark seek`, `want`) | Hand-rolled character-loop or regex parsers |
| `lace name` (`mark layout` / `mark bytes`) with `indent` blocks | `parts.push(...)` + `join`, hardcoded leading spaces |
| `view` + `host` + `knit` + `mold` + auto `flex`/`save` + `rgba`/`hex`/`oklch` | `bind class`, manual `make-signal`, raw CSS color strings |
| `bind <alias>, name '<spec>'` (`mark type`, `mark async`) | Legacy `dock load` / `dock type`, inline host `role` code |
| Full English `kebab-case`, `rune`, `is-same`/`is-different`, `role text` blocks | Abbreviations (`cfg`, `pos`, `dir`, `char`), `'a\nb'` blobs |

**First-try rules:**
- **Three tree layout rules:** a space nests one level, a comma closes one level to a sibling (never past the line head or outside parentheses), and 2-space indentation opens children. Literals (`'...'`, `42`) and closed calls `f(a, b)` open no depth level. Always parenthesize nested calls (`add(double(n), 1)`).
- **Strings and imports:** concatenate strings with `'{a}{b}'` interpolation (never `add`). Multi-line text uses `role text` blocks (never `'a\nb'`). Alias imports with `find get, name fetch-item` (never `as`).
- **Bindings and hashes:** `firm` is immutable, `flex` is mutable, and `save` updates an existing `flex` without shadowing. Hash literals use `make hash` with indented `save 'k', v` entries (never `bind`).
- **Constructors and updates:** stack `bind` lines under `make <form>` (use `base <src>` for immutable copy-update). Construct tagged union variants by case name (`make urgent`, never `make priority`).
- **Arguments and calls:** use `f(a, b)` for 1 or 2 obvious arguments and stacked `bind <param>, <value>` for 3+ arguments or flags. Bare `f` is the function value, while `f()` invokes zero arguments.
- **Null-free typing:** Fate has no `null`. Use `@fate/base/maybe` (`some`/`none`), `@fate/base/result` (`okay`/`error`), and `draw expr` (with optional `miss`) for concise propagation. Annotate empty `make none` bindings explicitly (`like maybe <T>`).

## Everyday `@fate/base` Signatures

```text
Built-ins (no load needed):
  add subtract multiply divide modulo is-same is-different is-equal is-unequal
  is-below is-above is-minimum is-maximum and or not (and/or accept 2+ args)
@fate/base/list (form list):
  .length .is-empty .push(v)->number .pop->t .get(i)->t .set(i,v) .copy .clear
  .contains(v)->boolean .join(sep)->text .reverse .concat(o) .slice(a,b) .first/.last->maybe t
  .map(f) .filter(p) .any(p) .all(p) .reduce(f,init) .find(p)->maybe t .unique .sum .product
  free: flatten sort(xs,cmp) sort-by(xs,key) zip enumerate chunk window group-by partition flat-map binary-search
@fate/base/hash (form hash, insertion-ordered) & @fate/base/set (form set):
  hash: .get(k)->maybe v .get-or(k,d)->v .set(k,v) .has(k)->boolean .remove(k)->boolean .length .keys .values .entries .merge(o)
  set:  .insert(v) .has(v) .remove(v) .length .to-list .union .intersect .difference .is-subset | make-set(xs)
@fate/base/maybe & @fate/base/result (use `draw expr` with optional `miss` to unwrap/propagate):
  maybe (case some value, case none): .is-some .is-none .unwrap-or(d) .map(f) .and-then(f) .filter(p)
  result (case okay value, case error value): .is-okay .is-error .to-maybe .unwrap-or(d) .map(f) .map-error(f) .and-then(f)
@fate/base/text (Unicode scalar rune indices, not UTF-16) & @fate/base/text/unicode:
  rune-count rune-at rune-code-at index-of last-index-of split substring contains starts-with ends-with
  trim trim-start trim-end to-lower-case to-upper-case pad-left pad-right replace replace-all
  unicode: to-nfc to-nfd to-nfkc to-nfkd byte-count grapheme-count grapheme-slice to-runes from-runes
@fate/base/bytes & @fate/base/wire & @fate/base/byte-builder:
  bytes: from-text to-text decode-utf8->maybe text to-hex from-hex parse-hex to-base64 from-base64 length concat join-bytes slice to-byte-list from-byte-list
  wire: create-wire-reader/writer read/write-unsigned-{8,16,32} read/write-signed-{16,32,64} read/write-float-64
@fate/base/math, @fate/base/float, @fate/base/decimal, @fate/base/bit:
  math: absolute minimum maximum power sign square-root round round-up round-down clamp greatest-common-divisor least-common-multiple
  float: to-decimal(n)->float to-number(f)->number pi tau euler-number sine cosine tangent natural-logarithm is-finite
  decimal: form big-decimal make-big-decimal(text) decimal-add/subtract/multiply/divide(a,b,scale,mode) decimal-round
@fate/base/json, @fate/base/csv, @fate/base/toml, @fate/base/url, @fate/base/regex:
  json: parse(text)->dynamic format(v)->text get-field field-text field-number field-boolean make-object set-field make-array push-item object-keys
  csv: parse stringify | toml: parse-toml stringify-toml toml-field | url: make-url url-valid href origin
  regex: matches find-match find-matches match-group match-named replace-matches split-at-matches escape-pattern
@fate/base/file (mark async, portable incl. browser OPFS), @fate/base/file/blocking, @fate/base/path:
  file: read write read-bytes write-bytes append remove copy move exists stat (raises absence / failure)
  file/blocking: read exists stat list resolve-real path-kind rename-path write-path read-bytes
  path: join directory file-name file-extension is-absolute normalize-path resolve-path relative-path
@fate/base/console, @fate/base/environment, @fate/base/process/*, @fate/base/time, @fate/base/clock:
  console: log error write write-bytes | environment: directory variable has-variable set-variable variables
  process/run: run(cmd,args,dir?,env?,limit?,group?)->run-result | process/current: read()->process-info exit(code)
  time: now() now-instant() from-epoch-milliseconds(ms) | clock: now-monotonic() sleep(ms) system-clock fixed-clock
@fate/base/network/{http,server,websocket} & @fate/base/cryptography/* & @fate/base/uuid:
  http (async): fetch(url,h?,t?) post(url,body,h?,t?) request(m,url,body,h?,t?) open-exchange read-exchange
  server: serve(port,host?,handler) start stop open-stream send-event end-stream
  cryptography/{digest,hmac,derive,cipher,signature,ed25519,key-agreement,random}: sha256 digest-sha256-text constant-time-equal hmac pbkdf2 hkdf hash-password verify-password encrypt/decrypt(AES-256-GCM) sign/verify(Ed25519) bytes(n) | uuid: version4()
@fate/base/task, @fate/base/channel, @fate/base/concurrency/{channel,scope}, @fate/base/mutex, @fate/base/atomic:
  task: spawn(job)->handle gather(works) wait-all(jobs) | handle: .wait .wait-within(ms) .cancel .alive
  channel: make-channel .send .try-send .receive .receive-maybe .close | scope: make-task-group with-scope
@fate/base/effect, @fate/base/loan, @fate/base/capability/*:
  effect: filesystem-effect clock-effect random-effect http-effect scheduler-effect
  loan: loan loan-mutable reborrow downgrade-loan
  capability/*: memory-fs fixed-clock seeded-random loopback-http fault-disk deterministic-tasks folder http
```

## Already Exists

Before writing any reusable library, check the 51 bundled `@fate/*` decks in the unified monorepo ([references/packages.md](references/packages.md)):

- **Compiler and runtime:** `@fate/base`, `@fate/compiler`, `@fate/command`, `@fate/package`, `@fate/proof`, `@fate/grammar`, `@fate/machine`, `@fate/audit`, `@fate/runtime`, `@fate/platform`, `@fate/native`, `@fate/language-server`, `@fate/data`, `@fate/math`, `@fate/device`, `@fate/test`, `@fate/benchmark`, `@fate/logic`
- **Web and infrastructure:** `@fate/web`, `@fate/network`, `@fate/database`, `@fate/display`, `@fate/graphics`, `@fate/interface`, `@fate/security`, `@fate/secret`, `@fate/identity`, `@fate/storage`, `@fate/workspace`, `@fate/cluster`, `@fate/messaging`, `@fate/provider`, `@fate/container`, `@fate/call`, `@fate/media`, `@fate/telemetry`, `@fate/infrastructure`
- **Science and domain:** `@fate/algebra`, `@fate/book`, `@fate/cinema`, `@fate/earth`, `@fate/farm`, `@fate/game`, `@fate/intelligence`, `@fate/lean`, `@fate/physics`, `@fate/plot`, `@fate/robotics`, `@fate/sound`, `@fate/space`, `@fate/world`

## Project Layout and Manifest

Place only `deck.fate` at a project root (`code/` holds modules, `test/` holds tests, optional `base/role.fate` routes dialects). Standalone scripts run directly via `fate run ./script.fate` with zero manifest.

```fate
deck @alice/tools
  head 'Small utilities'
  mark '0.1.0'
  boot ./code/boot
  link @fate/grammar, mark '0.4.x'
```

- `@fate/base` ships with the compiler and needs no `link`.
- Do not add `test ./test` to `deck.fate` (`fate test` auto-discovers `test/`).
- Pin toolchain versions with `fate use 0.4.6` (writes `need @fate/code` and `lock.fate`).

## Ownership Effects Proofs and Multi-Target Output

- **Ownership (`mark sole` and `@fate/base/loan`):** Fate emits zero-`Rc` safe Rust where values move on last use and Perceus promotes unique `make <form> / base <src>` updates to in-place cell reuse. Mark affine handles `mark sole`, borrow with `loan` / `loan-mutable`, hide constructors with `mark hide`, and opt into identity equality only when needed via `mark shared`.
- **Typed effects (`mask` and `need`):** declare narrow capability masks and require them with `need <mask>` (or `mark pure` for effect-free, non-raising tasks). Swap host I/O for deterministic layers from `@fate/base/capability/*` under `fate test --deterministic`.
- **Security and cryptography:** wrap audited platform libraries via `@fate/base/cryptography/*` (`node:crypto`, Web Crypto, `ring`/RustCrypto, Apple `CryptoKit`, JDK `javax.crypto`) and never hand-roll cryptographic math. Gate untrusted code with `fate check --sandbox <pure|script|plugin|local>` and `fate audit --capabilities --unsafe`.
- **Proofs and Lean 4 (`fate prove`):** Tier 0 checks list bounds, non-zero divisors, fixed-width ranges, and loop/recursion termination automatically. Tier 1 verifies `lead`/`land`/`hold`/`fall`/`hold halt`. Tier 2/3 verify `rule`/`show` theorems via exact arbitrary-precision `big-integer` certificate replay (`cert-tcb.fate`), a SHA-256-locked 8-primitive micro-kernel mirrored by an independent zero-dependency Rust verifier (`--emit-proof`, `fate verify --replay-only`), and optional zero-axiom Lean 4 export (`fate prove --lean`, banning `sorryAx` and `Classical.choice`).
- **Multi-target output:** one `.fate` source emits clean, human-readable, zero-prefix TypeScript (`node`/`browser`/`cloudflare`), Rust (`rust`), Swift (`swift`/`macos`/`ios`), Kotlin (`kotlin`/`android`/`compose`), and WebAssembly (`wasm`/`wat`) with separate imported runtime modules.

## Naming and Formatting

Tasks are verbs (`normalize-ports`), forms are nouns (`work-item`), exceptions are nouns without `-error` (`invalid-port`, `absence`), and every name uses full English `kebab-case` (`rune` not `char`, zero abbreviations). Target emitters map casing automatically (`camelCase` on TS/Swift/Kotlin, `snake_case` on Rust, `PascalCase` for types). Keep code clean with `fate format` and `fate lint --fix`.

## Top Pitfalls

- `mark pure` forbids `halt` raises as well as I/O. Extract pure predicates into `mark pure` helpers and leave raising validators without `mark pure`.
- `add(a, b)` is numeric/mask-only. Concatenate text with `'{a}{b}'`.
- `save x, v` reassigns an existing `flex x` across inner blocks and never shadows. Declare a new `firm`/`flex` name for a local variable.
- Built-in value heads (`text`, `code`, `read`, `make`, `bind`, `link`, `wait`, `hook`, `term`) outrank locals. Reference colliding names with `read <name>`.
- `unknown` is unconditionally strict. Narrow it with `sift` (plus `miss`) or type predicates (`is-text`, `is-number`) before typed use.
- Numeric literals cannot receive methods (`subtract(24, x)`, never `24.subtract(x)`).
- Loop invariants with `fall` measures require explicit lower bounds (`hold is-minimum(index, 0)`).
- Always annotate `make none` (`firm found, like maybe text` over `make none`) so native Rust never infers `Maybe<()>`.
- Full list with Wrong -> Right snippets: [references/traps.md](references/traps.md).

## CLI and 17 MCP Tools

| Workflow | Command |
| --- | --- |
| Create and run | `fate create [name]` / `fate run [entry]` (`-e rust\|node\|swift\|kotlin`) / `fate develop` / `fate interact` |
| Format and lint | `fate format [paths]` (`--check`) / `fate lint --fix [paths]` / `fate fix [paths]` |
| Check and build | `fate check <file> --format json [--fix] [--sandbox <profile>]` / `fate build [--emit <target>] [--units] [--compile]` |
| Test and prove | `fate test [filter] [--case <text>] [--deterministic] [--update] [-e <env>]` / `fate prove [--lean] [--strict] [--emit-proof] [--lock-specs]` |
| Inspect and audit | `fate inspect <file> --map --json` / `fate show diagnostic <id>` / `fate show symbol <name>` / `fate show expanded <file>` / `fate audit --capabilities --unsafe --format json` / `fate list --diff tmp/before.json --strict` |
| Measure and fuzz | `fate benchmark [filter]` / `fate profile <file> [--lines\|--allocations\|--prove\|--assembly]` / `fate fuzz` |
| Packages and tools | `fate add <pkg>` / `fate install` / `fate remove <pkg>` / `fate publish` / `fate upgrade` / `fate use <ver>` / `fate verify` / `fate diagnose` |
| Servers and guides | `fate serve mcp [--bridge] [--setup --write]` / `fate serve language` / `fate serve daemon` / `fate teach [--guide\|--api-reference\|<topic> --print]` / `fate guide traps` |

**MCP 4-step guarded edit loop** (`fate serve mcp` or `https://fate.surf/call`):
1. `fate_context` fetches target declarations, contracts, callees, and SHA-256 slice revision within a token budget.
2. `fate_speculate` tests a candidate edit in memory and reports diagnostic, proof, capability-firewall, and `--lock-specs` deltas without touching disk.
3. `fate_patch` verifies the expected SHA-256 revision and syntax scope, gating disk writes on a passing type check.
4. `fate_prove` verifies tier-0 safety obligations, contracts, theorems, and locked specs.

All 17 local MCP tools: `fate_check`, `fate_test`, `fate_prove`, `fate_inspect`, `fate_diff`, `fate_format`, `fate_fix`, `fate_patch`, `fate_speculate`, `fate_context`, `fate_read_window`, `fate_run`, `fate_port_analyze`, `fate_port_worth_it`, `fate_port_diff`, `fate_port_gate`, `fate_verify_selftest`.

## Install

```sh
curl -fsSL https://fate.surf/install.sh | sh
fate --version
fate diagnose
```

## Where to Read Next

| Need | Read |
| --- | --- |
| Complete Fate 4.0+ syntax and DSL rules | [references/language.md](references/language.md) or [../fate-dsls/SKILL.md](../fate-dsls/SKILL.md) |
| Errors, `mold`/`halt`, `result`/`draw`, diagnostics | [references/errors.md](references/errors.md) |
| High-frequency Wrong -> Right traps | [references/traps.md](references/traps.md) or `fate guide traps` |
| 51 `@fate/*` decks, `deck.fate`, host wrapping | [references/packages.md](references/packages.md) |
| Runnable verified examples | [examples/](examples/) (`hello`, `collections`, `errors-and-effects`, `proofs`, `parser-and-lace`, `cli`) |
| Deep-dive specialist skills | [fate-grammar](../fate-grammar/SKILL.md), [fate-lace](../fate-lace/SKILL.md), [fate-proofs](../fate-proofs/SKILL.md), [fate-pure-code](../fate-pure-code/SKILL.md), [fate-clean-codegen](../fate-clean-codegen/SKILL.md), [fate-sound-by-construction](../fate-sound-by-construction/SKILL.md), [fate-api-design](../fate-api-design/SKILL.md) |
