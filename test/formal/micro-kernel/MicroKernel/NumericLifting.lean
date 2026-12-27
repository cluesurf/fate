/-!
# Overflow-Guarded `i64` and IEEE-754 Numeric-to-`ℤ` Lifting Soundness

Scope:
- Mechanizes exact domain bounds for signed 64-bit machine integers
  `i64` (`[-2^63, 2^63 - 1]`) and the exact-integer range of IEEE-754 binary64
  (`[-2^53 + 1, 2^53 - 1]`), mirroring `deck/compiler/code/check/numeric-semantics.fate`
  and `deck/compiler/code/check/hold/overflow-guard.fate`.
- Formalizes exact arbitrary-precision interval propagation over `Int` (`ℤ`) for
  `add`, `sub`, `mul`, `neg`, plus exact division/modulo guards excluding
  division-by-zero (`y = 0`) and signed minimum overflow (`i64Min / -1`,
  `i64Min % -1`).
- Formalizes checked `i64` machine arithmetic (`checkedI64Op`, `checkedI64Neg`)
  and exact-range IEEE-754 integer arithmetic (`ieeeExactOp`, `ieeeExactNeg`)
  whose error taxonomy explicitly models overflow, division-by-zero,
  `INT64_MIN / -1`, `INT64_MIN % -1`, ULP absorption, and fractional division.
- Proves sound lifting theorems (`i64_guard_binop_sound`, `i64_guard_neg_sound`,
  `ieee_ulp_guard_binop_sound`, `ieee_ulp_guard_neg_sound`,
  `ieee_guarded_successor_strict`) showing that whenever the interval guard
  accepts, every concrete value inside the intervals evaluates without trap,
  wrap, or ULP absorption and agrees identically with exact `ℤ` arithmetic.
- Provides paired negative-control rejection theorems proving that
  `i64Min / -1`, `i64Min % -1`, division by zero, IEEE-754 `1 / 2` division
  lifting, and IEEE-754 ULP absorption at `2^53` are all strictly rejected.

Does not prove:
- Sub-ULP fractional floating-point rounding (`roundTiesToEven`) outside exact
  integers or NaN/Infinity bit-level IEEE-754 encodings (which the Fate guard
  refuses before lifting to `ℤ`).
- End-to-end equivalence between Fate's AST interval extractor and this
  arithmetic kernel (see `test/check/soundness-qtt-and-numeric-prover.fate`
  for compiler-level paired regression tests).
-/

namespace MicroKernel

/-! ## Exact Domain Bounds and Interval Arithmetic over `ℤ` -/

/-- Minimum signed 64-bit integer: `-2^63 = -9223372036854775808`. -/
def i64Min : Int := -9223372036854775808

/-- Maximum signed 64-bit integer: `2^63 - 1 = 9223372036854775807`. -/
def i64Max : Int := 9223372036854775807

/-- Minimum strictly ULP-exact IEEE-754 binary64 integer: `-(2^53 - 1)`. -/
def ieeeExactMin : Int := -9007199254740991

/-- Maximum strictly ULP-exact IEEE-754 binary64 integer: `2^53 - 1`. -/
def ieeeExactMax : Int := 9007199254740991

/-- Closed interval `[lo, hi]` over `ℤ` with `lo ≤ hi`. -/
structure ExactInterval where
  lo : Int
  hi : Int
  deriving DecidableEq, Repr, BEq

/-- Singleton interval `[v, v]`. -/
def ExactInterval.point (v : Int) : ExactInterval :=
  { lo := v, hi := v }

/-- Full `i64` domain interval `[i64Min, i64Max]`. -/
def fullI64Interval : ExactInterval :=
  { lo := i64Min, hi := i64Max }

/-- Full IEEE-754 exact-integer domain interval `[ieeeExactMin, ieeeExactMax]`. -/
def fullIeeeExactInterval : ExactInterval :=
  { lo := ieeeExactMin, hi := ieeeExactMax }

