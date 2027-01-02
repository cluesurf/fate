# Fate Repository Rules (`CLAUDE.md`)

Read `AGENTS.md` for full Fate 4.0+ authoring syntax, packages, and build commands. The invariants below are permanent, non-negotiable, and fail closed across every commit and PR.

## Permanent Soundness Laws (`S001`–`S020`)

Every edit to compiler, proof, runtime, security, or command code MUST pass all 20 static soundness laws and the live pure-Fate soundness gate (`fate run task/gate/soundness.fate -- soundness`):

- **`S001`–`S003` (Real Contracts Only):** Zero vacuous contracts (`land true`, `lead false`, `land is-equal(x, x)`), zero `mark open` holes, zero unannotated `mark base` axioms (`# axiom-allow: <reason>`), and zero legacy `must`/`down` contract heads (use `lead`/`land`/`fall`).
- **`S004`–`S006` (Strict Boundaries):** Zero unjustified `mark roam` (`# roam-reason: <reason>`), zero `like dynamic` in core packages (`compiler`, `machine`, `proof`, `audit`, `package`, `runtime`, `math`), and zero detached shadow proofs under `self-verify/`.
- **`S007` (AST/Cache Bijection):** Any change to `deck/compiler/code/compile/node/base.fate` MUST update `compile/cache/store.fate` and `compile/node/rebuild.fate` in the same PR.
- **`S008` (Frozen Proof Kernel):** `case/micro-kernel/code/kernel.lock.fate`, `deck/compiler/kernel.lock.fate`, `deck/proof/code/kernel/kernel.lock.fate`, and `test/formal/micro-kernel/theorems.lock.fate` are SHA-256 sealed. Elaborate new features down into the frozen micro-kernel rather than expanding it; any kernel edit requires `# kernel-audit: <reason>`, paired exploit tests, and deliberate resealing.
- **`S009` (Exhaustive AST Walks):** Zero wildcard `miss` on AST statement/expression `sift` inside soundness-critical passes (unless justified with `# miss-safe: <reason>`).
- **`S010` (Fail-Closed Limits & Declarations):** Fuel, step, and recursion-depth guards MUST fail closed (never `back true` / `make okay`). Never emit unverified `theorem-declaration` or `definition-declaration` with `value-id: none` and `axiom-bitmask: 0`.
- **`S011` + `S020` (Paired Negative-Control Exploit Rule):** Every edit to ANY registered soundness-critical file (`check/*`, `check/traits.fate`, `compile/view/lower.fate`, `compile/rust/{executor,c-abi,forms,unbox,emit-functions,emit-expressions,emit-loops}.fate`, `compile/typescript/{names,emit-expressions,emit-functions}.fate`, `compile/proof-elide.fate`, `compile/boundary-lead.fate`, `compile/backend/lending.fate`, `ir/pass-cert.fate`, `ir/facts/guards.fate`, `deck/base/code/confined-directory.fate`, `work/hold/{prove-flags,prove-gate,oracle-gate}.fate`, `work/serve/mcp/tools.fate`, and all proof kernels) MUST include a paired negative-control exploit test under `test/check/` or `case/micro-kernel/test/`.
- **`S012`–`S013` (Purity & Unsafe Quarantine):** Zero `mark unsafe` inside `deck/proof/` or inside `mark pure` tasks. Zero raw `bind ..., name 'global:...'` or `native/` host calls inside `mark pure` files or tasks.
- **`S014` (No Unsound `AssertUnwindSafe`):** Never wrap mutable shared state in `std::panic::AssertUnwindSafe` inside Rust codegen or runtime without an explicit `# unwind-safe-audit: <reason>` (or `// unwind-safe-audit: <reason>`).
- **`S015` (Complete Secret Zeroization):** Every `write_volatile` secret wipe in Rust codegen or native runtime MUST be paired with `compiler_fence(Ordering::SeqCst)` in the same function/drop block.
- **`S016` (Exact Integer Domain Preservation):** Never map or cast `u64`, `u128`, or `i128` to `i64` in Rust codegen or IEEE-754 `number` in TypeScript codegen. Preserve exact Rust widths (`u64`/`u128`/`i128`) and TypeScript `bigint`.
- **`S017` (Fail-Closed Compiler & Proof Gate Defaults):** `deck/compiler/code/ir/pass-cert.fate` MUST default IR and memory-plan verification to `true` (never opt-in `TERM_VERIFY_IR`). `deck/command/code/work/hold/prove-flags.fate` and `prove-gate.fate` MUST refuse waived `hold.json` obligations by default (never exit 0 silently on waivers).

## Permanent Clean-Emit Rule (`S018`)

Generated code across **Rust, Swift, Kotlin, TypeScript, and WebAssembly** MUST read like clean, idiomatic hand-written target code:

- **ZERO brand prefixes** in emitted code or runtime helpers: NEVER emit `Fate*`, `fate_*`, `fate[A-Z]*`, `FATE_*`, `Term*`, `term_*`, `term[A-Z]*`, or `TERM_*` (for example NEVER `FateException`, `FateShared`, `FateMap`, `FateLongs`, `FateText`, `FateStop`, `fate_ring`, `fateAdd`, `fateReadPast`, `TermShared`, or `term_runtime`).
- **ZERO double-underscore runtime prefixes** in emitted code: NEVER emit `__fate_*`, `__Fate*`, `__FATE_*`, `__TERM_*`, `__term_*`, or `__at` / `__at0`.
- Use plain, idiomatic target names (`Exception`, `Raised`, `Shared`, `Weak`, `Finally`, `Unwind`, `readPast`, `ring`) placed inside a clean `mod runtime` (or module namespace) when isolation is needed.

## Permanent Typed Colors Rule (`S019`)

In `.fate` files under `view/`, `deck/display/`, and `deck/graphics/` (outside CSS/HTML parser/serializer tests):

- **NEVER write raw CSS color string literals** such as `'rgba(255, 244, 214, 0.20)'`, `'rgb(0, 0, 0)'`, `'hsl(210, 50%, 50%)'`, or `'oklch(0.7, 0.15, 240)'`.
- **ALWAYS construct typed colors** with `rgba`, `rgb`, `oklch`, or `hex` from `@fate/display/view/color`.

## Verification Gates

- Live pure-Fate lock-in gate: `fate run task/gate/soundness.fate -- soundness`
- Self-hosting and test gates: `pnpm fate:test`, `pnpm fate:floor`, `pnpm fate:fixpoint`, `pnpm fate:self-contained`
