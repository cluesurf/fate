import MicroKernel.Levels
import MicroKernel.Syntax
import MicroKernel.Reduction
import MicroKernel.Typing
import MicroKernel.Preservation
import MicroKernel.Model
import MicroKernel.Checker
import MicroKernel.ClosureLinearity
import MicroKernel.FailClosedFuel
import MicroKernel.NumericLifting
import MicroKernel.AxiomAudit

/-!
# Fate Micro-Kernel Mechanized Metatheory (Lean 4)

Scope:
- Top-level library aggregator importing the complete standalone zero-Mathlib
  Lean 4 formalization of Fate's 8-primitive micro-kernel and prover guards:
  1. `MicroKernel.Levels`: universe algebra and `bellman_ford_sound`.
  2. `MicroKernel.Syntax`: closed 8-primitive de Bruijn AST, QTT quantities,
     and Autosubst parallel substitution algebra.
  3. `MicroKernel.Reduction`: one-step/multi-step reduction, Takahashi complete
     development, `church_rosser`, and type-former injectivity.
  4. `MicroKernel.Typing`: QTT semiring laws, syntactic usage counter,
     declarative `HasType`, and syntax-directed inversion lemmas.
  5. `MicroKernel.Preservation`: weakening, parallel `substitution`, context
     conversion, `validity`, and syntactic `preservation`.
  6. `MicroKernel.Model`: explicit Lean semantic carriers, erased `QStep`/`QConv`
     confluence, universe-stratified binary PER model across all `ω` levels,
     `typing_sound`, `logical_consistency`, and `no_closed_bit0_eq_bit1`.
  7. `MicroKernel.Checker`: executable fuel-bounded typechecker (`whnf`, `defeq`,
     `inferExpr`, `checkExpr`, `checkDecl`, `checkDecls`) and constructive
     `checker_sound` / `checkDecl_sound`.
  8. `MicroKernel.ClosureLinearity`: QTT closure-capture linearity soundness
     (`PS-1`), saturated `{0, 1, 2}` nesting overflow immunity, and
     eta-conversion multiplicity equality (`PS-3`).
  9. `MicroKernel.FailClosedFuel`: zero-fuel fail-closed invariants (`S010`)
     and `whnfCache`/`defeqCache` purity (never caching partial reductions).
  10. `MicroKernel.NumericLifting`: overflow-guarded `i64` and IEEE-754
      exact-integer `ℤ` lifting soundness (`PS-4`), excluding division/modulo
      by zero, `i64Min / -1`, `i64Min % -1`, fractional division, and ULP
      absorption.
  11. `MicroKernel.AxiomAudit`: end-to-end rejection corollaries, non-vacuity
      witnesses, and `#print axioms` audit across all headline theorems.

Does not prove:
- Impredicative `Sort 0` (`Prop`) over all `ω` universes simultaneously (see
  `MicroKernel.Typing` and `MicroKernel.Model`).
- Completeness of the fuel-bounded executable checker (`MicroKernel.Checker`).
-/