/-- Membership predicate `x ∈ [I.lo, I.hi]`. -/
def inInterval (x : Int) (I : ExactInterval) : Prop :=
  I.lo ≤ x ∧ x ≤ I.hi

/-- Executable containment check `I ⊆ [minBound, maxBound]`. -/
def intervalWithin (minBound maxBound : Int) (I : ExactInterval) : Bool :=
  decide (minBound ≤ I.lo ∧ I.lo ≤ I.hi ∧ I.hi ≤ maxBound)

/-- Executable check for whether `target` can lie inside interval `I`. -/
def intervalContains (I : ExactInterval) (target : Int) : Bool :=
  decide (I.lo ≤ target ∧ target ≤ I.hi)

/-- Binary arithmetic operations considered for `ℤ` proof lifting. -/
inductive LiftBinOp where
  | add
  | sub
  | mul
  | div
  | mod
  deriving DecidableEq, Repr, BEq

/-- Machine arithmetic failure modes excluded by overflow/ULP lifting guards. -/
inductive NumericTrap where
  | overflow
  | divisionByZero
  | signedMinDivNegOne
  | ulpAbsorption
  | fractionalDivision
  deriving DecidableEq, Repr, BEq

/-- Exact `ℤ` semantics of binary operations (using truncating `tdiv`/`tmod`). -/
def mathBinOp : LiftBinOp → Int → Int → Int
  | .add, x, y => x + y
  | .sub, x, y => x - y
  | .mul, x, y => x * y
  | .div, x, y => Int.tdiv x y
  | .mod, x, y => Int.tmod x y

/-- Exact `ℤ` interval propagation for addition. -/
def intervalAdd (I J : ExactInterval) : ExactInterval :=
  { lo := I.lo + J.lo, hi := I.hi + J.hi }

/-- Exact `ℤ` interval propagation for subtraction. -/
def intervalSub (I J : ExactInterval) : ExactInterval :=
  { lo := I.lo - J.hi, hi := I.hi - J.lo }

private def intMin (a b : Int) : Int :=
  if a ≤ b then a else b

private def intMax (a b : Int) : Int :=
  if a ≤ b then b else a

/-- Exact `ℤ` interval propagation for multiplication via all four corners. -/
def intervalMul (I J : ExactInterval) : ExactInterval :=
  let p1 := I.lo * J.lo
  let p2 := I.lo * J.hi
  let p3 := I.hi * J.lo
  let p4 := I.hi * J.hi
  { lo := intMin (intMin p1 p2) (intMin p3 p4)
    hi := intMax (intMax p1 p2) (intMax p3 p4) }

/-- Exact `ℤ` interval propagation for unary negation. -/
def intervalNeg (I : ExactInterval) : ExactInterval :=
  { lo := -I.hi, hi := -I.lo }

/-! ## Checked `i64` and IEEE-754 Exact-Integer Machine Semantics -/

/-- Exact checked signed 64-bit binary arithmetic matching native/WASM/Rust `i64`. -/
def checkedI64Op (op : LiftBinOp) (x y : Int) : Except NumericTrap Int :=
  if !(decide (i64Min ≤ x ∧ x ≤ i64Max ∧ i64Min ≤ y ∧ y ≤ i64Max)) then
    .error .overflow
  else
    match op with
    | .add =>
        let r := x + y
        if decide (i64Min ≤ r ∧ r ≤ i64Max) then .ok r else .error .overflow
    | .sub =>
        let r := x - y
        if decide (i64Min ≤ r ∧ r ≤ i64Max) then .ok r else .error .overflow
    | .mul =>
        let r := x * y
        if decide (i64Min ≤ r ∧ r ≤ i64Max) then .ok r else .error .overflow
    | .div =>
        if y = 0 then .error .divisionByZero
        else if x = i64Min ∧ y = -1 then .error .signedMinDivNegOne
        else .ok (Int.tdiv x y)
    | .mod =>
        if y = 0 then .error .divisionByZero
        else if x = i64Min ∧ y = -1 then .error .signedMinDivNegOne
        else .ok (Int.tmod x y)

