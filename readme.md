<p align='center'>
  <img src='https://github.com/cluesurf/fate/blob/make/view/fate.svg?raw=true' height='120' alt='Fate'>
</p>

<h1 align='center'>Fate</h1>

<p align='center'>
  One indentation-tree language compiling to TypeScript, Rust, Swift, Kotlin, and WebAssembly with progressive proofs and declarative DSLs
</p>

<p align='center'>
  <a href='https://fate.surf'>Overview</a> ·
  <a href='https://fate.surf/guides'>Guides</a> ·
  <a href='https://fate.surf/~explore'>Playground</a> ·
  <a href='https://fate.surf/packages'>Packages</a> ·
  <a href='https://hack.surf/languages/fate'>Benchmarks</a> ·
  <a href='./THREAT_MODEL.md'>Threat Model</a>
</p>

**Fate** is a self-hosted, statically typed language built on one indentation-tree syntax (`.fate`) that compiles to idiomatic TypeScript, Rust, Swift, Kotlin, and WebAssembly with no custom virtual machine or rendering engine. It pairs progressive build-time formal verification and automatic boundary guards with zero-overhead typed effects and declarative parser, serializer, CLI, and UI DSLs.

## Install

Install the standalone native `fate` binary with zero Node.js required (SHA-256 and Ed25519 verified against the `@fate` signing keys before execution):

```sh
curl -fsSL https://fate.surf/load | sh
```

On macOS with Homebrew:

```sh
brew install --cask cluesurf/tool/fate
```

| platform | install |
| --- | --- |
| Windows PowerShell | `irm https://fate.surf/load.ps1 \| iex` |
| Debian or Ubuntu | signed `apt` repository at `https://fate.surf/apt/fate.list` |
| Fedora or RHEL | signed `dnf` repository at `https://fate.surf/rpm/fate.repo` |

Create, run, and verify your first project in under a minute:

```sh
fate create hello
cd hello
fate run
fate prove
```

Single `.fate` scripts also run directly with `fate run ./script.fate` without creating a `deck.fate` manifest. macOS binaries carry Apple Developer ID signatures and notarization, and all platforms verify the signed OCI manifest before install (see [THREAT_MODEL.md](./THREAT_MODEL.md)).

## One codebase across four targets

Shipping domain logic across web, server, iOS, and Android usually means maintaining four diverging implementations. One Fate module defines algebraic data types (`form`), generics (`suit`), exhaustive matching (`sift`), typed `result` errors, and static capability effects (`mask` and `need`), then compiles directly to readable TypeScript, Rust, Swift, and Kotlin:

```fate
load @fate/base/effect
  find clock-effect

load @fate/base/result
  find result

form price-plan
  case flat
    link cents, like number
  case metered
    link units, like number
    link rate-cents, like number

form receipt
  suit payload

  link issued-at, like number
  link total-cents, like number
  link detail, like payload

task compute-total
  take plan, like price-plan
  like result number, text

  sift plan
    case flat
      take cents

      case is-below(cents, 1)
        back
          make error
            bind value, 'flat charge must exceed zero'

      back
        make okay
          bind value, cents

    case metered
      take units
      take rate-cents

      firm total, multiply(units, rate-cents)

      case is-below(total, 1)
        back
          make error
            bind value, 'metered charge must exceed zero'

      back
        make okay
          bind value, total

task issue-receipt
  suit clock-kind, need clock-effect
  suit payload

  need clock

  take clock, like clock-kind
  take plan, like price-plan
  take detail, like payload
  like result receipt(payload), text

  sift compute-total(plan)
    case error
      take message

      back
        make error
          bind value, message

    case okay
      take total-cents

      firm issued-at, clock.now-epoch-milliseconds()

      back
        make okay
          bind value
            make receipt
              bind issued-at
              bind total-cents
              bind detail
```

