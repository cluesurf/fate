import MicroKernel.ClosureLinearity

/-!
# Quantitative Type Theory (`{0, 1, 2}`) Runtime Erasure Soundness

Scope:
- Bridges `MicroKernel.ClosureLinearity` (3-element QTT semiring `{0, 1, 2}`
  and saturated `UsageCount` arithmetic `satTwo`, `combineSat`, `scaleManySat`)
  to runtime erasure (`eraseTerm`) stripping every `q = 0` binder and every
  `q = 0` argument.
- Defines a QTT-annotated functional calculus (`QTerm`, `QTy`, `HasQType`)
  enforcing:
  - `q = 0` variables can NEVER be referenced computationally,
  - `q = 0` lambdas have zero computational uses (`maxUses = 0`),
  - `q = 1` lambdas satisfy linear usage (`minUses = 1 ∧ maxUses = 1`) with
    saturated closure-capture scaling (`UsageCount.scaleManySat`),
  - applications match their function's exact QTT binder multiplicity.
- Defines runtime erasure (`eraseTerm`) that maps:
  - `.lam .zero body` -> zero-binder `.thunk (eraseTerm ...)`
  - `.app .zero fn arg` -> zero-argument `.force (eraseTerm ...)` (dropping `arg`)
  - live de Bruijn indices via exact index compression (`erasedIndex`) removing
    all `q = 0` slots from runtime environments.
- Defines pre-erasure evaluation (`evalFull`, carrying all `q = 0` binders and
  arguments in its environment) and post-erasure evaluation (`evalErased`, with
  zero `q = 0` environment slots and zero evaluation of `q = 0` arguments).
- Proves:
  1. `erasure_preserves_eval`: for every well-typed closed runtime term,
     evaluating before erasure and after erasing all `q = 0` binders/arguments
     produces simulation-related values with identical observable runtime values.
  2. `erased_arg_irrelevant`: replacing ANY `q = 0` argument at arbitrary nesting
     depth with ANY arbitrary term leaves both the erased term and its evaluated
     runtime value strictly invariant.
  3. `hasQType_zero_binder_unused`: bridges `HasQType` directly to
     `ClosureLinearity`'s saturated `countQTermUses` (`maxUses = 0`).
  4. `erasing_live_arg_rejected` and `erasing_live_binder_rejected`: paired
     negative controls proving the erasure well-formedness gate strictly rejects
     stripping any `q = 1` or `q = 2` live argument or binder.

Does not prove:
- Dependent type-level computation inside `QTy` (full dependent type soundness
  is mechanized separately in `MicroKernel.Model` and `MicroKernel.Checker`).
- Low-level machine calling-convention ABI layout after erasure.
-/

namespace MicroKernel

/-! ## QTT Types, Terms, and Saturated Usage Bridge to `ClosureLinearity` -/

/-- Simple QTT value and function types carrying `MicroKernel.Quantity` (`0`, `1`, `ω`). -/
inductive QTy where
  | unit
  | bit
  | int
  | pair (fst snd : QTy)
  | arrow (q : Quantity) (dom cod : QTy)
  deriving DecidableEq, Repr, BEq

/-- QTT-annotated de Bruijn terms with explicit multiplicity on lambdas and applications. -/
inductive QTerm where
  | var (idx : Nat)
  | star
  | bit (b : Bool)
  | int (n : Int)
  | add (lhs rhs : QTerm)
  | ifBit (cond zBranch oBranch : QTerm)
  | pair (fst snd : QTerm)
  | fst (target : QTerm)
  | snd (target : QTerm)
  | lam (q : Quantity) (domTy : QTy) (body : QTerm)
  | app (q : Quantity) (fn arg : QTerm)
  deriving DecidableEq, Repr, BEq

/-- QTT typing context: each entry pairs its `Quantity` (`0`, `1`, `ω`) with its `QTy`. -/
abbrev QCtx := List (Quantity × QTy)

/-- Extract the quantity mask of a QTT context. -/
def ctxQtys (Γ : QCtx) : List Quantity :=
  Γ.map Prod.fst

/--
Saturated `{0, 1, 2}` computational usage counter over `QTerm` reusing
`UsageCount.combineSat` and `UsageCount.scaleManySat` from `ClosureLinearity.lean`:
- `.app .zero fn _` does NOT count the erased argument computationally.
- `.lam _ _ body` scales captured outer uses via `UsageCount.scaleManySat`.
-/
def countQTermUses (subject : QTerm) (targetIdx : Nat) : UsageCount :=
  match subject with
  | .var i =>
      if i == targetIdx then { minUses := 1, maxUses := 1 }
      else { minUses := 0, maxUses := 0 }
  | .star | .bit _ | .int _ => { minUses := 0, maxUses := 0 }
  | .add l r =>
      UsageCount.combineSat (countQTermUses l targetIdx) (countQTermUses r targetIdx)
  | .ifBit c z o =>
      let zs := countQTermUses z targetIdx
      let os := countQTermUses o targetIdx
      let branches : UsageCount := {
        minUses := Nat.min zs.minUses os.minUses
        maxUses := Nat.max zs.maxUses os.maxUses
      }
      UsageCount.combineSat branches (countQTermUses c targetIdx)
  | .pair a b =>
      UsageCount.combineSat (countQTermUses a targetIdx) (countQTermUses b targetIdx)
  | .fst t => countQTermUses t targetIdx
  | .snd t => countQTermUses t targetIdx
  | .lam _ _ body =>
      let inner := countQTermUses body (targetIdx + 1)
      if inner.maxUses == 0 then inner else UsageCount.scaleManySat inner
  | .app .zero fn _ =>
      countQTermUses fn targetIdx
  | .app .one fn arg =>
      UsageCount.combineSat (countQTermUses fn targetIdx) (countQTermUses arg targetIdx)
  | .app .many fn arg =>
      UsageCount.combineSat (countQTermUses fn targetIdx) (countQTermUses arg targetIdx)

/-- Saturated QTT binder check mirroring `checkClosureLinearity` from `ClosureLinearity.lean`. -/
def checkQTermBinderUsage (q : Quantity) (body : QTerm) : Bool :=
  match q with
  | .many => true
  | .zero => (countQTermUses body 0).maxUses == 0
  | .one =>
      let u := countQTermUses body 0
      u.minUses == 1 && u.maxUses == 1

