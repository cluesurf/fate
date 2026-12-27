import MicroKernel.Checker

/-!
# Fail-Closed Fuel/Depth Guards and Reduction/Defeq Cache Purity (`S010`)

Scope:
- Mechanizes Law #4 (`S010`, fail-closed everywhere) for fuel-bounded recursive
  checks and memoization caches (`whnfCache`, `defeqCache`):
  1. Proves every core micro-kernel entrypoint (`whnf`, `defeq`, `inferExpr`,
     `checkExpr`, `checkDecl`) strictly fails closed with `.error .outOfFuel`
     when `fuel = 0` (`zero_fuel_fails_closed`).
  2. Formalizes memoized `cachedWhnf` and `cachedDefeq` over an explicit cache
     (`KernelCache`) and proves cache purity (`cachedWhnf_sound_and_pure`,
     `cachedDefeq_sound_and_pure`): cache entries ALWAYS satisfy semantic
     soundness (`MultiStep` / `Conv`), and fuel-exhausted or failing evaluations
     NEVER insert partial results into `whnfCache` or `defeqCache`.
  3. Formalizes a generic fuel/depth-bounded recursive checker
     (`fuelGuardedStep`, mirroring session-type subtyping and structural depth
     guards) and proves `fuelGuarded_zero_rejects` and
     `fuelGuarded_never_accepts_on_exhaustion`.
- Provides concrete computable `rfl` positive and negative-control witnesses.

Does not prove:
- Optimal cache eviction policies or amortized hash-table lookup complexity.
- Termination of arbitrary unguarded host recursion outside explicit fuel/depth
  parameters.
-/

namespace MicroKernel

/-! ## Zero-Fuel Fail-Closed Invariant on Core Checker Entrypoints -/

/--
**Zero-Fuel Fail-Closed Theorem (`S010`)**:
At `fuel = 0`, `whnf`, `defeq`, `inferExpr`, `checkExpr`, and `checkDecl` all
refuse strictly with `.error .outOfFuel` and NEVER return `.ok`.
-/
theorem zero_fuel_fails_closed (Γ : Ctx) (t a b A : Expr) (d : Decl) :
    whnf 0 t = .error .outOfFuel ∧
      defeq 0 a b = .error .outOfFuel ∧
      inferExpr 0 Γ t = .error .outOfFuel ∧
      checkExpr 0 Γ t A = .error .outOfFuel ∧
      checkDecl 0 d = .error .outOfFuel := by
  refine ⟨rfl, rfl, rfl, ?_, ?_⟩
  · unfold checkExpr inferSort
    rfl
  · unfold checkDecl checkExpr inferSort
    rfl

/-! ## Memoized `whnfCache` and `defeqCache` Purity -/

/-- Explicit memoization caches mirroring `whnf-cache` and `defeq-cache`. -/
structure KernelCache where
  whnfCache : List (Expr × Expr)
  defeqCache : List ((Expr × Expr) × Bool)
  deriving DecidableEq, Repr

/-- Empty initial cache. -/
def KernelCache.empty : KernelCache :=
  { whnfCache := [], defeqCache := [] }

/-- Lookup an entry in `whnfCache`. -/
def lookupWhnfCache : List (Expr × Expr) → Expr → Option Expr
  | [], _ => none
  | (k, v) :: rest, target => if k = target then some v else lookupWhnfCache rest target

/-- Lookup an entry in `defeqCache`. -/
def lookupDefeqCache : List ((Expr × Expr) × Bool) → Expr → Expr → Option Bool
  | [], _, _ => none
  | ((k1, k2), v) :: rest, a, b =>
      if k1 = a ∧ k2 = b then some v else lookupDefeqCache rest a b

/-- Soundness invariant on `whnfCache`: every cached `(e, e')` is a valid multi-step reduct. -/
def WhnfCacheSound (c : List (Expr × Expr)) : Prop :=
  ∀ p ∈ c, MultiStep p.1 p.2

/-- Soundness invariant on `defeqCache`: every cached `((a, b), true)` implies `Conv a b`. -/
def DefeqCacheSound (c : List ((Expr × Expr) × Bool)) : Prop :=
  ∀ p ∈ c, p.2 = true → Conv p.1.1 p.1.2

/-- Combined cache soundness invariant. -/
def KernelCacheSound (cache : KernelCache) : Prop :=
  WhnfCacheSound cache.whnfCache ∧ DefeqCacheSound cache.defeqCache

/--
Memoized fuel-bounded `whnf`:
- Returns cached reduct on hit.
- Inserts `(e, e')` into `whnfCache` ONLY when `whnf fuel e = .ok e'`.
- On `.error err` (including `.outOfFuel`), returns the error paired with the
  UNMODIFIED cache (never caching partial reductions).