Emit each target directly with `fate build --emit <node|rust|swift|kotlin> billing.fate` (or inspect all four live in [Explore](https://fate.surf/~explore)).

TypeScript emits a discriminated union, generic interface, and checked integer arithmetic:

```ts
export type PricePlan =
  | { form: "flat"; cents: number }
  | { form: "metered"; units: number; rateCents: number }

export interface Receipt<Payload = any> {
  issuedAt: number
  totalCents: number
  detail: Payload
}
```

Rust emits native value enums, checked `i64` arithmetic, and statically monomorphized effect parameters with zero trait-object vtables:

```rust
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum PricePlan {
    Flat { cents: i64 },
    Metered { units: i64, rate_cents: i64 }
}

fn issue_receipt<
    ClockKind: Clone + 'static + ClockEffect,
    Payload: Clone + 'static
>(clock: ClockKind, plan: &PricePlan, detail: Payload) -> TermResult<Receipt<Payload>, String> {
    match compute_total(plan).clone() {
        TermResult::Error { value: message } => TermResult::Error { value: message },
        TermResult::Okay { value: total_cents } => {
            let issued_at = clock.now_epoch_milliseconds();
            TermResult::Okay { value: Receipt { issued_at, total_cents, detail } }
        }
    }
}
```

Swift emits native `enum` and `switch` built by `swiftc`, and Kotlin emits `sealed class` and `when` built by `kotlinc`. Every target halts uncatchably on signed integer overflow instead of wrapping silently, and tests swap live OS effects for deterministic in-memory layers (`memory-fs`, `fixed-clock`, `seeded-random`, `loopback-http`, `fault-disk`) under `fate test --deterministic`.

## Progressive verification with automatic boundary guards

Start with normal typed code and add `lead` preconditions, `land` postconditions, `hold` loop invariants, and `fall` termination measures only where safety matters. `fate prove` checks list bounds, non-zero divisors, fixed-width integer ranges, termination, and contracts before the program runs:

```fate
load @fate/base/list
  find list

task allocate-share
  take total, like number
  take count, like number
  lead is-above(count, 0)
  like number

  back divide(total, count)

task last-reading
  take readings, like list number
  lead is-present(readings)
  like number

  firm last-index, subtract(readings.length, 1)
  back readings.{last-index}

task double-steps
  take steps, like number
  lead is-minimum(steps, 0)
  lead is-maximum(steps, 1000000)
  land is-same(back, add(steps, steps))
  like number

  flex index, 0
  flex total, 0

  walk case, is-below(index, steps)
    hold is-minimum(index, 0)
    hold is-maximum(index, steps)
    hold is-same(total, add(index, index))
    fall subtract(steps, index)

    save index, add(index, 1)
    save total, add(total, 2)

  back total

task quarter-share
  take total, like number
  like number

  back allocate-share(total, 4)
```

Running `fate prove` discharges every division, bounds check, loop invariant, termination measure, and postcondition statically:

```text
✓ prove Every obligation is proven
✓ prove Holds · 2/2 obligations proven · 0 in the baseline
```

Internal callers whose arguments satisfy the contract statically (like `quarter-share` calling `allocate-share(total, 4)`) compile straight to the unchecked verified body with zero runtime check overhead. Public exports with executable `lead` preconditions automatically keep a fail-closed runtime guard at TypeScript, Rust, C ABI, Swift, Kotlin, and WebAssembly entry boundaries so untrusted external callers can never bypass a proof precondition.

## Declarative parser and streaming renderer

Instead of hand-writing character loops and string-concatenation writers across every target, Fate builds declarative `mine` grammars and `lace` streaming serializers directly into the language.

Define a grammar and its paired renderer once in a grammar file (`settings.grammar.fate`), validate it with `fate grammar check settings.grammar.fate`, and generate standalone multi-target SDKs with `fate grammar generate`:

```fate
mine setting-line
  mine form
    form setting-name
  mine char, text '='
  mine form
    form setting-value

mine setting-name
  mine form
    form letter-rune
  mine list
    mine form
      form letter-rune

mine setting-value
  mine form
    form digit-rune
  mine list
    mine form
      form digit-rune

mine letter-rune
  mine range
    bind base, text 'a'
    bind head, text 'z'

mine digit-rune
  mine range
    bind base, text '0'
    bind head, text '9'

lace render-setting-line
  take name, like text
  take value, like text

  '{name}={value}'
  line
```

Inside regular `.fate` modules, `lace` compiles directly into zero-copy streaming writers (`std::fmt::Write` in Rust and streaming sinks in TypeScript, Swift, and Kotlin) alongside a convenience string-returning wrapper:

```fate
load @fate/base/list
  find list

form setting-entry
  link name, like text
  link value, like text

lace render-setting
  take entry, like setting-entry

  '{entry.name}={entry.value}'
  line

lace render-settings
  take entries, like list setting-entry

  walk entries
    take entry

    lace
      render-setting(entry)

task format-settings
  take entries, like list setting-entry
  like text

  back render-settings(entries)
```

One `mine`/`mint` grammar also compiles into bounded-memory streaming parsers (`mark stream` and `mark emit`) and offset-skipping selective extractors (`want` and `mark seek`), while `lace` supports Wadler-Lindig pretty-printing (`mark layout`) and streaming binary codecs (`mark bytes`). See [note/parsers.md](./note/parsers.md).

## Reading Fate syntax

Every `.fate` file parses into one tree using three layout rules:

- A space nests the next word under the word before it.
- A comma closes one level so the next item becomes a sibling (literals and closed calls `f(a, b)` open no depth level).
- Two-space indentation makes an indented line a child of the line above it.

Arithmetic and comparisons are ordinary calls (`add(a, b)`, `is-above(a, 10)`) with no operator precedence tables. Text uses `'...'` with `{expression}` interpolation, multi-line strings use indented `text` blocks, and `#` starts a comment.

| concept | Fate 4.0+ spelling | example |
| --- | --- | --- |
| function and return | `task`, `take`, `like`, `back` | `task double` / `take value, like number` / `back add(value, value)` |
| bindings and mutation | `firm`, `flex`, `save` | `firm limit, 10` / `flex total, 0` / `save total, 1` |
| record or tagged union | `form` with `link` or `case` | `form user` / `link name, like text` |
| construct and match | `make`, `bind`, `base`, `sift` (`take`) | `sift plan` / `case flat` / `take cents` |
| branching | `case` (single), `fork` / `case` / `miss` | `case is-above(count, 0)` |
| loops | `walk`, `walk size`, `walk case` | `walk items` / `take item` |
| errors and propagation | `result`, `draw`, `mold`, `halt` | `firm total, draw compute-total(plan)` |
| generics and effects | `suit`, `mask`, `wear`, `need` | `suit clock-kind, need clock-effect` |
| ownership and visibility | `mark sole`, `mark hide`, `mark private` | `mark sole` |
| contracts and theorems | `lead`, `land`, `hold`, `fall`, `rule`, `show` | `lead is-above(count, 0)` |
| grammars and writers | `mine`, `mint`, `lace` | `lace render-setting` |
| compile-time templates | `tree`, `fuse` | `fuse integer-field, version, 4` |
| tests | `test`, `want`, `want snapshot` | `want is-same(actual, expected)` |

See [Syntax](https://fate.surf/guides/language/syntax) and [note/syntax.md](./note/syntax.md) for the complete grammar specification.

## Capabilities and built-in DSLs

All language surfaces share one indentation parser, formatter, linter, type checker, and compiler pipeline:

| surface | constructs | role |
| --- | --- | --- |
| `code` | `task`, `form`, `suit`, `mask`, `need`, `sift`, `draw`, `mark sole`, `mark async` | statically typed application and library code across TypeScript, Rust, Swift, Kotlin, and WebAssembly |
| `mine` / `mint` | `mine`, `mint`, `mark stream`, `mark emit`, `mark seek`, `want` | single-grammar multi-mode parsers for full ASTs, bounded streaming, and selective offset skipping |
| `lace` | `lace`, `mark layout`, `mark bytes`, `line`, `join`, `into` | zero-copy streaming text formatters, code emitters, and binary container serializers |
| `hold` / `show` | `lead`, `land`, `hold`, `fall`, `rule`, `show`, `mark ghost` | build-time bounds, divisor, width, termination, contract, and theorem verification with Lean 4 export |
| `view` / `look` | `view`, `host`, `look` | declarative UI components, sandboxed markup, and typed stylesheets for web SSR and native shells |
| `hook` | `hook`, `slot`, `take`, `fall` | declarative CLI subcommands, flags, help output, and typed HTTP route trees |
| `test` | `test`, `want`, `want snapshot` | unit tests, snapshots, property checks, deterministic simulation (`--deterministic`), and differential fuzzing |

## How Fate differs

| comparison | difference in Fate |
| --- | --- |
| Flutter, Dart, and React Native | Compiles to readable TypeScript, Rust, Swift, and Kotlin and drives each platform's own compiler and native controls with no VM or custom rendering engine. |
| Kotlin Multiplatform and Haxe | Pairs four native production targets with build-time formal proofs, affine ownership (`mark sole`), static typed effects, and declarative parser and serializer DSLs. |
| Lean, Rocq, and Dafny | Embeds a small frozen proof kernel, exact arbitrary-precision certificate replay, and optional Lean 4 dual-checking inside a language built to ship everyday web, server, CLI, and mobile software. |
| Writing Rust, TypeScript, Swift, and Kotlin directly | If you target a single platform and want raw direct access to its ecosystem idioms, use that language directly. Fate fits projects maintaining shared typed models, verified invariants, custom grammars, and multiple native targets from one source. |

## Verification trust model

Following the LCF design used by Lean and Rocq, Fate keeps proof search outside the trusted computing base so a bug in a solver or tactic can never forge a false proof. Search procedures (linear arithmetic, Omega splits, polynomial ring and Horner normalization, sum-of-squares, Sturm, and CAD) emit certificates that replay independently in exact arbitrary-precision `big-integer` arithmetic inside an isolated certificate checker (`deck/compiler/code/check/cert-tcb.fate`) with zero floating-point rounding.

- Pure kernel proofs and canonical `.beam` bundles (`deck.proof.beam`) are dual-checked by a small SHA-256-sealed micro-kernel (`deck/proof/code/kernel/`, pinned by `kernel.lock.fate`) and an independent zero-dependency Rust verifier (`deck/verify-rust/`).
- Optional Lean 4 export (`fate prove --lean`) re-checks pure kernel claims and discharged theorems in Lean 4 and fails closed on `sorryAx`, `Classical.choice`, `propext`, or custom axioms.
- Public exports carrying executable `lead` preconditions enforce those preconditions automatically at runtime across TypeScript, Rust, C ABI, Swift, Kotlin, and WebAssembly while verified internal calls stay zero-cost.
- `fate run --sandbox` and MCP execution fail closed through macOS Seatbelt (`sandbox-exec`), Linux Bubblewrap (`bwrap`), or Wasmtime WASI when confinement is required.
- Parser, elaborator, emitters, host compilers (`tsc`, `rustc`, `swiftc`, `kotlinc`), foreign `bind` shims, `mark base` axioms, and wrapped native cryptography libraries (`rustls`, `RustCrypto`, `node:crypto`, Apple `CryptoKit`) remain in the trusted computing base.

Full scope, mechanized Lean 4 metatheory coverage, and explicit non-claims live in [THREAT_MODEL.md](./THREAT_MODEL.md) and [SECURITY.md](./SECURITY.md).

## Performance and build architecture

Every `.fate` file passes through one five-stage compiler pipeline:

```text
.fate source
    ↓
@fate/compiler: parse -> mill -> resolve -> check -> emit
    ├─→ TypeScript     Node, browsers, Cloudflare Workers
    ├─→ Rust           macOS, Linux, Windows, native CLIs, WebAssembly
    ├─→ Swift          macOS AppKit, iOS UIKit
    ├─→ Kotlin         Android, Jetpack Compose, JVM
    └─→ Experimental   @fate/machine (Mach-O, ELF64, PE32+), direct Wasm/LLVM IR, WGSL/GLSL, HVM
```

The native Rust backend compiles with container unboxing, Perceus reference-count reuse for in-place updates on uniquely owned records, scoped bump arenas, static zero-vtable effect monomorphization, content-hashed incremental caching, and direct `rustc` `.rlib` builds with no custom virtual machine overhead.

Bare-metal multi-target runtime benchmarks are tracked transparently at [hack.surf/languages/fate](https://hack.surf/languages/fate). Rather than quoting static table numbers here, every suite under [`mark/`](./mark/readme.md) runs locally on your own machine with interleaved ABAB rounds, warmup discard, SHA-256 output parity checks, and self-verifying JSON receipts documented alongside honest tradeoffs in [BENCHMARKS.md](./BENCHMARKS.md).

## Everyday workflow and tooling

Standard CLI commands (all pinned directly to the compiler verb table):

```sh
fate create <name>                   # scaffold a new project
fate run [file]                      # build and run natively (standalone or project)
fate build --emit <target> <file>    # emit TypeScript, Rust, Swift, Kotlin, or Wasm
fate check [file] --format json      # type-check with structured diagnostics and --fix
fate prove [file]                    # verify bounds, divisors, termination, and contracts
fate test                            # run tests (add --deterministic for in-memory layers)
fate format --check                  # verify canonical formatting
fate lint --fix                      # check and auto-fix surface lint rules
fate grammar check <file>            # validate declarative mine and lace grammars
fate interact                        # open the interactive REPL
fate serve mcp                       # run the stdio MCP server for coding agents
fate teach --guide                   # print the offline syntax and CLI reference
```

For coding agents, `fate serve mcp` exposes a guarded edit cycle (`fate_context`, `fate_speculate`, `fate_patch`, and `fate_prove`) backed by structured JSON diagnostics, `--lock-specs` immutable specification files, and offline embedded guides (`fate teach --print` and `fate guide traps`). See [SKILL.md](./SKILL.md).

For editors, install [Fate for VS Code](https://marketplace.visualstudio.com/items?itemName=cluesurf.fate-code) (`code --install-extension cluesurf.fate-code`) for live diagnostics, hover types, interactive holes, go-to-definition, and the `Fate: Show Proof` panel driven by `@fate/language-server`.

## Self-hosting and building from source

The compiler, CLI, package manager, language server, proof kernel, and standard library are written in `.fate` up to thin platform shims and compile themselves into a standalone native Rust binary (`host/native/fate`) with byte-for-byte self-hosting fixpoint verification. All compiler, standard library, infrastructure, and domain packages live under `deck/` in the `@fate/*` namespace, with runnable reference applications under [`case/`](./case/readme.md) and specifications under [`note/`](./note/readme.md).

Building from a source checkout requires Node.js 22+, `pnpm`, and Rust (`rustup` and `cargo`), plus any target toolchains (`swiftc`, `kotlinc`, Android SDK, or Lean 4) you plan to exercise:

| task | command |
| --- | --- |
| install workspace dependencies | `pnpm install:all` |
| fetch verified stage0 and check fixpoint | `pnpm fate:boot` |
| rebuild CLI bundles (`host/line.js`) | `pnpm make:cli` |
| build standalone native binary (`host/native/fate`) | `pnpm make:native` |
| run the test suite | `pnpm fate:test` |
| verify TS and Rust byte-for-byte fixpoint | `pnpm fate:fixpoint` |
| verify self-hosting floor | `pnpm fate:floor` |

See [CONTRIBUTING.md](./CONTRIBUTING.md) for development conventions and pull request guidelines.

## Documentation

| resource | covers |
| --- | --- |
| [fate.surf/guides](https://fate.surf/guides) | installation, tour, language, types, proofs, tests, standard library, apps, parsers, packages, CLI |
| [fate.surf/~explore](https://fate.surf/~explore) | live browser playground compiling `.fate` to TypeScript, Rust, Swift, and Kotlin |
| [hack.surf/languages/fate](https://hack.surf/languages/fate) | language profile, feature examples, and transparent multi-target benchmarks |
| [THREAT_MODEL.md](./THREAT_MODEL.md) | three-tier verification boundary, Lean 4 metatheory scope, and trusted computing base |
| [SECURITY.md](./SECURITY.md) | vulnerability disclosure, supported releases, and supply-chain verification |
| [BENCHMARKS.md](./BENCHMARKS.md) | reproducible ABAB benchmark methodology, honest tradeoffs, and raw JSON receipt tooling |
| [SKILL.md](./SKILL.md) | concise Fate 4.0+ authoring and MCP quick reference |
| [case/](./case/readme.md) | complete runnable reference apps, verified services, kernels, and graphics showcases |
| [note/](./note/readme.md) | complete syntax, type, proof, parser, interop, security, and CLI specifications |

## License

Copyright 2018-2026 Lance Pollard / [ClueSurf](https://clue.surf)

Licensed under the Apache License, Version 2.0 (the "License"). You may not use this file except in compliance with the License. You may obtain a copy of the License at

    http://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software distributed under the License is distributed on an "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied. See the License for the specific language governing permissions and limitations under the License.

## ClueSurf

Made by [ClueSurf](https://clue.surf), meditating on the universe.
