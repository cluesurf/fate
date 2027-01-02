---
name: fate-proofs
description: Write and verify Fate build-time contracts (lead, land, hold, fall, hold halt), algebraic and inductive rule/show theorems, exact arbitrary-precision certificate replay, hold.json baselines, laws.fate reports, and zero-axiom Lean 4 export via fate prove --lean. Use whenever proving safety properties, loop termination, bounds elimination, or mathematical invariants in Fate.
---

# Fate Proofs and Build-Time Verification

Fate verifies safety invariants and mathematical laws ahead of time across four tiers and erases every contract and proof term before target codegen (zero runtime overhead).

## The Four Verification Tiers

| Tier | Constructs | Checked by `fate build` | Checked by `fate prove` |
| --- | --- | --- | --- |
| Tier 0 | List `index` bounds, non-zero `zero` divisors, loop/recursion `ends`, default-ON `width` ranges | Summarized only | Hard gate (exits 1 unless proven or listed in `hold.json`) |
| Tier 1 | `lead` preconditions, `land` postconditions (on `back`), `hold` loop invariants, `fall` measures, `hold halt` | Hard build error | Hard gate (never baselineable) |
| Tier 2 | `rule` theorems (`take`, `lead`, `sole`, `hold`, `show`, `fold`, `cite`) | Hard build error | Hard gate (never baselineable) |
| Tier 3 | Pure dependent kernel claims (`rule` + proof term or `task`), `mark open` | Hard build error (`mark open` warns, fails `--strict`) | Hard gate (`mark open` always fails), `--lean` cross-checks in Lean 4 |

## Writing Contracts That Prove First Try

```fate
task safe-divide
  take numerator, like number
  take denominator, like number
  like number
  lead is-above(denominator, 0)

  back divide(numerator, denominator)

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
```

Key contract rules:
- **Accessor lifting:** an unannotated single-expression `task` (`back xs.0`) with zero `lead` lines lifts its parameter-only tier-0 bounds obligations to every call site. Adding any `lead` disables lifting and verifies the body against its declared `lead` boundary.
- **Loop invariants are never guessed:** for every `walk case` loop, supply explicit `hold` bounds (especially lower bounds like `hold is-minimum(index, 0)` and `hold is-maximum(index, limit)`) alongside `fall <measure>` so the solver knows the measure stays non-negative and strictly decreases.
- **Positive divisor bounds:** write `lead is-above(denominator, 0)` (or `lead is-unequal(denominator, 0)`) to discharge tier-0 `zero` obligations cleanly.
- **Exceptional postconditions:** write `hold halt, <cond>` to prove cleanup or state invariants hold on every `halt` path.
- **Intentional servers and event loops:** mark non-terminating main loops `mark roam` with a comment explaining why (`fate prove` lists all `mark roam` tasks in its `trust` audit).

## Theorems and Proof Steps (`rule` and `show`)

```fate
form order-state
  case draft
  case open
  case settled
  case canceled

task cancel-order
  take current, like order-state
  like order-state

  sift current
    case draft
      back make canceled
    case open
      back make canceled
    case settled
      back make settled
    case canceled
      back make canceled

rule cancel-order-idempotent
  take current, like order-state
  hold is-same(cancel-order(cancel-order(current)), cancel-order(current))
  show
    fold current

rule double-equals-self-sum
  take value, like integer
  hold is-same(multiply(value, 2), add(value, value))
```

When automatic solvers (linear refutation, Omega cuts, ring normalizer, congruence closure, finite truth tables, SOS, Sturm, CAD) cannot close a `hold` goal directly, add explicit steps under `show`:

| Step | Action |
| --- | --- |
| `simplify` | Reduce and unfold `mark simp` / `mark ext` rules |
| `ring` | Polynomial ring identity check replayed in exact `big-integer` arithmetic |
| `linear` | Linear integer/rational refutation (Farkas, cutting planes, Omega splits) |
| `decide` | Finite boolean/decidable case check |
| `fold <var>` | Structural or numeric induction (`case <ctor>`, `ih`, nested `cite`) |
| `sift <var>` | Exhaustive case split over a form's variants |
| `cite <rule>` / `turn <rule>` | Apply or rewrite left-to-right / right-to-left |
| `link` | Calculational chain over `cite` steps (`mark mono` lemmas) |
| `lead <name>, <claim>` | Prove an inline local lemma |
| `find <witness>` / `draw <name>` | Supply or unpack an existential witness (`sole`) |
| `seek` | Bounded equality lemma search + compute |
| `back <term>` | Explicit dependent proof term |

Avoid vacuous contracts (`land true`, `lead false`, trivial `land is-same(x, x)`), never leave `mark open` placeholders in shipped code, and never add unreviewed `mark base` axioms.

## Verification Commands and Independent Checkers

```sh
fate prove                           # verify tier 0-3 obligations (exits 1 on any failure)
fate prove --strict                  # fail on any axiom or warning
fate prove --lean                    # export claims + show theorems to Lean 4 and verify zero sorryAx/Classical.choice
fate prove --emit-proof              # emit canonical .tproof-min bundle for independent Rust Checker B
fate verify --replay-only            # replay emitted proof bundle independently
fate prove --lock-specs lock.json    # fail if any agent edit weakens or removes a locked contract or rule
fate prove --write                   # baseline legacy tier-0 obligations into hold.json (never waives Tier 1-3)
fate prove --report                  # verify project-level laws.fate invariants
fate prove --cross                   # verify emission across TypeScript, Rust, Swift, and Kotlin
```

## Exact Trust Boundary

Every `fate prove` run prints three audit blocks (`prove`, `trust`, `certify`):
- **Certificate replay (`cert-tcb.fate`):** every linear, Omega, ring, Horner, SOS, Sturm, and CAD certificate is independently replayed in exact arbitrary-precision `big-integer` arithmetic with zero IEEE-754 rounding.
- **Frozen micro-kernel + Rust Checker B:** kernel terms check through a SHA-256-locked 8-primitive micro-kernel mirrored by an independent zero-dependency Rust verifier.
- **Lean 4 axiom audit (`--lean`):** `#print axioms` rejects `sorryAx`, `Classical.choice`, `propext`, and custom axioms (`Quot.sound` is allowed only when the module explicitly uses `Quot`, and always logged).
- **Runtime FFI note:** contracts vanish before codegen, so validate untrusted FFI or `dynamic` values explicitly at system boundaries.