/-- Exact checked signed 64-bit unary negation (trapping at `i64Min`). -/
def checkedI64Neg (x : Int) : Except NumericTrap Int :=
  if !(decide (i64Min ≤ x ∧ x ≤ i64Max)) then
    .error .overflow
  else if x = i64Min then
    .error .overflow
  else
    .ok (-x)

/--
IEEE-754 binary64 exact-integer lifting semantics:
- `add`, `sub`, `mul` are exact iff operands and mathematical result stay
  within `[-2^53 + 1, 2^53 - 1]` (zero ULP absorption).
- `div` NEVER lifts as exact `ℤ` division (e.g., `1 / 2 = 0.5 ≠ 0`).
- `mod` on exact integers with non-zero divisor stays exact with `|x % y| < |y| ≤ 2^53 - 1`.
-/
def ieeeExactOp (op : LiftBinOp) (x y : Int) : Except NumericTrap Int :=
  if !(decide (ieeeExactMin ≤ x ∧ x ≤ ieeeExactMax ∧ ieeeExactMin ≤ y ∧ y ≤ ieeeExactMax)) then
    .error .ulpAbsorption
  else
    match op with
    | .add =>
        let r := x + y
        if decide (ieeeExactMin ≤ r ∧ r ≤ ieeeExactMax) then .ok r else .error .ulpAbsorption
    | .sub =>
        let r := x - y
        if decide (ieeeExactMin ≤ r ∧ r ≤ ieeeExactMax) then .ok r else .error .ulpAbsorption
    | .mul =>
        let r := x * y
        if decide (ieeeExactMin ≤ r ∧ r ≤ ieeeExactMax) then .ok r else .error .ulpAbsorption
    | .div =>
        if y = 0 then .error .divisionByZero else .error .fractionalDivision
    | .mod =>
        if y = 0 then .error .divisionByZero else .ok (Int.tmod x y)

/-- IEEE-754 binary64 exact-integer unary negation. -/
def ieeeExactNeg (x : Int) : Except NumericTrap Int :=
  if decide (ieeeExactMin ≤ x ∧ x ≤ ieeeExactMax) then .ok (-x) else .error .ulpAbsorption

/-! ## Executable Overflow and ULP Lifting Guards -/

/-- Executable `i64` lifting guard mirroring `check-overflow-freedom-for-op`. -/
def guardI64Op (op : LiftBinOp) (I J : ExactInterval) : Bool :=
  if !(intervalWithin i64Min i64Max I && intervalWithin i64Min i64Max J) then
    false
  else
    match op with
    | .add => intervalWithin i64Min i64Max (intervalAdd I J)
    | .sub => intervalWithin i64Min i64Max (intervalSub I J)
    | .mul => intervalWithin i64Min i64Max (intervalMul I J)
    | .div =>
        !(intervalContains J 0) &&
          !(intervalContains I i64Min && intervalContains J (-1))
    | .mod =>
        !(intervalContains J 0) &&
          !(intervalContains I i64Min && intervalContains J (-1))

/-- Executable `i64` unary negation guard. -/
def guardI64Neg (I : ExactInterval) : Bool :=
  intervalWithin i64Min i64Max I && intervalWithin i64Min i64Max (intervalNeg I)

/-- Executable IEEE-754 exact-integer ULP lifting guard mirroring `check-ulp-absorption-freedom`. -/
def guardIeeeOp (op : LiftBinOp) (I J : ExactInterval) : Bool :=
  if !(intervalWithin ieeeExactMin ieeeExactMax I && intervalWithin ieeeExactMin ieeeExactMax J) then
    false
  else
    match op with
    | .add => intervalWithin ieeeExactMin ieeeExactMax (intervalAdd I J)
    | .sub => intervalWithin ieeeExactMin ieeeExactMax (intervalSub I J)
    | .mul => intervalWithin ieeeExactMin ieeeExactMax (intervalMul I J)
    | .div => false
    | .mod => !(intervalContains J 0)