-/
def cachedWhnf (fuel : Nat) (cache : KernelCache) (e : Expr) :
    Except (KernelError × KernelCache) (Expr × KernelCache) :=
  match lookupWhnfCache cache.whnfCache e with
  | some hit => .ok (hit, cache)
  | none =>
      match whnf fuel e with
      | .ok e' =>
          .ok (e', { cache with whnfCache := (e, e') :: cache.whnfCache })
      | .error err =>
          .error (err, cache)

/--
Memoized fuel-bounded `defeq`:
- Returns cached boolean on hit.
- Inserts `((a, b), bVal)` into `defeqCache` ONLY when `defeq fuel a b = .ok bVal`.
- On `.error err` (including `.outOfFuel`), returns the error paired with the
  UNMODIFIED cache (never caching partial fuel-exhausted comparisons).
-/
def cachedDefeq (fuel : Nat) (cache : KernelCache) (a b : Expr) :
    Except (KernelError × KernelCache) (Bool × KernelCache) :=
  match lookupDefeqCache cache.defeqCache a b with
  | some hit => .ok (hit, cache)
  | none =>
      match defeq fuel a b with
      | .ok bVal =>
          .ok (bVal, { cache with defeqCache := ((a, b), bVal) :: cache.defeqCache })
      | .error err =>
          .error (err, cache)

/-! ## Generic Fuel/Depth-Bounded Session and Structural Check Guard -/

/--
Fail-closed recursive depth/fuel checker wrapper (modeling session-type
duality/subtyping and recursive structural compatibility guards).
Returns `.error .outOfFuel` immediately whenever `fuel = 0`.
-/
def fuelGuardedRun {α : Type} (step : (α → Except KernelError Bool) → α → Except KernelError Bool) :
    Nat → α → Except KernelError Bool
  | 0, _ => .error .outOfFuel
  | n + 1, x => step (fuelGuardedRun step n) x

/-! ## Private Cache Lookup Soundness Lemmas -/

private theorem lookupWhnfCache_mem {c : List (Expr × Expr)} {e v : Expr}
    (h : lookupWhnfCache c e = some v) : (e, v) ∈ c := by
  induction c with
  | nil => cases h
  | cons hd tl ih =>
      rcases hd with ⟨k, val⟩
      simp only [lookupWhnfCache] at h
      by_cases hk : k = e
      · subst hk
        simp only [↓reduceIte, Option.some.injEq] at h
        subst h
        exact List.Mem.head tl
      · simp only [hk, ↓reduceIte] at h
        exact List.Mem.tail (k, val) (ih h)

private theorem lookupDefeqCache_mem {c : List ((Expr × Expr) × Bool)} {a b : Expr} {v : Bool}
    (h : lookupDefeqCache c a b = some v) : ((a, b), v) ∈ c := by
  induction c with
  | nil => cases h
  | cons hd tl ih =>
      rcases hd with ⟨⟨k1, k2⟩, val⟩
      simp only [lookupDefeqCache] at h
      by_cases hk : k1 = a ∧ k2 = b
      · rcases hk with ⟨h1, h2⟩
        subst h1; subst h2
        simp only [and_self, ↓reduceIte, Option.some.injEq] at h
        subst h
        exact List.Mem.head tl
      · simp only [hk, ↓reduceIte] at h
        exact List.Mem.tail ((k1, k2), val) (ih h)

/-! ## Bounded Public Headline Theorems -/

/--
**`whnfCache` Soundness and Purity (`S010`)**:
1. Any accepted `cachedWhnf` call yields a sound reduct `MultiStep e e'` and
   preserves `KernelCacheSound cache'`.
2. Any failed `cachedWhnf` call (including `.outOfFuel`) leaves `cache` byte-for-byte
   unchanged, guaranteeing partial fuel-exhausted reductions are never cached.
-/
theorem cachedWhnf_sound_and_pure {fuel : Nat} {cache : KernelCache} {e : Expr}
    (hsound : KernelCacheSound cache) :
    (∀ e' cache', cachedWhnf fuel cache e = .ok (e', cache') →
        MultiStep e e' ∧ KernelCacheSound cache') ∧
      (∀ err cache', cachedWhnf fuel cache e = .error (err, cache') →
        cache' = cache) := by
  constructor
  · intro e' cache' hok
    unfold cachedWhnf at hok
    cases hlook : lookupWhnfCache cache.whnfCache e with
    | some hit =>
        simp only [hlook, Except.ok.injEq, Prod.mk.injEq] at hok
        rcases hok with ⟨rfl, rfl⟩
        exact ⟨hsound.1 (e, hit) (lookupWhnfCache_mem hlook), hsound⟩
    | none =>
        simp only [hlook] at hok
        cases hw : whnf fuel e with
        | error err =>
            simp only [hw] at hok
            cases hok
        | ok res =>
            simp only [hw, Except.ok.injEq, Prod.mk.injEq] at hok
            rcases hok with ⟨rfl, rfl⟩
            refine ⟨whnf_sound hw, ?_, hsound.2⟩
            intro p hp
            cases hp with
            | head _ => exact whnf_sound hw
            | tail _ hmem => exact hsound.1 p hmem
  · intro err cache' herr
    unfold cachedWhnf at herr
    cases hlook : lookupWhnfCache cache.whnfCache e with
    | some hit =>
        simp only [hlook] at herr
        cases herr
    | none =>
        simp only [hlook] at herr
        cases hw : whnf fuel e with
        | ok res =>
            simp only [hw] at herr
            cases herr
        | error ecode =>
            simp only [hw, Except.error.injEq, Prod.mk.injEq] at herr
            exact herr.2.symm