/-- Scale a context by `0` when typing erased (`q = 0`) arguments (permitting erased variables). -/
def makeErasedCtx (Γ : QCtx) : QCtx :=
  Γ.map (fun (_, A) => (.many, A))

/-- Declarative QTT typing judgment enforcing `q = 0` non-computational discipline and linearity. -/
inductive HasQType : QCtx → QTerm → QTy → Prop where
  | var {Γ idx q A} :
      Γ[idx]? = some (q, A) →
      q ≠ .zero →
      HasQType Γ (.var idx) A
  | star {Γ} :
      HasQType Γ .star .unit
  | bit {Γ} (b : Bool) :
      HasQType Γ (.bit b) .bit
  | int {Γ} (n : Int) :
      HasQType Γ (.int n) .int
  | add {Γ l r} :
      HasQType Γ l .int →
      HasQType Γ r .int →
      HasQType Γ (.add l r) .int
  | ifBit {Γ c z o A} :
      HasQType Γ c .bit →
      HasQType Γ z A →
      HasQType Γ o A →
      HasQType Γ (.ifBit c z o) A
  | pair {Γ a b A B} :
      HasQType Γ a A →
      HasQType Γ b B →
      HasQType Γ (.pair a b) (.pair A B)
  | fst {Γ t A B} :
      HasQType Γ t (.pair A B) →
      HasQType Γ (.fst t) A
  | snd {Γ t A B} :
      HasQType Γ t (.pair A B) →
      HasQType Γ (.snd t) B
  | lam {Γ q A B body} :
      HasQType ((q, A) :: Γ) body B →
      checkQTermBinderUsage q body = true →
      HasQType Γ (.lam q A body) (.arrow q A B)
  | appZero {Γ fn arg A B} :
      HasQType Γ fn (.arrow .zero A B) →
      HasQType (makeErasedCtx Γ) arg A →
      HasQType Γ (.app .zero fn arg) B
  | appLive {Γ q fn arg A B} :
      q ≠ .zero →
      HasQType Γ fn (.arrow q A B) →
      HasQType Γ arg A →
      HasQType Γ (.app q fn arg) B

/-! ## Erased Runtime AST and Erasure Transformation -/

/-- Runtime AST after stripping ALL `q = 0` binders and ALL `q = 0` arguments. -/
inductive ErasedTerm where
  | var (idx : Nat)
  | star
  | bit (b : Bool)
  | int (n : Int)
  | add (lhs rhs : ErasedTerm)
  | ifBit (cond zBranch oBranch : ErasedTerm)
  | pair (fst snd : ErasedTerm)
  | fst (target : ErasedTerm)
  | snd (target : ErasedTerm)
  | thunk (body : ErasedTerm)
  | force (fn : ErasedTerm)
  | lam (body : ErasedTerm)
  | app (fn arg : ErasedTerm)
  deriving DecidableEq, Repr, BEq

/-- Compress de Bruijn index `idx` by dropping all `q = .zero` entries before `idx` in `qs`. -/
def erasedIndex : List Quantity → Nat → Nat
  | [], i => i
  | .zero :: rest, 0 => erasedIndex rest 0
  | .zero :: rest, i + 1 => erasedIndex rest i
  | .one :: _, 0 => 0
  | .one :: rest, i + 1 => erasedIndex rest i + 1
  | .many :: _, 0 => 0
  | .many :: rest, i + 1 => erasedIndex rest i + 1

/--
Runtime QTT erasure pass:
- Strips every `q = .zero` lambda binder into a zero-binder `.thunk`.
- Strips every `q = .zero` application argument completely into `.force (eraseTerm qs fn)`.
- Remaps every live variable via `erasedIndex qs i`.
-/
def eraseTerm (qs : List Quantity) : QTerm → ErasedTerm
  | .var i => .var (erasedIndex qs i)
  | .star => .star
  | .bit b => .bit b
  | .int n => .int n
  | .add l r => .add (eraseTerm qs l) (eraseTerm qs r)
  | .ifBit c z o => .ifBit (eraseTerm qs c) (eraseTerm qs z) (eraseTerm qs o)
  | .pair a b => .pair (eraseTerm qs a) (eraseTerm qs b)
  | .fst t => .fst (eraseTerm qs t)
  | .snd t => .snd (eraseTerm qs t)
  | .lam .zero _ body => .thunk (eraseTerm (.zero :: qs) body)
  | .lam .one _ body => .lam (eraseTerm (.one :: qs) body)
  | .lam .many _ body => .lam (eraseTerm (.many :: qs) body)
  | .app .zero fn _ => .force (eraseTerm qs fn)
  | .app .one fn arg => .app (eraseTerm qs fn) (eraseTerm qs arg)
  | .app .many fn arg => .app (eraseTerm qs fn) (eraseTerm qs arg)

/--
Erasure well-formedness gate (`validateErasurePlan`):
Verifies that a candidate `ErasedTerm` respects QTT quantities at every binder
and application site, strictly REJECTING any attempt to strip a `q = 1` or
`q = 2` live argument or binder or reference a `q = 0` variable computationally.
-/
def validateErasurePlan (qs : List Quantity) : QTerm → ErasedTerm → Bool
  | .var i, .var j =>
      match qs[i]? with
      | some .one => j == erasedIndex qs i
      | some .many => j == erasedIndex qs i
      | _ => false
  | .star, .star => true
  | .bit b₁, .bit b₂ => b₁ == b₂
  | .int n₁, .int n₂ => n₁ == n₂
  | .add l r, .add l' r' =>
      validateErasurePlan qs l l' && validateErasurePlan qs r r'
  | .ifBit c z o, .ifBit c' z' o' =>
      validateErasurePlan qs c c' &&
        validateErasurePlan qs z z' &&
        validateErasurePlan qs o o'
  | .pair a b, .pair a' b' =>
      validateErasurePlan qs a a' && validateErasurePlan qs b b'
  | .fst t, .fst t' => validateErasurePlan qs t t'
  | .snd t, .snd t' => validateErasurePlan qs t t'
  | .lam .zero _ body, .thunk body' =>
      checkQTermBinderUsage .zero body && validateErasurePlan (.zero :: qs) body body'
  | .lam .one _ body, .lam body' =>
      checkQTermBinderUsage .one body && validateErasurePlan (.one :: qs) body body'
  | .lam .many _ body, .lam body' =>
      validateErasurePlan (.many :: qs) body body'
  | .app .zero fn _, .force fn' =>
      validateErasurePlan qs fn fn'
  | .app .one fn arg, .app fn' arg' =>
      validateErasurePlan qs fn fn' && validateErasurePlan qs arg arg'
  | .app .many fn arg, .app fn' arg' =>
      validateErasurePlan qs fn fn' && validateErasurePlan qs arg arg'
  | _, _ => false