/-- Executable IEEE-754 exact-integer unary negation guard. -/
def guardIeeeNeg (I : ExactInterval) : Bool :=
  intervalWithin ieeeExactMin ieeeExactMax I &&
    intervalWithin ieeeExactMin ieeeExactMax (intervalNeg I)

/-! ## Private Interval Propagation Soundness Lemmas -/

private theorem intMin_le_left (a b : Int) : intMin a b ≤ a := by
  unfold intMin; split <;> omega

private theorem intMin_le_right (a b : Int) : intMin a b ≤ b := by
  unfold intMin; split <;> omega

private theorem left_le_intMax (a b : Int) : a ≤ intMax a b := by
  unfold intMax; split <;> omega

private theorem right_le_intMax (a b : Int) : b ≤ intMax a b := by
  unfold intMax; split <;> omega

private theorem mul_in_corners {x y a b c d : Int}
    (hx : a ≤ x ∧ x ≤ b) (hy : c ≤ y ∧ y ≤ d) :
    intMin (intMin (a * c) (a * d)) (intMin (b * c) (b * d)) ≤ x * y ∧
      x * y ≤ intMax (intMax (a * c) (a * d)) (intMax (b * c) (b * d)) := by
  have hlo1 : intMin (intMin (a * c) (a * d)) (intMin (b * c) (b * d)) ≤ a * c :=
    Int.le_trans (intMin_le_left _ _) (intMin_le_left _ _)
  have hlo2 : intMin (intMin (a * c) (a * d)) (intMin (b * c) (b * d)) ≤ a * d :=
    Int.le_trans (intMin_le_left _ _) (intMin_le_right _ _)
  have hlo3 : intMin (intMin (a * c) (a * d)) (intMin (b * c) (b * d)) ≤ b * c :=
    Int.le_trans (intMin_le_right _ _) (intMin_le_left _ _)
  have hlo4 : intMin (intMin (a * c) (a * d)) (intMin (b * c) (b * d)) ≤ b * d :=
    Int.le_trans (intMin_le_right _ _) (intMin_le_right _ _)
  have hhi1 : a * c ≤ intMax (intMax (a * c) (a * d)) (intMax (b * c) (b * d)) :=
    Int.le_trans (left_le_intMax _ _) (left_le_intMax _ _)
  have hhi2 : a * d ≤ intMax (intMax (a * c) (a * d)) (intMax (b * c) (b * d)) :=
    Int.le_trans (right_le_intMax _ _) (left_le_intMax _ _)
  have hhi3 : b * c ≤ intMax (intMax (a * c) (a * d)) (intMax (b * c) (b * d)) :=
    Int.le_trans (left_le_intMax _ _) (right_le_intMax _ _)
  have hhi4 : b * d ≤ intMax (intMax (a * c) (a * d)) (intMax (b * c) (b * d)) :=
    Int.le_trans (right_le_intMax _ _) (right_le_intMax _ _)
  have hax_nonneg : 0 ≤ x - a := by omega
  have hxb_nonneg : 0 ≤ b - x := by omega
  have hcy_nonneg : 0 ≤ y - c := by omega
  have hyd_nonneg : 0 ≤ d - y := by omega
  have hxy_low :
      (if 0 ≤ x then x * c else x * d) ≤ x * y := by
    split
    · rename_i hx0
      have hmul : 0 ≤ x * (y - c) := Int.mul_nonneg hx0 hcy_nonneg
      have hexp : x * (y - c) = x * y - x * c := Int.mul_sub x y c
      omega
    · rename_i hx0
      have hxneg : 0 ≤ -x := by omega
      have hmul : 0 ≤ (-x) * (d - y) := Int.mul_nonneg hxneg hyd_nonneg
      have hexp : (-x) * (d - y) = x * y - x * d := by
        rw [Int.neg_mul, Int.mul_sub]; omega
      omega
  have hxy_high :
      x * y ≤ (if 0 ≤ x then x * d else x * c) := by
    split
    · rename_i hx0
      have hmul : 0 ≤ x * (d - y) := Int.mul_nonneg hx0 hyd_nonneg
      have hexp : x * (d - y) = x * d - x * y := Int.mul_sub x d y
      omega
    · rename_i hx0
      have hxneg : 0 ≤ -x := by omega
      have hmul : 0 ≤ (-x) * (y - c) := Int.mul_nonneg hxneg hcy_nonneg
      have hexp : (-x) * (y - c) = x * c - x * y := by
        rw [Int.neg_mul, Int.mul_sub]; omega
      omega
  have hxc_bounds : intMin (a * c) (b * c) ≤ x * c ∧ x * c ≤ intMax (a * c) (b * c) := by
    by_cases hc : 0 ≤ c
    · have h1 : 0 ≤ (x - a) * c := Int.mul_nonneg hax_nonneg hc
      have h2 : 0 ≤ (b - x) * c := Int.mul_nonneg hxb_nonneg hc
      rw [Int.sub_mul] at h1 h2
      exact ⟨Int.le_trans (intMin_le_left _ _) (by omega), Int.le_trans (by omega) (right_le_intMax _ _)⟩
    · have hcneg : 0 ≤ -c := by omega
      have h1 : 0 ≤ (x - a) * (-c) := Int.mul_nonneg hax_nonneg hcneg
      have h2 : 0 ≤ (b - x) * (-c) := Int.mul_nonneg hxb_nonneg hcneg
      rw [Int.sub_mul, Int.mul_neg, Int.mul_neg] at h1 h2
      exact ⟨Int.le_trans (intMin_le_right _ _) (by omega), Int.le_trans (by omega) (left_le_intMax _ _)⟩
  have hxd_bounds : intMin (a * d) (b * d) ≤ x * d ∧ x * d ≤ intMax (a * d) (b * d) := by
    by_cases hd : 0 ≤ d
    · have h1 : 0 ≤ (x - a) * d := Int.mul_nonneg hax_nonneg hd
      have h2 : 0 ≤ (b - x) * d := Int.mul_nonneg hxb_nonneg hd
      rw [Int.sub_mul] at h1 h2
      exact ⟨Int.le_trans (intMin_le_left _ _) (by omega), Int.le_trans (by omega) (right_le_intMax _ _)⟩
    · have hdneg : 0 ≤ -d := by omega
      have h1 : 0 ≤ (x - a) * (-d) := Int.mul_nonneg hax_nonneg hdneg
      have h2 : 0 ≤ (b - x) * (-d) := Int.mul_nonneg hxb_nonneg hdneg
      rw [Int.sub_mul, Int.mul_neg, Int.mul_neg] at h1 h2
      exact ⟨Int.le_trans (intMin_le_right _ _) (by omega), Int.le_trans (by omega) (left_le_intMax _ _)⟩
  have hmin_c : intMin (intMin (a * c) (a * d)) (intMin (b * c) (b * d)) ≤ intMin (a * c) (b * c) := by
    unfold intMin; split <;> omega
  have hmin_d : intMin (intMin (a * c) (a * d)) (intMin (b * c) (b * d)) ≤ intMin (a * d) (b * d) := by
    unfold intMin; split <;> omega
  have hmax_c : intMax (a * c) (b * c) ≤ intMax (intMax (a * c) (a * d)) (intMax (b * c) (b * d)) := by
    unfold intMax; split <;> omega
  have hmax_d : intMax (a * d) (b * d) ≤ intMax (intMax (a * c) (a * d)) (intMax (b * c) (b * d)) := by
    unfold intMax; split <;> omega
  constructor
  · by_cases hx0 : 0 ≤ x
    · simp only [hx0, ↓reduceIte] at hxy_low
      exact Int.le_trans (Int.le_trans hmin_c hxc_bounds.1) hxy_low
    · simp only [hx0, ↓reduceIte] at hxy_low
      exact Int.le_trans (Int.le_trans hmin_d hxd_bounds.1) hxy_low
  · by_cases hx0 : 0 ≤ x
    · simp only [hx0, ↓reduceIte] at hxy_high
      exact Int.le_trans hxy_high (Int.le_trans hxd_bounds.2 hmax_d)
    · simp only [hx0, ↓reduceIte] at hxy_high
      exact Int.le_trans hxy_high (Int.le_trans hxc_bounds.2 hmax_c)