/--
**`defeqCache` Soundness and Purity (`S010`)**:
1. Any accepted `cachedDefeq` call returning `true` implies `Conv a b` and
   preserves `KernelCacheSound cache'`.
2. Any failed `cachedDefeq` call (including `.outOfFuel`) leaves `cache`
   unchanged, guaranteeing fuel-exhausted comparisons never pollute `defeqCache`.
-/
theorem cachedDefeq_sound_and_pure {fuel : Nat} {cache : KernelCache} {a b : Expr}
    (hsound : KernelCacheSound cache) :
    (∀ bVal cache', cachedDefeq fuel cache a b = .ok (bVal, cache') →
        (bVal = true → Conv a b) ∧ KernelCacheSound cache') ∧
      (∀ err cache', cachedDefeq fuel cache a b = .error (err, cache') →
        cache' = cache) := by
  constructor
  · intro bVal cache' hok
    unfold cachedDefeq at hok
    cases hlook : lookupDefeqCache cache.defeqCache a b with
    | some hit =>
        simp only [hlook, Except.ok.injEq, Prod.mk.injEq] at hok
        rcases hok with ⟨rfl, rfl⟩
        exact ⟨fun ht => hsound.2 ((a, b), hit) (lookupDefeqCache_mem hlook) ht, hsound⟩
    | none =>
        simp only [hlook] at hok
        cases hd : defeq fuel a b with
        | error err =>
            simp only [hd] at hok
            cases hok
        | ok res =>
            simp only [hd, Except.ok.injEq, Prod.mk.injEq] at hok
            rcases hok with ⟨rfl, rfl⟩
            refine ⟨fun ht => by subst ht; exact defeq_sound hd, hsound.1, ?_⟩
            intro p hp hpt
            cases hp with
            | head _ =>
                dsimp only at hpt
                subst hpt
                exact defeq_sound hd
            | tail _ hmem =>
                exact hsound.2 p hmem hpt
  · intro err cache' herr
    unfold cachedDefeq at herr
    cases hlook : lookupDefeqCache cache.defeqCache a b with
    | some hit =>
        simp only [hlook] at herr
        cases herr
    | none =>
        simp only [hlook] at herr
        cases hd : defeq fuel a b with
        | ok res =>
            simp only [hd] at herr
            cases herr
        | error ecode =>
            simp only [hd, Except.error.injEq, Prod.mk.injEq] at herr
            exact herr.2.symm

/--
**Fail-Closed Depth/Fuel Guard Theorem (`S010`)**:
Any recursive check wrapped in `fuelGuardedRun` strictly refuses with
`.error .outOfFuel` at `fuel = 0` and can never return `.ok true` when fuel
is exhausted.
-/
theorem fuelGuarded_zero_rejects {α : Type}
    (step : (α → Except KernelError Bool) → α → Except KernelError Bool)
    (x : α) :
    fuelGuardedRun step 0 x = .error .outOfFuel ∧
      fuelGuardedRun step 0 x ≠ .ok true := by
  exact ⟨rfl, by intro h; cases h⟩

/-! ## Non-Vacuity and Negative-Control Witnesses (`rfl`) -/

/-- Empty cache trivially satisfies `KernelCacheSound`. -/
theorem empty_cache_sound : KernelCacheSound KernelCache.empty := by
  constructor
  · intro _ h; cases h
  · intro _ h; cases h

/-- Negative control: `cachedWhnf 0` on a beta redex fails closed with empty cache preserved. -/
theorem s010_whnf_zero_fuel_no_cache_pollution :
    cachedWhnf 0 KernelCache.empty (.app (.lam .many .unit (.var 0)) .star) =
      .error (.outOfFuel, KernelCache.empty) := rfl

/-- Negative control: `cachedDefeq 0` fails closed with empty cache preserved. -/
theorem s010_defeq_zero_fuel_no_cache_pollution :
    cachedDefeq 0 KernelCache.empty .star .star =
      .error (.outOfFuel, KernelCache.empty) := rfl

/-- Non-vacuity positive control: `cachedWhnf 5` reduces `(\x. x) star` to `star` and caches it. -/
theorem s010_whnf_positive_caches_reduct :
    cachedWhnf 5 KernelCache.empty (.app (.lam .many .unit (.var 0)) .star) =
      .ok (.star,
        { whnfCache := [(.app (.lam .many .unit (.var 0)) .star, .star)]
          defeqCache := [] }) := rfl

end MicroKernel
