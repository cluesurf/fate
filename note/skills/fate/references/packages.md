# Fate Packages Manifests and Host Wrapping

Fate organizes reusable code into packages called **decks** (`deck.fate`). Every package in the unified `@fate/*` monorepo uses one consistent import syntax, lockfile format, and capability model.

## Project Layout

- Place only `deck.fate` at a project root.
- Put source modules in `code/` (`code/boot.fate` as the default entry) and tests in `test/`.
- Optional dialect routing lives in `base/role.fate` (loaded automatically with no manifest entry required).
- Standalone single-file scripts run directly via `fate run ./script.fate` with no `deck.fate`.

## `deck.fate` Manifest

```fate
deck @alice/tools
  head 'Small utilities'
  mark '1.4.2'
  lock 'Apache-2.0'
  site 'https://github.com/alice/tools'
  mind 'Alice Example', base 'alice@example.com'
  boot ./code/boot
  need @fate/code, mark '0.4.x'

  base bob, 'ghcr.io/bobs-place/fate'
  link @alice/format, mark '0.2.x'
  link @bob/parse, mark '^1.2.0'
```

| Field | Purpose | Notes |
| --- | --- | --- |
| `deck <name>` | Package identity (`name` or `@scope/name`) | Publishing requires `@scope/name` unless `--registry` is passed |
| `mark <semver>` | Package version | Updated by `fate bump` and `fate publish` |
| `boot <path>` | Default `fate run` entry module | Defaults to `./code/boot` (`boot` task) |
| `line <dir>` | CLI command folder (`<dir>/base.fate`) | Exposed on `fate install -g` |
| `code <dir>` | Source folder override | Defaults to `./code` |
| `role <path>` | Dialect routing file | Defaults to `base/role.fate`, then `role.fate` |
| `link <pkg>, mark <range>` | Dependency + SemVer range | `@fate/base` ships with the compiler and needs no `link` |
| `need @fate/code, mark <range>` | Pinned Fate toolchain constraint | Managed via `fate use <version>` |
| `base <scope>, <oci-url>` | Route a scope to a custom OCI registry | `base` under `mind` sets author email |
| `host <oci-url>` | Group nested `link` entries under one registry | Multi-dependency custom registries |
| `deck ./sub` | Workspace member directory | Discovered by `fate build`, `fate test`, `fate install` |
| `case work` | Development-only dependency group | Installed only in development and test |

Do not declare `test ./test` in `deck.fate` (`fate test` discovers `test/` automatically and `fate lint` flags redundant manifest fields as `L055`).

## `base/role.fate` and `lock.fate`

`base/role.fate` maps Zsh-style globs (`@` = package root) to dialects top-to-bottom (first match wins):

```fate
role host
  take @/code/data/**/*.fate

role code
  take @/code/**/*.fate
    miss @/code/data/**/*.fate
```

Valid roles are `code` (default), `host` (data files), `view` (sandboxed UI documents), `site` (HTTP route tables), `call` (CLI `hook` commands), `mill` (`mine`/`mint` grammars checked without codegen), and `book` (documentation).

`lock.fate` pins exact resolved versions, SHA-256 digests, and Ed25519 signing keys (`deck.fate` uses `mark '<version>'`, while `lock.fate` uses `code '<version>'`). Commit `lock.fate` to git.

## Imports Resolution and Re-Exports

```fate
load @fate/base/list
  find list
  find get, name fetch-item

load ./model
  find work-item

bear ./model
```

- Alias imported symbols with `, name <alias>`, never `as`.
- `./foo/bar` resolves `bar.fate`, `bar/base.fate`, then `bar/note.fate`. Package paths `@scope/pkg/x` search `<code-root>/x.fate` before the package root.
- `bear ./sub` or `bear <symbol>` re-exports public symbols.
- `mark private` limits a task to its declaring file (and package `test/` files). `mark hide` restricts constructing a form to its declaring file while keeping reads and `sift` public.

## Capability Sandboxes and Host Wrapping

- Audit package capabilities with `fate audit --capabilities --unsafe --format json` and track capability drift across edits with `fate list --json > tmp/before.json` followed by `fate list --diff tmp/before.json --strict`.
- Enforce compile-time sandboxes with `fate check --sandbox <pure|script|plugin|local>` and narrow grants (`--allow stdio`, `--allow clock`, or a `sandbox.fate` policy).
- Bind host modules or audited platform libraries strictly via `bind <alias>, name '<spec>'` (with `mark type` for opaque handles and `mark async` or `find <fn> / mark async` for async calls). Never embed inline host language code in application `.fate` files or duplicate platform-agnostic algorithms inside native runtime shims.
- Wrap audited platform cryptography (`node:crypto`, Web Crypto, `ring`/RustCrypto, Apple `CryptoKit`, JDK `javax.crypto`) rather than hand-rolling cryptographic math.

## Unified `@fate/*` Monorepo Catalog (51 Decks)

Check this catalog before building any library from scratch:

### Compiler Runtime and Verification (18 Decks)