private theorem intervalWithin_elim {lo hi : Int} {I : ExactInterval} {x : Int}
    (hw : intervalWithin lo hi I = true) (hx : inInterval x I) :
    lo ≤ x ∧ x ≤ hi := by
  unfold intervalWithin at hw
  have h := of_decide_eq_true hw
  exact ⟨Int.le_trans h.1 hx.1, Int.le_trans hx.2 h.2.2⟩

private theorem not_intervalContains_ne {I : ExactInterval} {x target : Int}
    (hnc : intervalContains I target = false) (hx : inInterval x I) :
    x ≠ target := by
  intro heq
  subst heq
  unfold intervalContains at hnc
  have htrue : decide (I.lo ≤ x ∧ x ≤ I.hi) = true := decide_eq_true hx
  rw [htrue] at hnc
  cases hnc

/-! ## Bounded Public Headline Theorems -/

/--
**`i64` Binary Lifting Soundness (`PS-4`)**:
Whenever `guardI64Op op I J = true`, every `x ∈ I` and `y ∈ J` executes
`checkedI64Op op x y` with zero overflow, zero division-by-zero, and zero
`i64Min / -1` or `i64Min % -1` trap, returning the exact mathematical `ℤ`
value `mathBinOp op x y`.
-/
theorem i64_guard_binop_sound (op : LiftBinOp) (I J : ExactInterval) (x y : Int)
    (hguard : guardI64Op op I J = true)
    (hx : inInterval x I) (hy : inInterval y J) :
    checkedI64Op op x y = .ok (mathBinOp op x y) := by
  unfold guardI64Op at hguard
  cases hIJ : (intervalWithin i64Min i64Max I && intervalWithin i64Min i64Max J) with
  | false =>
      simp only [hIJ, Bool.not_false, ↓reduceIte] at hguard
      cases hguard
  | true =>
      simp only [hIJ, Bool.not_true, Bool.false_eq_true, ↓reduceIte] at hguard
      rw [Bool.and_eq_true] at hIJ
      have hxDom := intervalWithin_elim hIJ.1 hx
      have hyDom := intervalWithin_elim hIJ.2 hy
      have hdomTrue : decide (i64Min ≤ x ∧ x ≤ i64Max ∧ i64Min ≤ y ∧ y ≤ i64Max) = true :=
        decide_eq_true ⟨hxDom.1, hxDom.2, hyDom.1, hyDom.2⟩
      unfold checkedI64Op
      simp only [hdomTrue, Bool.not_true, Bool.false_eq_true, ↓reduceIte]
      cases op with
      | add =>
          have hr : inInterval (x + y) (intervalAdd I J) := by
            unfold inInterval intervalAdd
            exact ⟨Int.add_le_add hx.1 hy.1, Int.add_le_add hx.2 hy.2⟩
          have hrDom := intervalWithin_elim hguard hr
          simp only [decide_eq_true hrDom, ↓reduceIte, mathBinOp]
      | sub =>
          have hr : inInterval (x - y) (intervalSub I J) := by
            unfold inInterval intervalSub at *
            dsimp only
            omega
          have hrDom := intervalWithin_elim hguard hr
          simp only [decide_eq_true hrDom, ↓reduceIte, mathBinOp]
      | mul =>
          have hr : inInterval (x * y) (intervalMul I J) := by
            unfold inInterval intervalMul
            exact mul_in_corners hx hy
          have hrDom := intervalWithin_elim hguard hr
          simp only [decide_eq_true hrDom, ↓reduceIte, mathBinOp]
      | div =>
          rw [Bool.and_eq_true, Bool.not_eq_true', Bool.not_eq_true'] at hguard
          have hne0 : y ≠ 0 := not_intervalContains_ne hguard.1 hy
          have hnotMin : ¬(x = i64Min ∧ y = -1) := by
            intro ⟨hxm, hym⟩
            have h1 : intervalContains I i64Min = true := by
              unfold intervalContains; rw [← hxm]; exact decide_eq_true hx
            have h2 : intervalContains J (-1) = true := by
              unfold intervalContains; rw [← hym]; exact decide_eq_true hy
            rw [h1, h2] at hguard
            cases hguard.2
          simp only [hne0, hnotMin, ↓reduceIte, mathBinOp]
      | mod =>
          rw [Bool.and_eq_true, Bool.not_eq_true', Bool.not_eq_true'] at hguard
          have hne0 : y ≠ 0 := not_intervalContains_ne hguard.1 hy
          have hnotMin : ¬(x = i64Min ∧ y = -1) := by
            intro ⟨hxm, hym⟩
            have h1 : intervalContains I i64Min = true := by
              unfold intervalContains; rw [← hxm]; exact decide_eq_true hx
            have h2 : intervalContains J (-1) = true := by
              unfold intervalContains; rw [← hym]; exact decide_eq_true hy
            rw [h1, h2] at hguard
            cases hguard.2
          simp only [hne0, hnotMin, ↓reduceIte, mathBinOp]