/-! ## Pre-Erasure vs Post-Erasure Evaluation and Observable Values -/

/-- Ground observable runtime values shared identically between pre- and post-erasure semantics. -/
inductive ObsVal where
  | star
  | bit (b : Bool)
  | int (n : Int)
  | pair (fst snd : ObsVal)
  deriving DecidableEq, Repr, BEq

/-- Runtime evaluation errors. -/
inductive QEvalError where
  | outOfFuel
  | unboundVar
  | typeError
  deriving DecidableEq, Repr, BEq

/-- Pre-erasure runtime values (retaining `q = 0` closures and environment slots). -/
inductive FullVal where
  | vStar
  | vBit (b : Bool)
  | vInt (n : Int)
  | vPair (fst snd : FullVal)
  | vClos (q : Quantity) (env : List FullVal) (body : QTerm)
  deriving Repr

/-- Post-erasure runtime values (zero `q = 0` environment entries, zero-arg thunks). -/
inductive ErasedVal where
  | vStar
  | vBit (b : Bool)
  | vInt (n : Int)
  | vPair (fst snd : ErasedVal)
  | vThunkClos (env : List ErasedVal) (body : ErasedTerm)
  | vLamClos (env : List ErasedVal) (body : ErasedTerm)
  deriving Repr

/-- Extract ground observable value from a pre-erasure value (`none` for closures). -/
def FullVal.toObs : FullVal → Option ObsVal
  | .vStar => some .star
  | .vBit b => some (.bit b)
  | .vInt n => some (.int n)
  | .vPair a b =>
      match a.toObs, b.toObs with
      | some oa, some ob => some (.pair oa ob)
      | _, _ => none
  | .vClos _ _ _ => none

/-- Extract ground observable value from a post-erasure value (`none` for closures). -/
def ErasedVal.toObs : ErasedVal → Option ObsVal
  | .vStar => some .star
  | .vBit b => some (.bit b)
  | .vInt n => some (.int n)
  | .vPair a b =>
      match a.toObs, b.toObs with
      | some oa, some ob => some (.pair oa ob)
      | _, _ => none
  | .vThunkClos _ _ => none
  | .vLamClos _ _ => none

/-- Pre-erasure fuel-bounded evaluator (evaluates and binds ALL arguments including `q = 0`). -/
def evalFull : Nat → List FullVal → QTerm → Except QEvalError FullVal
  | 0, _, _ => .error .outOfFuel
  | fuel + 1, env, t =>
      match t with
      | .var i =>
          match env[i]? with
          | some v => .ok v
          | none => .error .unboundVar
      | .star => .ok .vStar
      | .bit b => .ok (.vBit b)
      | .int n => .ok (.vInt n)
      | .add l r =>
          match evalFull fuel env l with
          | .error err => .error err
          | .ok vl =>
              match evalFull fuel env r with
              | .error err => .error err
              | .ok vr =>
                  match vl, vr with
                  | .vInt a, .vInt b => .ok (.vInt (a + b))
                  | _, _ => .error .typeError
      | .ifBit c z o =>
          match evalFull fuel env c with
          | .error err => .error err
          | .ok vc =>
              match vc with
              | .vBit false => evalFull fuel env z
              | .vBit true => evalFull fuel env o
              | _ => .error .typeError
      | .pair a b =>
          match evalFull fuel env a with
          | .error err => .error err
          | .ok va =>
              match evalFull fuel env b with
              | .error err => .error err
              | .ok vb => .ok (.vPair va vb)
      | .fst p =>
          match evalFull fuel env p with
          | .error err => .error err
          | .ok vp =>
              match vp with
              | .vPair va _ => .ok va
              | _ => .error .typeError
      | .snd p =>
          match evalFull fuel env p with
          | .error err => .error err
          | .ok vp =>
              match vp with
              | .vPair _ vb => .ok vb
              | _ => .error .typeError
      | .lam q _ body => .ok (.vClos q env body)
      | .app q fn arg =>
          match evalFull fuel env fn with
          | .error err => .error err
          | .ok vFn =>
              match vFn with
              | .vClos qLam closEnv body =>
                  if q == qLam then
                    match evalFull fuel env arg with
                    | .error err => .error err
                    | .ok vArg => evalFull fuel (vArg :: closEnv) body
                  else
                    .error .typeError
              | _ => .error .typeError

/-- Post-erasure fuel-bounded evaluator (zero `q = 0` arguments or environment bindings). -/
def evalErased : Nat → List ErasedVal → ErasedTerm → Except QEvalError ErasedVal
  | 0, _, _ => .error .outOfFuel
  | fuel + 1, env, t =>
      match t with
      | .var i =>
          match env[i]? with
          | some v => .ok v
          | none => .error .unboundVar
      | .star => .ok .vStar
      | .bit b => .ok (.vBit b)
      | .int n => .ok (.vInt n)
      | .add l r =>
          match evalErased fuel env l with
          | .error err => .error err
          | .ok vl =>
              match evalErased fuel env r with
              | .error err => .error err
              | .ok vr =>
                  match vl, vr with
                  | .vInt a, .vInt b => .ok (.vInt (a + b))
                  | _, _ => .error .typeError
      | .ifBit c z o =>
          match evalErased fuel env c with
          | .error err => .error err
          | .ok vc =>
              match vc with
              | .vBit false => evalErased fuel env z
              | .vBit true => evalErased fuel env o
              | _ => .error .typeError
      | .pair a b =>
          match evalErased fuel env a with
          | .error err => .error err
          | .ok va =>
              match evalErased fuel env b with
              | .error err => .error err
              | .ok vb => .ok (.vPair va vb)
      | .fst p =>
          match evalErased fuel env p with
          | .error err => .error err
          | .ok vp =>
              match vp with
              | .vPair va _ => .ok va
              | _ => .error .typeError
      | .snd p =>
          match evalErased fuel env p with
          | .error err => .error err
          | .ok vp =>
              match vp with
              | .vPair _ vb => .ok vb
              | _ => .error .typeError
      | .thunk body => .ok (.vThunkClos env body)
      | .force fn =>
          match evalErased fuel env fn with
          | .error err => .error err
          | .ok vFn =>
              match vFn with
              | .vThunkClos closEnv body => evalErased fuel closEnv body
              | _ => .error .typeError
      | .lam body => .ok (.vLamClos env body)
      | .app fn arg =>
          match evalErased fuel env fn with
          | .error err => .error err
          | .ok vFn =>
              match vFn with
              | .vLamClos closEnv body =>
                  match evalErased fuel env arg with
                  | .error err => .error err
                  | .ok vArg => evalErased fuel (vArg :: closEnv) body
              | _ => .error .typeError

