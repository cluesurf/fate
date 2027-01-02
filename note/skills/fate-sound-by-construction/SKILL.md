---
name: fate-sound-by-construction
description: Apply proven-sound-from-day-one engineering and structural soundness laws (S001 through S020) when building Fate modules, compiler passes, grammars, codecs, security wrappers, and runtimes. Covers the right-rung rigor matrix, frozen micro-kernel firewall, exhaustive AST walks, fail-closed limits, complete secret zeroization, exact wide-integer domains, and paired negative-control exploit tests.
---

# Fate Sound by Construction

Establish soundness while writing the code and keep it locked in permanently as features evolve. Never bolt shadow proofs onto finished modules after the fact, and never perform proof theater where lighter verification is the right tool.

## 1. Pick the Exact Rung First

Classify every module before writing code and meet its mandatory day-one bar:

| Artifact Class | Mandatory Day-One Soundness Bar | Skip (Avoid Theater) |
| --- | --- | --- |
| Pure stdlib, math, bounds, codecs, indexing, bit/byte math | In-place `lead`, `land`, `fall`, `hold` on real `task`/`form` + relational `rule`/`show` for round-trip/algebraic laws + paired negative-control test (`fate prove --strict`) | State-space model checking |
| Security, crypto wrappers, capability firewalls, path confinement | In-place `lead`/`land`/`hold halt` (error-path cleanup) + strict capability boundaries + negative-control bypass tests + wrap audited platform crypto | Hand-rolled production crypto |
| Grammars and serializers (`mine`/`mint`, `lace`) | Declarative `mine`/`mint` + `lace` + zero left recursion / `O(n)` check + chunk-split streaming parity (`chunk_size = 1` vs full) + `parse(lace(ast)) == okay(ast)` bijection test | Interactive theorem proving for trivial glue |
| Compiler passes, typechecker, proof kernel, IR optimizers, emitters | In-place invariants + exhaustive AST `sift` (zero silent wildcard `miss`) + cross-backend differential check + AST/cache bijection parity + paired negative-control exploit test | Shadow files that never import the real pass |
| Async executors, locks, channels, pools, installers, state machines | Finite state-machine verification + interleaving exploration + fault injection + `hold halt` cleanup contracts | Unit tests alone |
| CLI formatting, diagnostic copy, thin UI glue | Strict Fate types, exhaustive `sift`, zero `like dynamic`, golden + snapshot tests | Formal SMT theorem proofs |

## 2. Seven Permanent Structural Soundness Laws

1. **Freeze the Proof Kernel ("Elaborate Big, Check Tiny") (`S008`):**
   New DSLs, macros, tactics, and optimizers never add rules to the trusted proof kernel. Everything elaborates down to the SHA-256-locked 8-primitive micro-kernel (`Sort`, QTT `Pi`, `Sigma`, unit/empty/bool, `W`, `Id`, `Quot`, explicit axiom ledger).
2. **Independent Second-Kernel Cross-Check:**
   Proof bundles (`.tproof-min`) are independently replayed by a zero-dependency Rust verifier (`fate prove --emit-proof` + `fate verify --replay-only`) and optionally cross-checked in Lean 4 (`fate prove --lean`). Never allow heuristic tactics to mark an obligation verified without kernel or exact certificate replay.
3. **Exhaustive AST Walks in Soundness Passes (`S007`, `S009`):**
   Never place a silent wildcard `miss` on statement or expression `sift` matches inside soundness-critical passes (`spending`, `borrow-lifetime`, `effects`, `purity`, `termination`, `substitution`, `seam`, `sandbox`, `axiom-ledger`, `judging`). Whenever an AST node variant or field changes, update traversal, rebuild, rewrite, cache serialization (bumping cache epoch), simplification, and borrow passes in the same change.
4. **Fail-Closed Everywhere (`S010`, `S017`):**
   Every fuel limit, recursion depth guard, `none` inference result, unsupported universe constraint, or unknown declaration kind must refuse cleanly (`false` / `error` / diagnostic). Never cache partial reductions after fuel exhaustion, and never default compiler or proof gates to fail-open waivers.
5. **Permanent Exploit Bank and Paired Negative Controls (`S001`, `S002`, `S011`):**
   Every change to a soundness-critical pass ships with a paired negative-control exploit test verifying the bad input is rejected (covering universe paradoxes, negative inductives, non-termination, spoofed axioms, variance leaks, `mark pure` escapes, affine `mark sole` double-spend, and nested borrow conflicts).
6. **Quarantine `mark unsafe` and Strict Boundaries (`S004`, `S005`, `S012`, `S013`):**
   Reserve `mark unsafe` strictly for guarded exception boundaries or audited FFI shims, never inside proof kernels or `mark pure` tasks. Forbid `like dynamic` inside base/compiler packages, require justification comments on `mark roam`, and reject raw host loads inside `mark pure` files.
7. **Backend Soundness and Clean Output (`S014` through `S019`):**
   - `S014`: No unsound `AssertUnwindSafe` over mutable shared state in Rust output without explicit audit rationale.
   - `S015`: Secret zeroization pairs volatile writes with a sequential-consistency compiler fence in the same cleanup block.
   - `S016`: Preserve exact wide-integer domains (`u64`, `u128`, `i128` never silently cast to signed `i64` or IEEE-754 `number`).
   - `S018`: Zero compiler-brand or double-underscore runtime prefixes (`Fate*`, `fate_*`, `__fate_*`, `__at*`) in emitted Rust, Swift, Kotlin, TypeScript, or WebAssembly code.
   - `S019`: Use typed color constructors (`rgba`, `rgb`, `oklch`, `hex`) from `@fate/display/view/color` in `view`/`display`/`graphics` modules instead of raw CSS color strings.

## 3. Verification Checklist

```sh
fate format --check <files>
fate lint <files>
fate prove --strict
fate prove --lean
fate prove --emit-proof
fate verify --replay-only
fate audit --capabilities --unsafe --format json
fate test
```

When reporting verification results, state exact commands run, separate kernel-proved guarantees from unit tests and differential fuzzing, disclose any remaining trust-ledger items (`mark base`, `mark roam`, native shims), and cite at least one negative-control exploit verified to fail closed.