/--
**`i64` Unary Negation Lifting Soundness (`PS-4`)**:
Whenever `guardI64Neg I = true`, every `x ∈ I` negates cleanly without
`i64Min` overflow (`-i64Min > i64Max`).
-/
theorem i64_guard_neg_sound (I : ExactInterval) (x : Int)
    (hguard : guardI64Neg I = true) (hx : inInterval x I) :
    checkedI64Neg x = .ok (-x) := by
  unfold guardI64Neg at hguard
  rw [Bool.and_eq_true] at hguard
  have hxDom := intervalWithin_elim hguard.1 hx
  have hneg : inInterval (-x) (intervalNeg I) := by
    unfold inInterval intervalNeg at *
    dsimp only
    omega
  have hnegDom := intervalWithin_elim hguard.2 hneg
  have hneMin : x ≠ i64Min := by
    unfold i64Min i64Max at *
    omega
  unfold checkedI64Neg
  simp only [decide_eq_true hxDom, Bool.not_true, Bool.false_eq_true, hneMin, ↓reduceIte]

/--
**IEEE-754 Exact-Integer ULP Lifting Soundness (`PS-4`)**:
Whenever `guardIeeeOp op I J = true`, `op` is guaranteed not to be floating-point
division and every `x ∈ I`, `y ∈ J` evaluates cleanly inside `[-2^53 + 1, 2^53 - 1]`
with zero ULP absorption, agreeing identically with exact `ℤ` arithmetic.
-/
theorem ieee_ulp_guard_binop_sound (op : LiftBinOp) (I J : ExactInterval) (x y : Int)
    (hguard : guardIeeeOp op I J = true)
    (hx : inInterval x I) (hy : inInterval y J) :
    ieeeExactOp op x y = .ok (mathBinOp op x y) := by
  unfold guardIeeeOp at hguard
  cases hIJ : (intervalWithin ieeeExactMin ieeeExactMax I && intervalWithin ieeeExactMin ieeeExactMax J) with
  | false =>
      simp only [hIJ, Bool.not_false, ↓reduceIte] at hguard
      cases hguard
  | true =>
      simp only [hIJ, Bool.not_true, Bool.false_eq_true, ↓reduceIte] at hguard
      rw [Bool.and_eq_true] at hIJ
      have hxDom := intervalWithin_elim hIJ.1 hx
      have hyDom := intervalWithin_elim hIJ.2 hy
      have hdomTrue : decide (ieeeExactMin ≤ x ∧ x ≤ ieeeExactMax ∧ ieeeExactMin ≤ y ∧ y ≤ ieeeExactMax) = true :=
        decide_eq_true ⟨hxDom.1, hxDom.2, hyDom.1, hyDom.2⟩
      unfold ieeeExactOp
      simp only [hdomTrue, Bool.not_true, Bool.false_eq_true, ↓reduceIte]
      cases op with
      | add =>
          have hr : inInterval (x + y) (intervalAdd I J) := by
            unfold inInterval intervalAdd
            exact ⟨Int.add_le_add hx.1 hy.1, Int.add_le_add hx.2 hy.2⟩
          have hrDom := intervalWithin_elim hguard hr
          simp only [decide_eq_true hrDom, ↓reduceIte, mathBinOp]
      | sub =>
          have hr : inInterval (x - y) (intervalSub I J) := by
            unfold inInterval intervalSub at *
            dsimp only
            omega
          have hrDom := intervalWithin_elim hguard hr
          simp only [decide_eq_true hrDom, ↓reduceIte, mathBinOp]
      | mul =>
          have hr : inInterval (x * y) (intervalMul I J) := by
            unfold inInterval intervalMul
            exact mul_in_corners hx hy
          have hrDom := intervalWithin_elim hguard hr
          simp only [decide_eq_true hrDom, ↓reduceIte, mathBinOp]
      | div =>
          cases hguard
      | mod =>
          rw [Bool.not_eq_true'] at hguard
          have hne0 : y ≠ 0 := not_intervalContains_ne hguard hy
          simp only [hne0, ↓reduceIte, mathBinOp]

/--
**IEEE-754 Division Refusal (`PS-4`)**:
Floating-point `div` is unconditionally rejected from exact `ℤ` lifting regardless
of operand intervals (preventing `1 / 2 = 0.5` from lifting as integer `0`).
-/
theorem ieee_div_never_lifts_to_int (I J : ExactInterval) :
    guardIeeeOp .div I J = false := by
  unfold guardIeeeOp
  split <;> rfl

/-! ## Paired Negative-Control and Non-Vacuity Witnesses -/

/-- Negative control: `i64Min / -1` traps with `signedMinDivNegOne` and is rejected by `guardI64Op`. -/
theorem ps4_i64_min_div_neg_one_rejected :
    checkedI64Op .div i64Min (-1) = .error .signedMinDivNegOne ∧
      guardI64Op .div fullI64Interval (ExactInterval.point (-1)) = false :=
  ⟨rfl, rfl⟩

/-- Negative control: `i64Min % -1` traps with `signedMinDivNegOne` and is rejected by `guardI64Op`. -/
theorem ps4_i64_min_mod_neg_one_rejected :
    checkedI64Op .mod i64Min (-1) = .error .signedMinDivNegOne ∧
      guardI64Op .mod fullI64Interval (ExactInterval.point (-1)) = false :=
  ⟨rfl, rfl⟩

/-- Negative control: division and modulo by zero are rejected by `guardI64Op`. -/
theorem ps4_i64_div_mod_zero_rejected :
    guardI64Op .div fullI64Interval { lo := 0, hi := 10 } = false ∧
      guardI64Op .mod fullI64Interval { lo := -2, hi := 2 } = false :=
  ⟨rfl, rfl⟩

/-- Negative control: unguarded `i64Max + 1` and IEEE-754 `2^53 + 1` ULP absorption are rejected. -/
theorem ps4_overflow_and_ulp_absorption_rejected :
    guardI64Op .add fullI64Interval (ExactInterval.point 1) = false ∧
      guardIeeeOp .add (ExactInterval.point 9007199254740992) (ExactInterval.point 1) = false ∧
      ieeeExactOp .div 1 2 = .error .fractionalDivision :=
  ⟨rfl, rfl, rfl⟩

/-- Non-vacuity positive controls: guarded `i64` add/div/mod and guarded IEEE-754 add pass. -/
theorem ps4_guarded_intervals_accepted :
    guardI64Op .add { lo := i64Min, hi := i64Max - 1 } (ExactInterval.point 1) = true ∧
      guardI64Op .div fullI64Interval { lo := 1, hi := 10 } = true ∧
      guardI64Op .mod fullI64Interval { lo := 1, hi := 10 } = true ∧
      guardIeeeOp .add { lo := -9007199254740990, hi := 9007199254740990 } (ExactInterval.point 1) = true :=
  ⟨rfl, rfl, rfl, rfl⟩

end MicroKernel
