import MicroKernel.Levels
import MicroKernel.Reduction
import MicroKernel.Preservation
import MicroKernel.Model
import MicroKernel.Checker
import MicroKernel.ClosureLinearity
import MicroKernel.FailClosedFuel
import MicroKernel.NumericLifting
import MicroKernel.CoreDesugaring
import MicroKernel.EffectMonomorphization
import MicroKernel.BorrowLifetime
import MicroKernel.QTTErasure

/-!
# End-to-End Soundness Corollaries and Axiom Audit

Scope:
- Connects the constructive executable typechecker (`MicroKernel.Checker`) to
  the semantic PER consistency model (`MicroKernel.Model`) to prove end-to-end
  corollaries (`checker_rejects_empty`, `checkDecl_rejects_empty`,
  `checker_rejects_bit0_eq_bit1`).
- Provides concrete non-vacuity computable witnesses for `bellmanFordAcyclic`
  (both satisfiable and cyclic negative control) and `checkDecl`.
- Audits the exact Lean 4 axiom footprint of every headline theorem via
  `#print axioms`, verifying zero `sorryAx` and only standard Lean axioms
  (`propext`, `Quot.sound`, `Classical.choice`, or zero axioms for the
  constructive theorems).

Does not prove:
- Trust in the Lean 4 kernel itself or hardware execution of the host compiler.
-/

namespace MicroKernel

/-! ## End-to-End Checker + Model Soundness Corollaries -/

/-- No closed expression accepted by `checkExpr` can ever inhabit `.empty`. -/
theorem checker_rejects_empty (fuel : Nat) (t : Expr) :
    checkExpr fuel [] t .empty ≠ .ok () := by
  intro h
  exact logical_consistency t (checker_sound h)

/-- No closed declaration with type `.empty` is ever accepted by `checkDecl`. -/
theorem checkDecl_rejects_empty (fuel : Nat) (d : Decl) (hty : d.ty = .empty) :
    checkDecl fuel d ≠ .ok () := by
  intro h
  have ht := checkDecl_sound h
  rw [hty] at ht
  exact logical_consistency d.body ht

/-- No closed proof accepted by `checkExpr` can ever equate `bit0` and `bit1`. -/
theorem checker_rejects_bit0_eq_bit1 (fuel : Nat) (p : Expr) :
    checkExpr fuel [] p (.id .bit .bit0 .bit1) ≠ .ok () := by
  intro h
  exact no_closed_bit0_eq_bit1 p (checker_sound h)

/-! ## Non-Vacuity Computable Witnesses -/

/-- Concrete satisfiable universe constraint: `a + 1 ≤ b`. -/
def sampleAcyclicConstraints : List LevelConstraint :=
  [ { fromLevel := "a", toLevel := "b", weight := 1 } ]

theorem sampleAcyclic_accepted : bellmanFordAcyclic sampleAcyclicConstraints = true := by
  decide

/-- Paired negative control: cyclic universe constraint `a + 1 ≤ a`. -/
def sampleCyclicConstraints : List LevelConstraint :=
  [ { fromLevel := "a", toLevel := "a", weight := 1 } ]

theorem sampleCyclic_rejected : bellmanFordAcyclic sampleCyclicConstraints = false := by
  decide

/-- Concrete closed declaration accepted by `checkDecl`. -/
def polyIdDecl : Decl :=
  { kind := .definition, name := "id", ty := polyIdType, body := polyIdExpr }

theorem polyIdDecl_accepted : checkDecl 30 polyIdDecl = .ok () := rfl

end MicroKernel

/-! ## Axiom Footprint Verification (`#print axioms`) -/

#print axioms MicroKernel.bellman_ford_sound
#print axioms MicroKernel.church_rosser
#print axioms MicroKernel.preservation
#print axioms MicroKernel.logical_consistency
#print axioms MicroKernel.no_closed_bit0_eq_bit1
#print axioms MicroKernel.checker_sound
#print axioms MicroKernel.checkDecl_sound
#print axioms MicroKernel.checker_rejects_empty
#print axioms MicroKernel.checker_rejects_bit0_eq_bit1
#print axioms MicroKernel.scaleManySat_idempotent_and_bounded
#print axioms MicroKernel.closure_capture_linear_rejected
#print axioms MicroKernel.nested_lambdas_erased_rejected
#print axioms MicroKernel.eta_requires_equal_multiplicity
#print axioms MicroKernel.eta_rejects_mismatched_multiplicity
#print axioms MicroKernel.zero_fuel_fails_closed
#print axioms MicroKernel.cachedWhnf_sound_and_pure
#print axioms MicroKernel.cachedDefeq_sound_and_pure
#print axioms MicroKernel.fuelGuarded_zero_rejects
#print axioms MicroKernel.i64_guard_binop_sound
#print axioms MicroKernel.i64_guard_neg_sound
#print axioms MicroKernel.ieee_ulp_guard_binop_sound
#print axioms MicroKernel.ieee_div_never_lifts_to_int
#print axioms MicroKernel.desugar_preserves_expr
#print axioms MicroKernel.desugar_preserves_eval
#print axioms MicroKernel.desugared_expr_confluent
#print axioms MicroKernel.core_scope_isolates_shadowed_mutation
#print axioms MicroKernel.firm_mutation_rejected
#print axioms MicroKernel.misdesugared_shadow_rejected
#print axioms MicroKernel.mono_preserves_trace
#print axioms MicroKernel.mono_row_polymorphic_preservation
#print axioms MicroKernel.mono_preserves_capabilities
#print axioms MicroKernel.unhandled_effect_rejected
#print axioms MicroKernel.missing_capability_rejected
#print axioms MicroKernel.borrow_step_preserves_valid
#print axioms MicroKernel.no_aliasing_mut_and_any
#print axioms MicroKernel.use_after_move_rejected
#print axioms MicroKernel.borrow_outlives_owner_rejected
#print axioms MicroKernel.reborrow_after_release_safe
#print axioms MicroKernel.erasure_preserves_eval
#print axioms MicroKernel.erased_arg_irrelevant
#print axioms MicroKernel.hasQType_zero_binder_unused
#print axioms MicroKernel.eraseTerm_passes_gate
#print axioms MicroKernel.erasing_live_arg_rejected
#print axioms MicroKernel.erasing_live_binder_rejected