| Deck | Purpose |
| --- | --- |
| `@fate/base` | Standard library: collections, text/runes, bytes/wire, math/decimal, JSON/CSV/TOML, files, HTTP, crypto, concurrency, effects, loans, deterministic test capabilities |
| `@fate/compiler` | Parser, mill, type checker, proof kernel, IR optimizer, and target emitters |
| `@fate/command` | Native CLI, workspace daemon, MCP server, formatter, linter, and build driver |
| `@fate/package` | Package manager, manifests, lockfiles, and signed OCI v2 bundles |
| `@fate/proof` | Proof witnesses, checked refinements, algebraic law checkers, and verifiable contracts |
| `@fate/grammar` | Tree dialects plus compiled text and binary format readers (`json`, `toml`, `csv`, `css`, `html`, `xml`, `http`, `pdf`, `otf`, `gzip`, `zip`, `elf`, `macho`, `lean`, `glsl`, `slang`) |
| `@fate/machine` | Direct assembly and machine-code backend targeting CPU, embedded, and GPU hardware |
| `@fate/audit` | Dependency, capability, and security advisory scanning |
| `@fate/runtime` | Embeddable WebAssembly, bytecode VM, foreign ABI, and plugin runtime |
| `@fate/platform` | Typed handles for host platform APIs |
| `@fate/native` | Native desktop and mobile WebView cask shell (window, bridge, device APIs) |
| `@fate/language-server` | LSP server, incremental diagnostics, proof-goal inspection, and MCP bridge |
| `@fate/data` | Tree-syntax data dialect (`host`) plus JSON, YAML, TOML, CSV, dotenv, and binary `tree/code` codecs |
| `@fate/math` | Linear algebra, transforms, calculus, probability, computational geometry, and hyperbolic spaces |
| `@fate/device` | Async typed hardware device capabilities with injectable test providers |
| `@fate/test` | Corpus runners, CLI self-tests, differential fuzzers, and SMT helpers |
| `@fate/benchmark` | Cross-backend benchmark runner comparing emitted targets against hand-written baselines |
| `@fate/logic` | Stratified terminating Datalog and scoped default-logic reasoning engines |

### Web Cloud and Infrastructure (19 Decks)

| Deck | Purpose |
| --- | --- |
| `@fate/web` | Client routing, SSR loaders, islands, progressive forms, offline sync, and sitemaps |
| `@fate/network` | HTTP server, routing, middleware, cookies, CORS, CSRF, and HTML escaping |
| `@fate/database` | SQL drivers, connection pools, migrations, typed queries, and outbox primitives |
| `@fate/display` | Cross-target DOM, view, terminal, desktop, and mobile display bridges plus typed colors |
| `@fate/graphics` | WebGPU/MetalRT descriptors, shaders, 3D math, and deterministic software rendering |
| `@fate/interface` | Headless accessible UI components, layout, and design-system primitives |
| `@fate/security` | PII/secret redaction, CSP/headers, WAF guard, erasure sweeps, hash-chained audit logs, CycloneDX SBOM, and verified crypto |
| `@fate/secret` | Encrypted secret manifests, keychains, vaults, zero-plaintext injection, and leak guards |
| `@fate/identity` | Authentication, sessions, OAuth/PKCE, authorization policies, and federation |
| `@fate/storage` | Object storage, SigV4 signing, uploads, attachments, and caching |
| `@fate/workspace` | Multi-tenant administration, billing, flags, retention, and isolation laws |
| `@fate/cluster` | Job queues, leases, retries, cron schedules, and durable workflows |
| `@fate/messaging` | Email, SMTP, notifications, realtime presence, and webhooks |
| `@fate/provider` | Thin third-party API connectors for AI inference, cloud, payments, and communications |
| `@fate/container` | OCI Image Spec v1.1 manifest, config, layer, and registry primitives |
| `@fate/call` | Declarative REST resource query, select, filter, cursor pagination, and mutation primitives |
| `@fate/media` | Image buffers and codecs, Open Graph cards, PDF documents, and audio DSP |
| `@fate/telemetry` | Structured metrics, tracing, and unified error reporting |
| `@fate/infrastructure` | Declarative infrastructure stacks, OpenTofu JSON compiler, plan analyzer, and rollbacks |

### Science Simulation and Domain (14 Decks)

| Deck | Purpose |
| --- | --- |
| `@fate/algebra` | Exact arbitrary-precision symbolic algebra and root-lattice verification |
| `@fate/book` | Book, paper, and web typesetting engine with PDF 2.0, LaTeX, and HTML5 MathML emitters |
| `@fate/cinema` | Offline spectral path tracer, optical lens rig, timeline sequencer, and OpenEXR 2.0 writer |
| `@fate/earth` | Geospatial digital twin: WGS84 geodesy, H3 addressing, ephemeris, terrain, and biomes |
| `@fate/farm` | Greenhouse climate, irrigation, crop planning, and homestead operations |
| `@fate/game` | Deterministic fixed-timestep SoA ECS kernel, controllers, and spring camera rig |
| `@fate/intelligence` | Classical ML, tensors, language models, agents, MCP, NLP, vision, and RL |
| `@fate/lean` | Lean 4 source and kernel NDJSON converter, Fate 4.0+ `lace` emitter, and proof certification |
| `@fate/physics` | Coupled multiphysics and multiscale voxel physics engine |
| `@fate/plot` | Adaptive scientific diagrams and vector plots |
| `@fate/robotics` | Deterministic robotics foundation, safety laws, simulation, sensors, and actuators |
| `@fate/sound` | Procedural natural synthesis, 3D spatial audio, room acoustics, and multi-bus mixing |
| `@fate/space` | Parametric architecture and construction CAD/BIM engine |
| `@fate/world` | Procedural worldbuilding, sketch-to-world compiler, tectonics, erosion, climate, and hydrology |