/-! ## Structural Simulation Relation (`EnvSim` / `ValSim`) and Erased-Arg Congruence -/

mutual
  /--
  Environment simulation relating a full environment `fv` (with all `q = 0`
  and live bindings) to an erased environment `ev` (live bindings only).
  -/
  inductive EnvSim : QCtx → List FullVal → List ErasedVal → Prop where
    | nil : EnvSim [] [] []
    | consZero {Γ A v fv ev} :
        EnvSim Γ fv ev →
        EnvSim ((.zero, A) :: Γ) (v :: fv) ev
    | consLive {Γ q A v v' fv ev} :
        q ≠ .zero →
        ValSim A v v' →
        EnvSim Γ fv ev →
        EnvSim ((q, A) :: Γ) (v :: fv) (v' :: ev)

  /-- Value simulation indexed by `QTy` connecting pre- and post-erasure values. -/
  inductive ValSim : QTy → FullVal → ErasedVal → Prop where
    | star : ValSim .unit .vStar .vStar
    | bit (b : Bool) : ValSim .bit (.vBit b) (.vBit b)
    | int (n : Int) : ValSim .int (.vInt n) (.vInt n)
    | pair {A B a b a' b'} :
        ValSim A a a' →
        ValSim B b b' →
        ValSim (.pair A B) (.vPair a b) (.vPair a' b')
    | closZero {Γ A B fv ev body} :
        EnvSim Γ fv ev →
        HasQType ((.zero, A) :: Γ) body B →
        ValSim (.arrow .zero A B)
          (.vClos .zero fv body)
          (.vThunkClos ev (eraseTerm (.zero :: ctxQtys Γ) body))
    | closLive {Γ q A B fv ev body} :
        q ≠ .zero →
        EnvSim Γ fv ev →
        HasQType ((q, A) :: Γ) body B →
        ValSim (.arrow q A B)
          (.vClos q fv body)
          (.vLamClos ev (eraseTerm (q :: ctxQtys Γ) body))
end

/--
Congruence relation equating two `QTerm`s that agree everywhere EXCEPT inside
`q = 0` erased argument positions (at arbitrary nesting depth).
-/
inductive SameModuloErased : QTerm → QTerm → Prop where
  | var (i : Nat) : SameModuloErased (.var i) (.var i)
  | star : SameModuloErased .star .star
  | bit (b : Bool) : SameModuloErased (.bit b) (.bit b)
  | int (n : Int) : SameModuloErased (.int n) (.int n)
  | add {l₁ l₂ r₁ r₂} :
      SameModuloErased l₁ l₂ → SameModuloErased r₁ r₂ →
      SameModuloErased (.add l₁ r₁) (.add l₂ r₂)
  | ifBit {c₁ c₂ z₁ z₂ o₁ o₂} :
      SameModuloErased c₁ c₂ → SameModuloErased z₁ z₂ → SameModuloErased o₁ o₂ →
      SameModuloErased (.ifBit c₁ z₁ o₁) (.ifBit c₂ z₂ o₂)
  | pair {a₁ a₂ b₁ b₂} :
      SameModuloErased a₁ a₂ → SameModuloErased b₁ b₂ →
      SameModuloErased (.pair a₁ b₁) (.pair a₂ b₂)
  | fst {t₁ t₂} :
      SameModuloErased t₁ t₂ → SameModuloErased (.fst t₁) (.fst t₂)
  | snd {t₁ t₂} :
      SameModuloErased t₁ t₂ → SameModuloErased (.snd t₁) (.snd t₂)
  | lam (q : Quantity) (domTy : QTy) {b₁ b₂} :
      SameModuloErased b₁ b₂ → SameModuloErased (.lam q domTy b₁) (.lam q domTy b₂)
  | appZero {fn₁ fn₂} (arg₁ arg₂ : QTerm) :
      SameModuloErased fn₁ fn₂ →
      SameModuloErased (.app .zero fn₁ arg₁) (.app .zero fn₂ arg₂)
  | appLive {q : Quantity} {fn₁ fn₂ arg₁ arg₂} :
      q ≠ .zero →
      SameModuloErased fn₁ fn₂ → SameModuloErased arg₁ arg₂ →
      SameModuloErased (.app q fn₁ arg₁) (.app q fn₂ arg₂)

/-! ## Private Helper Lemmas -/

private theorem valSim_toObs : {A : QTy} → {v : FullVal} → {v' : ErasedVal} →
    ValSim A v v' → v.toObs = v'.toObs
  | _, _, _, .star => rfl
  | _, _, _, .bit _ => rfl
  | _, _, _, .int _ => rfl
  | _, _, _, .pair ha hb => by
      simp only [FullVal.toObs, ErasedVal.toObs, valSim_toObs ha, valSim_toObs hb]
  | _, _, _, .closZero _ _ => rfl
  | _, _, _, .closLive _ _ _ => rfl

private theorem envSim_lookup :
    {Γ : QCtx} → {fv : List FullVal} → {ev : List ErasedVal} →
    {idx : Nat} → {q : Quantity} → {A : QTy} → {v : FullVal} →
    EnvSim Γ fv ev →
    Γ[idx]? = some (q, A) →
    q ≠ .zero →
    fv[idx]? = some v →
    ∃ v', ev[erasedIndex (ctxQtys Γ) idx]? = some v' ∧ ValSim A v v'
  | _, _, _, _, _, _, _, .nil, hCtx, _, _ => nomatch hCtx
  | _, _, _, 0, _, _, _, .consZero _, hCtx, hq, _ => by
      simp only [List.getElem?_cons_zero, Option.some.injEq, Prod.mk.injEq] at hCtx
      exact False.elim (hq hCtx.1.symm)
  | _, _, _, k + 1, _, _, _, .consZero hRest, hCtx, hq, hVal => by
      simp only [List.getElem?_cons_succ] at hCtx hVal
      simp only [ctxQtys, List.map_cons, erasedIndex]
      exact envSim_lookup hRest hCtx hq hVal
  | _, _, _, 0, _, _, _, @EnvSim.consLive _ qHd _ _ _ _ _ hq' hSim _, hCtx, _, hVal => by
      simp only [List.getElem?_cons_zero, Option.some.injEq, Prod.mk.injEq] at hCtx hVal
      rcases hCtx with ⟨_, rfl⟩
      subst hVal
      cases qHd with
      | zero => exact False.elim (hq' rfl)
      | one => exact ⟨_, rfl, hSim⟩
      | many => exact ⟨_, rfl, hSim⟩
  | _, _, _, k + 1, _, _, _, @EnvSim.consLive _ qHd _ _ _ _ _ hq' _ hRest, hCtx, hq, hVal => by
      simp only [List.getElem?_cons_succ] at hCtx hVal
      cases qHd with
      | zero => exact False.elim (hq' rfl)
      | one =>
          simp only [ctxQtys, List.map_cons, erasedIndex, List.getElem?_cons_succ]
          exact envSim_lookup hRest hCtx hq hVal
      | many =>
          simp only [ctxQtys, List.map_cons, erasedIndex, List.getElem?_cons_succ]
          exact envSim_lookup hRest hCtx hq hVal

private theorem quantity_beq_self (q : Quantity) : (q == q) = true := by
  cases q <;> rfl

private theorem combineSat_zero {a b : UsageCount}
    (ha : a.maxUses = 0) (hb : b.maxUses = 0) :
    (UsageCount.combineSat a b).maxUses = 0 := by
  unfold UsageCount.combineSat satTwo
  rw [ha, hb]
  rfl

private theorem hasQType_zero_slot_unused {Γ : QCtx} {t : QTerm} {A : QTy}
    (hTy : HasQType Γ t A) :
    ∀ idx B, Γ[idx]? = some (.zero, B) → (countQTermUses t idx).maxUses = 0 := by
  induction hTy with
  | @var Γ' idx' q' A' hget hq =>
      intro idx B hzero
      simp only [countQTermUses]
      by_cases heq : (idx' == idx) = true
      · have hIdx : idx' = idx := beq_iff_eq.mp heq
        subst hIdx
        rw [hget] at hzero
        cases hzero
        exact False.elim (hq rfl)
      · simp only [heq, Bool.false_eq_true, ↓reduceIte]
  | star => intro _ _ _; rfl
  | bit _ => intro _ _ _; rfl
  | int _ => intro _ _ _; rfl
  | add _ _ ihl ihr =>
      intro idx B hzero
      exact combineSat_zero (ihl idx B hzero) (ihr idx B hzero)
  | @ifBit _ c z o _ _ _ _ ihc ihz iho =>
      intro idx B hzero
      simp only [countQTermUses]
      have hz := ihz idx B hzero
      have ho := iho idx B hzero
      have hc := ihc idx B hzero
      unfold UsageCount.combineSat satTwo
      dsimp only
      rw [hz, ho, hc]
      rfl
  | pair _ _ iha ihb =>
      intro idx B hzero
      exact combineSat_zero (iha idx B hzero) (ihb idx B hzero)
  | fst _ ih =>
      intro idx B hzero
      exact ih idx B hzero
  | snd _ ih =>
      intro idx B hzero
      exact ih idx B hzero
  | @lam _ _ _ _ body _ _ ih =>
      intro idx B hzero
      simp only [countQTermUses]
      have hInner : (countQTermUses body (idx + 1)).maxUses = 0 := ih (idx + 1) B hzero
      simp only [hInner, beq_self_eq_true, ↓reduceIte]
  | appZero _ _ ihFn _ =>
      intro idx B hzero
      exact ihFn idx B hzero
  | @appLive _ q' _ _ _ _ hq _ _ ihFn ihArg =>
      intro idx B hzero
      cases q' with
      | zero => exact False.elim (hq rfl)
      | one => exact combineSat_zero (ihFn idx B hzero) (ihArg idx B hzero)
      | many => exact combineSat_zero (ihFn idx B hzero) (ihArg idx B hzero)

private theorem erasure_preserves_eval_gen :
    ∀ (fuel : Nat) (Γ : QCtx) (t : QTerm) (A : QTy)
      (fv : List FullVal) (ev : List ErasedVal) (v : FullVal),
      HasQType Γ t A →
      EnvSim Γ fv ev →
      evalFull fuel fv t = .ok v →
      ∃ v', evalErased fuel ev (eraseTerm (ctxQtys Γ) t) = .ok v' ∧ ValSim A v v' := by
  intro fuel
  induction fuel with
  | zero =>
      intro _ _ _ _ _ _ _ _ heval
      cases heval
  | succ k ih =>
      intro Γ t A fv ev v hTy hEnv heval
      cases hTy with
      | @var _ idx q _ hget hq =>
          simp only [evalFull] at heval
          cases hv : fv[idx]? with
          | none => simp only [hv] at heval; cases heval
          | some val =>
              simp only [hv, Except.ok.injEq] at heval
              subst heval
              rcases envSim_lookup hEnv hget hq hv with ⟨v', hv', hSim⟩
              refine ⟨v', ?_, hSim⟩
              simp only [eraseTerm, evalErased, hv']
      | star =>
          simp only [evalFull, Except.ok.injEq] at heval
          subst heval
          exact ⟨.vStar, rfl, .star⟩
      | bit b =>
          simp only [evalFull, Except.ok.injEq] at heval
          subst heval
          exact ⟨.vBit b, rfl, .bit b⟩
      | int n =>
          simp only [evalFull, Except.ok.injEq] at heval
          subst heval
          exact ⟨.vInt n, rfl, .int n⟩
      | @add _ l r hl hr =>
          simp only [evalFull] at heval
          cases hvl : evalFull k fv l with
          | error _ => simp only [hvl] at heval; cases heval
          | ok vl =>
              simp only [hvl] at heval
              cases hvr : evalFull k fv r with
              | error _ => simp only [hvr] at heval; cases heval
              | ok vr =>
                  simp only [hvr] at heval
                  rcases ih Γ l .int fv ev vl hl hEnv hvl with ⟨vl', hvl', hSimL⟩
                  rcases ih Γ r .int fv ev vr hr hEnv hvr with ⟨vr', hvr', hSimR⟩
                  cases hSimL
                  cases hSimR
                  simp only [Except.ok.injEq] at heval
                  subst heval
                  refine ⟨.vInt _, ?_, .int _⟩
                  simp only [eraseTerm, evalErased, hvl', hvr']
      | @ifBit _ c z o _ hc hz ho =>
          simp only [evalFull] at heval
          cases hvc : evalFull k fv c with
          | error _ => simp only [hvc] at heval; cases heval
          | ok vc =>
              simp only [hvc] at heval
              rcases ih Γ c .bit fv ev vc hc hEnv hvc with ⟨vc', hvc', hSimC⟩
              cases hSimC with
              | bit b =>
                  cases b with
                  | false =>
                      rcases ih Γ z A fv ev v hz hEnv heval with ⟨v', hv', hSimV⟩
                      refine ⟨v', ?_, hSimV⟩
                      simp only [eraseTerm, evalErased, hvc', hv']
                  | true =>
                      rcases ih Γ o A fv ev v ho hEnv heval with ⟨v', hv', hSimV⟩
                      refine ⟨v', ?_, hSimV⟩
                      simp only [eraseTerm, evalErased, hvc', hv']
      | @pair _ a b tA tB ha hb =>
          simp only [evalFull] at heval
          cases hva : evalFull k fv a with
          | error _ => simp only [hva] at heval; cases heval
          | ok va =>
              simp only [hva] at heval
              cases hvb : evalFull k fv b with
              | error _ => simp only [hvb] at heval; cases heval
              | ok vb =>
                  simp only [hvb, Except.ok.injEq] at heval
                  subst heval
                  rcases ih Γ a tA fv ev va ha hEnv hva with ⟨va', hva', hSimA⟩
                  rcases ih Γ b tB fv ev vb hb hEnv hvb with ⟨vb', hvb', hSimB⟩
                  refine ⟨.vPair va' vb', ?_, .pair hSimA hSimB⟩
                  simp only [eraseTerm, evalErased, hva', hvb']
      | @fst _ p _ tB hp =>
          simp only [evalFull] at heval
          cases hvp : evalFull k fv p with
          | error _ => simp only [hvp] at heval; cases heval
          | ok vp =>
              simp only [hvp] at heval
              rcases ih Γ p (.pair A tB) fv ev vp hp hEnv hvp with ⟨vp', hvp', hSimP⟩
              cases hSimP with
              | pair hSimA _ =>
                  simp only [Except.ok.injEq] at heval
                  subst heval
                  refine ⟨_, ?_, hSimA⟩
                  simp only [eraseTerm, evalErased, hvp']
      | @snd _ p tA _ hp =>
          simp only [evalFull] at heval
          cases hvp : evalFull k fv p with
          | error _ => simp only [hvp] at heval; cases heval
          | ok vp =>
              simp only [hvp] at heval
              rcases ih Γ p (.pair tA A) fv ev vp hp hEnv hvp with ⟨vp', hvp', hSimP⟩
              cases hSimP with
              | pair _ hSimB =>
                  simp only [Except.ok.injEq] at heval
                  subst heval
                  refine ⟨_, ?_, hSimB⟩
                  simp only [eraseTerm, evalErased, hvp']
      | @lam _ q domTy _ body hBody _ =>
          simp only [evalFull, Except.ok.injEq] at heval
          subst heval
          cases q with
          | zero =>
              exact ⟨.vThunkClos ev (eraseTerm (.zero :: ctxQtys Γ) body), rfl,
                .closZero hEnv hBody⟩
          | one =>
              exact ⟨.vLamClos ev (eraseTerm (.one :: ctxQtys Γ) body), rfl,
                .closLive (by decide) hEnv hBody⟩
          | many =>
              exact ⟨.vLamClos ev (eraseTerm (.many :: ctxQtys Γ) body), rfl,
                .closLive (by decide) hEnv hBody⟩
      | @appZero _ fn arg domTy _ hFn _ =>
          simp only [evalFull] at heval
          cases hvFn : evalFull k fv fn with
          | error _ => simp only [hvFn] at heval; cases heval
          | ok vFn =>
              simp only [hvFn] at heval
              rcases ih Γ fn (.arrow .zero domTy A) fv ev vFn hFn hEnv hvFn with
                ⟨vFn', hvFn', hSimFn⟩
              cases hSimFn with
              | @closZero Γ' _ _ closEnv closEv body hClosEnv hBodyTy =>
                  simp only [quantity_beq_self, ↓reduceIte] at heval
                  cases hvArg : evalFull k fv arg with
                  | error _ => simp only [hvArg] at heval; cases heval
                  | ok vArg =>
                      simp only [hvArg] at heval
                      have hExtEnv : EnvSim ((.zero, domTy) :: Γ') (vArg :: closEnv) closEv :=
                        .consZero hClosEnv
                      rcases ih ((.zero, domTy) :: Γ') body A (vArg :: closEnv) closEv v
                        hBodyTy hExtEnv heval with ⟨v', hv', hSimV⟩
                      refine ⟨v', ?_, hSimV⟩
                      simp only [eraseTerm, evalErased, hvFn']
                      exact hv'
              | closLive hq' _ _ =>
                  exact False.elim (hq' rfl)
      | @appLive _ q fn arg domTy _ hq hFn hArg =>
          simp only [evalFull] at heval
          cases hvFn : evalFull k fv fn with
          | error _ => simp only [hvFn] at heval; cases heval
          | ok vFn =>
              simp only [hvFn] at heval
              rcases ih Γ fn (.arrow q domTy A) fv ev vFn hFn hEnv hvFn with
                ⟨vFn', hvFn', hSimFn⟩
              cases hSimFn with
              | closZero _ _ =>
                  exact False.elim (hq rfl)
              | @closLive Γ' _ _ _ closEnv closEv body _ hClosEnv hBodyTy =>
                  simp only [quantity_beq_self, ↓reduceIte] at heval
                  cases hvArg : evalFull k fv arg with
                  | error _ => simp only [hvArg] at heval; cases heval
                  | ok vArg =>
                      simp only [hvArg] at heval
                      rcases ih Γ arg domTy fv ev vArg hArg hEnv hvArg with
                        ⟨vArg', hvArg', hSimArg⟩
                      have hExtEnv : EnvSim ((q, domTy) :: Γ') (vArg :: closEnv) (vArg' :: closEv) :=
                        .consLive hq hSimArg hClosEnv
                      rcases ih ((q, domTy) :: Γ') body A (vArg :: closEnv) (vArg' :: closEv) v
                        hBodyTy hExtEnv heval with ⟨v', hv', hSimV⟩
                      cases q with
                      | zero => exact False.elim (hq rfl)
                      | one =>
                          refine ⟨v', ?_, hSimV⟩
                          simp only [eraseTerm, evalErased, hvFn', hvArg']
                          exact hv'
                      | many =>
                          refine ⟨v', ?_, hSimV⟩
                          simp only [eraseTerm, evalErased, hvFn', hvArg']
                          exact hv'

private theorem sameModuloErased_erase_eq {t₁ t₂ : QTerm}
    (h : SameModuloErased t₁ t₂) :
    ∀ qs, eraseTerm qs t₁ = eraseTerm qs t₂ := by
  induction h with
  | var _ => intro _; rfl
  | star => intro _; rfl
  | bit _ => intro _; rfl
  | int _ => intro _; rfl
  | add _ _ ihl ihr => intro qs; simp only [eraseTerm, ihl qs, ihr qs]
  | ifBit _ _ _ ihc ihz iho => intro qs; simp only [eraseTerm, ihc qs, ihz qs, iho qs]
  | pair _ _ iha ihb => intro qs; simp only [eraseTerm, iha qs, ihb qs]
  | fst _ ih => intro qs; simp only [eraseTerm, ih qs]
  | snd _ ih => intro qs; simp only [eraseTerm, ih qs]
  | lam q _ _ ih =>
      intro qs
      cases q <;> simp only [eraseTerm, ih]
  | appZero _ _ _ ih =>
      intro qs
      simp only [eraseTerm, ih qs]
  | @appLive q _ _ _ _ hq _ _ ihf iha =>
      intro qs
      cases q with
      | zero => exact False.elim (hq rfl)
      | one => simp only [eraseTerm, ihf qs, iha qs]
      | many => simp only [eraseTerm, ihf qs, iha qs]

/-! ## Bounded Public Headline Theorems -/

/--
**QTT Runtime Erasure Soundness (`erasure_preserves_eval`)**:
For every closed well-typed runtime term `HasQType [] t A` and every fuel bound,
if pre-erasure evaluation (`evalFull`, carrying all `q = 0` binders and arguments)
produces value `v`, then post-erasure evaluation (`evalErased`, after stripping
every `q = 0` binder and argument) produces a simulation-related value `v'` with
the exact same observable ground runtime value (`v.toObs = v'.toObs`).
-/
theorem erasure_preserves_eval {t : QTerm} {A : QTy} {fuel : Nat} {v : FullVal}
    (hTy : HasQType [] t A)
    (heval : evalFull fuel [] t = .ok v) :
    ∃ v',
      evalErased fuel [] (eraseTerm [] t) = .ok v' ∧
        ValSim A v v' ∧
        v.toObs = v'.toObs := by
  rcases erasure_preserves_eval_gen fuel [] t A [] [] v hTy .nil heval with ⟨v', hv', hSim⟩
  exact ⟨v', hv', hSim, valSim_toObs hSim⟩

/--
**Erased Argument Irrelevance (`erased_arg_irrelevant`)**:
Replacing ANY `q = 0` erased argument at arbitrary nesting depth with ANY
arbitrary term leaves BOTH the erased runtime term AND its evaluated runtime
value strictly invariant across all fuel bounds and environments.
-/
theorem erased_arg_irrelevant {t₁ t₂ : QTerm}
    (hMod : SameModuloErased t₁ t₂) (qs : List Quantity)
    (fuel : Nat) (env : List ErasedVal) :
    eraseTerm qs t₁ = eraseTerm qs t₂ ∧
      evalErased fuel env (eraseTerm qs t₁) = evalErased fuel env (eraseTerm qs t₂) := by
  have heq := sameModuloErased_erase_eq hMod qs
  exact ⟨heq, congrArg (evalErased fuel env) heq⟩

/--
**Bridge to `ClosureLinearity` Saturated `{0, 1, 2}` Usage Counter**:
Every well-typed `q = 0` binder body satisfies `(countQTermUses body 0).maxUses = 0`
under `ClosureLinearity`'s saturated `{0, 1, 2}` semiring arithmetic.
-/
theorem hasQType_zero_binder_unused {Γ : QCtx} {A B : QTy} {body : QTerm}
    (hBody : HasQType ((.zero, A) :: Γ) body B) :
    (countQTermUses body 0).maxUses = 0 :=
  hasQType_zero_slot_unused hBody 0 A rfl

/--
**Canonical Erasure Passes Well-Formedness Gate**:
For every well-typed term `HasQType Γ t A`, `eraseTerm (ctxQtys Γ) t` strictly
passes `validateErasurePlan`.
-/
theorem eraseTerm_passes_gate {Γ : QCtx} {t : QTerm} {A : QTy}
    (hTy : HasQType Γ t A) :
    validateErasurePlan (ctxQtys Γ) t (eraseTerm (ctxQtys Γ) t) = true := by
  induction hTy with
  | @var Γ idx q A hget hq =>
      simp only [eraseTerm, validateErasurePlan]
      have hmap : (ctxQtys Γ)[idx]? = some q := by
        unfold ctxQtys
        rw [List.getElem?_map, hget]
        rfl
      rw [hmap]
      cases q with
      | zero => exact False.elim (hq rfl)
      | one => simp only [beq_self_eq_true]
      | many => simp only [beq_self_eq_true]
  | star => rfl
  | bit _ => simp only [eraseTerm, validateErasurePlan, beq_self_eq_true]
  | int _ => simp only [eraseTerm, validateErasurePlan, beq_self_eq_true]
  | add _ _ ihl ihr =>
      simp only [eraseTerm, validateErasurePlan, ihl, ihr, Bool.and_self]
  | ifBit _ _ _ ihc ihz iho =>
      simp only [eraseTerm, validateErasurePlan, ihc, ihz, iho, Bool.and_self]
  | pair _ _ iha ihb =>
      simp only [eraseTerm, validateErasurePlan, iha, ihb, Bool.and_self]
  | fst _ ih => simp only [eraseTerm, validateErasurePlan, ih]
  | snd _ ih => simp only [eraseTerm, validateErasurePlan, ih]
  | @lam Γ q _ _ body _ huse ih =>
      cases q with
      | zero =>
          simp only [eraseTerm, validateErasurePlan, huse, Bool.true_and]
          exact ih
      | one =>
          simp only [eraseTerm, validateErasurePlan, huse, Bool.true_and]
          exact ih
      | many =>
          simp only [eraseTerm, validateErasurePlan]
          exact ih
  | appZero _ _ ihFn _ =>
      simp only [eraseTerm, validateErasurePlan]
      exact ihFn
  | @appLive Γ q _ _ _ _ hq _ _ ihFn ihArg =>
      cases q with
      | zero => exact False.elim (hq rfl)
      | one => simp only [eraseTerm, validateErasurePlan, ihFn, ihArg, Bool.and_self]
      | many => simp only [eraseTerm, validateErasurePlan, ihFn, ihArg, Bool.and_self]

/--
**Live Argument Erasure Refusal (Negative Control)**:
Attempting to strip a live `q = 1` or `q = 2` application argument by lowering
`.app q fn arg` to `.force fn'` is strictly rejected (`= false`) by
`validateErasurePlan`.
-/
theorem erasing_live_arg_rejected (qs : List Quantity) (q : Quantity)
    (hq : q ≠ .zero) (fn arg : QTerm) (fn' : ErasedTerm) :
    validateErasurePlan qs (.app q fn arg) (.force fn') = false := by
  cases q with
  | zero => exact False.elim (hq rfl)
  | one => rfl
  | many => rfl

/--
**Live Binder Erasure Refusal (Negative Control)**:
Attempting to strip a live `q = 1` or `q = 2` lambda binder by lowering
`.lam q domTy body` to `.thunk body'` is strictly rejected (`= false`) by
`validateErasurePlan`.
-/
theorem erasing_live_binder_rejected (qs : List Quantity) (q : Quantity)
    (hq : q ≠ .zero) (domTy : QTy) (body : QTerm) (body' : ErasedTerm) :
    validateErasurePlan qs (.lam q domTy body) (.thunk body') = false := by
  cases q with
  | zero => exact False.elim (hq rfl)
  | one => rfl
  | many => rfl

/-! ## Non-Vacuity and Paired Negative-Control Witnesses (`rfl`) -/

/-- Closed term `(\0 proof. \1 x. x + 1) @0 999 @1 41` whose `q = 0` arg is erased at runtime. -/
private def sampleErasedProofCall : QTerm :=
  .app .one
    (.app .zero
      (.lam .zero .int (.lam .one .int (.add (.var 0) (.int 1))))
      (.int 999))
    (.int 41)

/-- Same term with the `q = 0` erased proof argument swapped to `0`. -/
private def sampleErasedProofCallAlt : QTerm :=
  .app .one
    (.app .zero
      (.lam .zero .int (.lam .one .int (.add (.var 0) (.int 1))))
      (.int 0))
    (.int 41)

/-- Non-vacuity typing witness showing `HasQType` and `SameModuloErased` are inhabited. -/
theorem qtt_erasure_typing_witness :
    HasQType [] sampleErasedProofCall .int ∧
      SameModuloErased sampleErasedProofCall sampleErasedProofCallAlt := by
  constructor
  · exact .appLive (by decide)
      (.appZero
        (.lam
          (.lam
            (.add (.var rfl (by decide)) (.int 1))
            rfl)
          rfl)
        (.int 999))
      (.int 41)
  · exact .appLive (by decide)
      (.appZero (.int 999) (.int 0)
        (.lam .zero .int (.lam .one .int (.add (.var 0) (.int 1)))))
      (.int 41)

/-- Non-vacuity positive witness: pre-erasure and post-erasure both yield `ObsVal.int 42`. -/
theorem qtt_erasure_positive_witness :
    (match evalFull 10 [] sampleErasedProofCall with
      | .ok v => v.toObs = some (.int 42)
      | .error _ => False) ∧
    (match evalErased 10 [] (eraseTerm [] sampleErasedProofCall) with
      | .ok v' => v'.toObs = some (.int 42)
      | .error _ => False) ∧
    eraseTerm [] sampleErasedProofCall = eraseTerm [] sampleErasedProofCallAlt ∧
    validateErasurePlan [] sampleErasedProofCall (eraseTerm [] sampleErasedProofCall) = true :=
  ⟨rfl, rfl, rfl, rfl⟩

/-- Paired negative controls: stripping a `q = 1` or `q = 2` argument or binder is rejected. -/
theorem qtt_erasure_negative_controls :
    validateErasurePlan []
      (.app .one (.lam .one .int (.var 0)) (.int 7))
      (.force (.lam (.var 0))) = false ∧
    validateErasurePlan []
      (.app .many (.lam .many .int (.var 0)) (.int 7))
      (.force (.lam (.var 0))) = false ∧
    validateErasurePlan []
      (.lam .one .int (.var 0))
      (.thunk (.var 0)) = false ∧
    validateErasurePlan [.zero] (.var 0) (.var 0) = false :=
  ⟨rfl, rfl, rfl, rfl⟩

end MicroKernel
