/-!
# Row-Polymorphic Effect Specialization and Capability Non-Dropping Soundness

Scope:
- Formalizes row-polymorphic algebraic effect programs (`PolyEffStmt`) with
  explicit effect labels, required capability tokens (`CapToken`), scoped
  dynamic handlers (`handle`), and observable operation traces (`TraceEvent`),
  mirroring `deck/compiler/code/check/effects/layers.fate`.
- Formalizes compile-time zero-vtable effect monomorphization (`monomorphize`)
  producing specialized `MonoEffStmt` programs whose execution (`evalMono`)
  performs ONLY direct static calls with zero runtime handler stack or vtable
  dispatch.
- Proves:
  1. `mono_preserves_trace`: whenever `monomorphize` accepts a program under a
     handler row, zero-vtable monomorphized execution produces the exact same
     return value and ordered observable `TraceEvent` list as dynamic
     row-polymorphic dispatch.
  2. `mono_row_polymorphic_preservation`: a monomorphized specialization against
     `baseHandlers` preserves exact observable trace equivalence under ANY
     polymorphic tail row extension `baseHandlers ++ tailHandlers`.
  3. `mono_preserves_capabilities`: compile-time specialization NEVER drops any
     required ambient capability token from the effect row (exact equivalence of
     ambient capability sets) and every ambient capability is backed by a
     matching handler grant.
  4. `unhandled_effect_rejected` and `missing_capability_rejected`: paired
     negative controls proving that attempting to discharge an effect without a
     matching handler or without the required capability token is strictly
     rejected by both monomorphization and dynamic dispatch.

Does not prove:
- Multi-shot delimited continuations (`resume` called more than once): Fate's
  zero-vtable capability layer specialization models single-shot direct handler
  invocation.
- Concurrent interleaving of effect traces across parallel tasks (covered by
  DPOR model checking in the compiler test suite).
-/

namespace MicroKernel

/-! ## Effects, Capabilities, Handlers, and Observable Traces -/

abbrev EffectName := String
abbrev OpName := String
abbrev CapToken := String

/-- Deterministic handler operation rule (decidable, inspectable, zero FFI). -/
inductive HandlerRule where
  | addConst (k : Int)
  | mulConst (k : Int)
  | constVal (k : Int)
  | negate
  deriving DecidableEq, Repr, BEq

/-- Apply a handler operation rule to an integer argument. -/
def applyHandlerRule : HandlerRule → Int → Int
  | .addConst k, x => x + k
  | .mulConst k, x => x * k
  | .constVal k, _ => k
  | .negate, x => -x

/-- A concrete handler implementation authorized with a capability token. -/
structure HandlerImpl where
  handlerId : String
  effect : EffectName
  grantedCap : CapToken
  ops : List (OpName × HandlerRule)
  defaultRule : HandlerRule
  deriving DecidableEq, Repr, BEq

/-- Look up the operation rule for `op` in handler `h`. -/
def lookupHandlerRule : List (OpName × HandlerRule) → OpName → HandlerRule → HandlerRule
  | [], _, fallback => fallback
  | (name, rule) :: rest, target, fallback =>
      if name == target then rule else lookupHandlerRule rest target fallback

/-- Execute handler `h` on operation `op` with argument `arg`. -/
def runHandler (h : HandlerImpl) (op : OpName) (arg : Int) : Int :=
  applyHandlerRule (lookupHandlerRule h.ops op h.defaultRule) arg

/-- Dynamic handler stack representing an instantiated effect row (head = innermost). -/
abbrev HandlerEnv := List HandlerImpl

/-- Look up the innermost handler matching effect label `eff`. -/
def lookupHandler : HandlerEnv → EffectName → Option HandlerImpl
  | [], _ => none
  | h :: rest, eff =>
      if h.effect == eff then some h else lookupHandler rest eff

/-- One observable effect invocation recorded in the execution trace. -/
structure TraceEvent where
  handlerId : String
  effect : EffectName
  op : OpName
  arg : Int
  result : Int
  deriving DecidableEq, Repr, BEq

/-- Fail-closed effect checking and evaluation errors. -/
inductive EffError where
  | unboundVar (name : String)
  | unhandledEffect (effect : EffectName)
  | missingCapability (effect : EffectName) (required granted : CapToken)
  deriving DecidableEq, Repr, BEq

/-! ## Pure Value Expressions for Effect Programs -/

abbrev EffValEnv := List (String × Int)

def lookupEffVal : EffValEnv → String → Option Int
  | [], _ => none
  | (k, v) :: rest, target => if k == target then some v else lookupEffVal rest target

inductive EffExpr where
  | lit (n : Int)
  | var (name : String)
  | add (lhs rhs : EffExpr)
  | sub (lhs rhs : EffExpr)
  deriving DecidableEq, Repr, BEq

def evalEffExpr (vals : EffValEnv) : EffExpr → Except EffError Int
  | .lit n => .ok n
  | .var x =>
      match lookupEffVal vals x with
      | some v => .ok v
      | none => .error (.unboundVar x)
  | .add l r =>
      match evalEffExpr vals l with
      | .error err => .error err
      | .ok vl =>
          match evalEffExpr vals r with
          | .error err => .error err
          | .ok vr => .ok (vl + vr)
  | .sub l r =>
      match evalEffExpr vals l with
      | .error err => .error err
      | .ok vl =>
          match evalEffExpr vals r with
          | .error err => .error err
          | .ok vr => .ok (vl - vr)

/-! ## Row-Polymorphic Effect Programs vs Zero-Vtable Monomorphized Programs -/

/-- Row-polymorphic effectful computation before specialization. -/
inductive PolyEffStmt where
  | ret (expr : EffExpr)
  | letPure (name : String) (expr : EffExpr) (next : PolyEffStmt)
  | perform (bindName : String) (effect : EffectName) (requiredCap : CapToken)
      (op : OpName) (arg : EffExpr) (next : PolyEffStmt)
  | branch (cond : EffExpr) (thenBranch elseBranch : PolyEffStmt)
  | handle (handler : HandlerImpl) (body : PolyEffStmt) (afterBind : String)
      (cont : PolyEffStmt)
  deriving DecidableEq, Repr, BEq

/-- A statically resolved zero-vtable capability slot embedded in monomorphized IR. -/
structure MonoCapSlot where
  handler : HandlerImpl
  requiredCap : CapToken
  fromAmbient : Bool
  deriving DecidableEq, Repr, BEq

/-- Monomorphized effect program with zero runtime handler lookup or vtable dispatch. -/
inductive MonoEffStmt where
  | ret (expr : EffExpr)
  | letPure (name : String) (expr : EffExpr) (next : MonoEffStmt)
  | directCall (bindName : String) (slot : MonoCapSlot) (op : OpName)
      (arg : EffExpr) (next : MonoEffStmt)
  | branch (cond : EffExpr) (thenBranch elseBranch : MonoEffStmt)
  | seqBind (body : MonoEffStmt) (afterBind : String) (cont : MonoEffStmt)
  deriving DecidableEq, Repr, BEq

/-! ## Required Capability Extraction (Pre- and Post-Monomorphization) -/

/-- Collect all ambient capability tokens required by a polymorphic program outside `localEffects`. -/
def polyAmbientCaps (localEffects : List EffectName) : PolyEffStmt → List CapToken
  | .ret _ => []
  | .letPure _ _ next => polyAmbientCaps localEffects next
  | .perform _ eff reqCap _ _ next =>
      let rest := polyAmbientCaps localEffects next
      if localEffects.contains eff then rest else reqCap :: rest
  | .branch _ t f =>
      polyAmbientCaps localEffects t ++ polyAmbientCaps localEffects f
  | .handle h body _ cont =>
      polyAmbientCaps (h.effect :: localEffects) body ++ polyAmbientCaps localEffects cont

/-- Collect all ambient capability tokens preserved in a monomorphized program's static slots. -/
def monoAmbientCaps : MonoEffStmt → List CapToken
  | .ret _ => []
  | .letPure _ _ next => monoAmbientCaps next
  | .directCall _ slot _ _ next =>
      let rest := monoAmbientCaps next
      if slot.fromAmbient then slot.requiredCap :: rest else rest
  | .branch _ t f =>
      monoAmbientCaps t ++ monoAmbientCaps f
  | .seqBind body _ cont =>
      monoAmbientCaps body ++ monoAmbientCaps cont

/-! ## Compile-Time Row-Polymorphic Effect Monomorphization -/

/--
Specialize a row-polymorphic effect program against a compile-time handler stack,
resolving every `perform` to a direct static `MonoCapSlot` and rejecting missing
handlers or mismatched capability tokens fail-closed.
-/
def monomorphizeAux (localEffects : List EffectName) (handlers : HandlerEnv) :
    PolyEffStmt → Except EffError MonoEffStmt
  | .ret e => .ok (.ret e)
  | .letPure name e next =>
      match monomorphizeAux localEffects handlers next with
      | .error err => .error err
      | .ok next' => .ok (.letPure name e next')
  | .perform bindName eff reqCap op arg next =>
      match lookupHandler handlers eff with
      | none => .error (.unhandledEffect eff)
      | some h =>
          if h.grantedCap == reqCap then
            match monomorphizeAux localEffects handlers next with
            | .error err => .error err
            | .ok next' =>
                let slot : MonoCapSlot := {
                  handler := h
                  requiredCap := reqCap
                  fromAmbient := !(localEffects.contains eff)
                }
                .ok (.directCall bindName slot op arg next')
          else
            .error (.missingCapability eff reqCap h.grantedCap)
  | .branch cond t f =>
      match monomorphizeAux localEffects handlers t with
      | .error err => .error err
      | .ok t' =>
          match monomorphizeAux localEffects handlers f with
          | .error err => .error err
          | .ok f' => .ok (.branch cond t' f')
  | .handle h body afterBind cont =>
      match monomorphizeAux (h.effect :: localEffects) (h :: handlers) body with
      | .error err => .error err
      | .ok body' =>
          match monomorphizeAux localEffects handlers cont with
          | .error err => .error err
          | .ok cont' => .ok (.seqBind body' afterBind cont')

/-- Top-level compile-time effect monomorphization against an ambient handler row. -/
def monomorphize (handlers : HandlerEnv) (p : PolyEffStmt) : Except EffError MonoEffStmt :=
  monomorphizeAux [] handlers p

/-! ## Dynamic Row-Polymorphic Evaluation vs Zero-Vtable Monomorphized Evaluation -/

/-- Dynamic row-polymorphic evaluator searching `handlers` on every `perform`. -/
def evalPoly (handlers : HandlerEnv) (vals : EffValEnv) :
    PolyEffStmt → Except EffError (Int × List TraceEvent)
  | .ret e =>
      match evalEffExpr vals e with
      | .error err => .error err
      | .ok v => .ok (v, [])
  | .letPure name e next =>
      match evalEffExpr vals e with
      | .error err => .error err
      | .ok v => evalPoly handlers ((name, v) :: vals) next
  | .perform bindName eff reqCap op arg next =>
      match lookupHandler handlers eff with
      | none => .error (.unhandledEffect eff)
      | some h =>
          if h.grantedCap == reqCap then
            match evalEffExpr vals arg with
            | .error err => .error err
            | .ok argVal =>
                let res := runHandler h op argVal
                let ev : TraceEvent := {
                  handlerId := h.handlerId
                  effect := eff
                  op := op
                  arg := argVal
                  result := res
                }
                match evalPoly handlers ((bindName, res) :: vals) next with
                | .error err => .error err
                | .ok (finalVal, restTrace) => .ok (finalVal, ev :: restTrace)
          else
            .error (.missingCapability eff reqCap h.grantedCap)
  | .branch cond t f =>
      match evalEffExpr vals cond with
      | .error err => .error err
      | .ok vc => if vc == 0 then evalPoly handlers vals f else evalPoly handlers vals t
  | .handle h body afterBind cont =>
      match evalPoly (h :: handlers) vals body with
      | .error err => .error err
      | .ok (vBody, trBody) =>
          match evalPoly handlers ((afterBind, vBody) :: vals) cont with
          | .error err => .error err
          | .ok (vCont, trCont) => .ok (vCont, trBody ++ trCont)

/-- Zero-vtable monomorphized evaluator (takes NO runtime handler environment). -/
def evalMono (vals : EffValEnv) :
    MonoEffStmt → Except EffError (Int × List TraceEvent)
  | .ret e =>
      match evalEffExpr vals e with
      | .error err => .error err
      | .ok v => .ok (v, [])
  | .letPure name e next =>
      match evalEffExpr vals e with
      | .error err => .error err
      | .ok v => evalMono ((name, v) :: vals) next
  | .directCall bindName slot op arg next =>
      match evalEffExpr vals arg with
      | .error err => .error err
      | .ok argVal =>
          let res := runHandler slot.handler op argVal
          let ev : TraceEvent := {
            handlerId := slot.handler.handlerId
            effect := slot.handler.effect
            op := op
            arg := argVal
            result := res
          }
          match evalMono ((bindName, res) :: vals) next with
          | .error err => .error err
          | .ok (finalVal, restTrace) => .ok (finalVal, ev :: restTrace)
  | .branch cond t f =>
      match evalEffExpr vals cond with
      | .error err => .error err
      | .ok vc => if vc == 0 then evalMono vals f else evalMono vals t
  | .seqBind body afterBind cont =>
      match evalMono vals body with
      | .error err => .error err
      | .ok (vBody, trBody) =>
          match evalMono ((afterBind, vBody) :: vals) cont with
          | .error err => .error err
          | .ok (vCont, trCont) => .ok (vCont, trBody ++ trCont)

/-! ## Private Helper Lemmas -/

private theorem lookupHandler_eq_effect {hs : HandlerEnv} {eff : EffectName} {h : HandlerImpl}
    (hlook : lookupHandler hs eff = some h) : h.effect = eff := by
  induction hs with
  | nil => cases hlook
  | cons hd tl ih =>
      simp only [lookupHandler] at hlook
      by_cases heq : (hd.effect == eff) = true
      · simp only [heq, ↓reduceIte, Option.some.injEq] at hlook
        subst hlook
        exact beq_iff_eq.mp heq
      · simp only [heq, Bool.false_eq_true, ↓reduceIte] at hlook
        exact ih hlook

private theorem lookupHandler_mem {hs : HandlerEnv} {eff : EffectName} {h : HandlerImpl}
    (hlook : lookupHandler hs eff = some h) : h ∈ hs := by
  induction hs with
  | nil => cases hlook
  | cons hd tl ih =>
      simp only [lookupHandler] at hlook
      by_cases heq : (hd.effect == eff) = true
      · simp only [heq, ↓reduceIte, Option.some.injEq] at hlook
        subst hlook
        exact List.Mem.head tl
      · simp only [heq, Bool.false_eq_true, ↓reduceIte] at hlook
        exact List.Mem.tail hd (ih hlook)

private theorem lookupHandler_append_of_some {hs ext : HandlerEnv} {eff : EffectName}
    {h : HandlerImpl} (hlook : lookupHandler hs eff = some h) :
    lookupHandler (hs ++ ext) eff = some h := by
  induction hs with
  | nil => cases hlook
  | cons hd tl ih =>
      simp only [List.cons_append, lookupHandler] at hlook ⊢
      by_cases heq : (hd.effect == eff) = true
      · simp only [heq, ↓reduceIte] at hlook ⊢
        exact hlook
      · simp only [heq, Bool.false_eq_true, ↓reduceIte] at hlook ⊢
        exact ih hlook

private theorem lookupHandler_append_not_local {localHs ambientHs : HandlerEnv}
    {localEffects : List EffectName} {eff : EffectName} {h : HandlerImpl}
    (hLocal : ∀ lh ∈ localHs, localEffects.contains lh.effect = true)
    (hNotLocal : localEffects.contains eff = false)
    (hlook : lookupHandler (localHs ++ ambientHs) eff = some h) :
    h ∈ ambientHs := by
  induction localHs with
  | nil =>
      exact lookupHandler_mem hlook
  | cons hd tl ih =>
      simp only [List.cons_append, lookupHandler] at hlook
      have hhdIn : localEffects.contains hd.effect = true := hLocal hd (List.Mem.head tl)
      have hne : (hd.effect == eff) = false := by
        cases hcmp : (hd.effect == eff) with
        | false => rfl
        | true =>
            have heq : hd.effect = eff := beq_iff_eq.mp hcmp
            rw [heq] at hhdIn
            rw [hhdIn] at hNotLocal
            cases hNotLocal
      simp only [hne, Bool.false_eq_true, ↓reduceIte] at hlook
      exact ih (fun lh hmem => hLocal lh (List.Mem.tail hd hmem)) hlook

private theorem monomorphizeAux_preserves_trace (localEffects : List EffectName)
    (handlers : HandlerEnv) (p : PolyEffStmt) (m : MonoEffStmt)
    (hmono : monomorphizeAux localEffects handlers p = .ok m) :
    ∀ vals, evalMono vals m = evalPoly handlers vals p := by
  induction p generalizing localEffects handlers m with
  | ret e =>
      simp only [monomorphizeAux, Except.ok.injEq] at hmono
      subst hmono
      intro vals
      rfl
  | letPure name e next ih =>
      simp only [monomorphizeAux] at hmono
      cases hm : monomorphizeAux localEffects handlers next with
      | error _ => simp only [hm] at hmono; cases hmono
      | ok next' =>
          simp only [hm, Except.ok.injEq] at hmono
          subst hmono
          intro vals
          simp only [evalMono, evalPoly]
          cases evalEffExpr vals e with
          | error _ => rfl
          | ok v => exact ih localEffects handlers next' hm ((name, v) :: vals)
  | perform bindName eff reqCap op arg next ih =>
      simp only [monomorphizeAux] at hmono
      cases hlook : lookupHandler handlers eff with
      | none => simp only [hlook] at hmono; cases hmono
      | some h =>
          simp only [hlook] at hmono
          by_cases hcap : (h.grantedCap == reqCap) = true
          · simp only [hcap, ↓reduceIte] at hmono
            cases hm : monomorphizeAux localEffects handlers next with
            | error _ => simp only [hm] at hmono; cases hmono
            | ok next' =>
                simp only [hm, Except.ok.injEq] at hmono
                subst hmono
                have heff : h.effect = eff := lookupHandler_eq_effect hlook
                intro vals
                simp only [evalMono, evalPoly, hlook, hcap, ↓reduceIte, heff]
                cases evalEffExpr vals arg with
                | error _ => rfl
                | ok argVal =>
                    simp only [ih localEffects handlers next' hm]
          · simp only [hcap, Bool.false_eq_true, ↓reduceIte] at hmono
            cases hmono
  | branch cond t f iht ihf =>
      simp only [monomorphizeAux] at hmono
      cases ht : monomorphizeAux localEffects handlers t with
      | error _ => simp only [ht] at hmono; cases hmono
      | ok t' =>
          simp only [ht] at hmono
          cases hf : monomorphizeAux localEffects handlers f with
          | error _ => simp only [hf] at hmono; cases hmono
          | ok f' =>
              simp only [hf, Except.ok.injEq] at hmono
              subst hmono
              intro vals
              simp only [evalMono, evalPoly]
              cases evalEffExpr vals cond with
              | error _ => rfl
              | ok vc =>
                  by_cases hz : (vc == 0) = true
                  · simp only [hz, ↓reduceIte, ihf localEffects handlers f' hf vals]
                  · simp only [hz, Bool.false_eq_true, ↓reduceIte,
                      iht localEffects handlers t' ht vals]
  | handle h body afterBind cont ihBody ihCont =>
      simp only [monomorphizeAux] at hmono
      cases hb : monomorphizeAux (h.effect :: localEffects) (h :: handlers) body with
      | error _ => simp only [hb] at hmono; cases hmono
      | ok body' =>
          simp only [hb] at hmono
          cases hc : monomorphizeAux localEffects handlers cont with
          | error _ => simp only [hc] at hmono; cases hmono
          | ok cont' =>
              simp only [hc, Except.ok.injEq] at hmono
              subst hmono
              intro vals
              simp only [evalMono, evalPoly,
                ihBody (h.effect :: localEffects) (h :: handlers) body' hb vals]
              cases evalPoly (h :: handlers) vals body with
              | error _ => rfl
              | ok res =>
                  rcases res with ⟨vBody, trBody⟩
                  simp only [ihCont localEffects handlers cont' hc ((afterBind, vBody) :: vals)]

private theorem monomorphizeAux_row_extend (localEffects : List EffectName)
    (baseHandlers ext : HandlerEnv) (p : PolyEffStmt) (m : MonoEffStmt)
    (hmono : monomorphizeAux localEffects baseHandlers p = .ok m) :
    monomorphizeAux localEffects (baseHandlers ++ ext) p = .ok m := by
  induction p generalizing localEffects baseHandlers m with
  | ret e =>
      exact hmono
  | letPure name e next ih =>
      simp only [monomorphizeAux] at hmono ⊢
      cases hm : monomorphizeAux localEffects baseHandlers next with
      | error _ => simp only [hm] at hmono; cases hmono
      | ok next' =>
          simp only [hm, Except.ok.injEq] at hmono
          subst hmono
          rw [ih localEffects baseHandlers next' hm]
  | perform bindName eff reqCap op arg next ih =>
      simp only [monomorphizeAux] at hmono ⊢
      cases hlook : lookupHandler baseHandlers eff with
      | none => simp only [hlook] at hmono; cases hmono
      | some h =>
          simp only [hlook] at hmono
          rw [lookupHandler_append_of_some hlook]
          by_cases hcap : (h.grantedCap == reqCap) = true
          · simp only [hcap, ↓reduceIte] at hmono ⊢
            cases hm : monomorphizeAux localEffects baseHandlers next with
            | error _ => simp only [hm] at hmono; cases hmono
            | ok next' =>
                simp only [hm, Except.ok.injEq] at hmono
                subst hmono
                rw [ih localEffects baseHandlers next' hm]
          · simp only [hcap, Bool.false_eq_true, ↓reduceIte] at hmono
            cases hmono
  | branch cond t f iht ihf =>
      simp only [monomorphizeAux] at hmono ⊢
      cases ht : monomorphizeAux localEffects baseHandlers t with
      | error _ => simp only [ht] at hmono; cases hmono
      | ok t' =>
          simp only [ht] at hmono
          cases hf : monomorphizeAux localEffects baseHandlers f with
          | error _ => simp only [hf] at hmono; cases hmono
          | ok f' =>
              simp only [hf, Except.ok.injEq] at hmono
              subst hmono
              rw [iht localEffects baseHandlers t' ht, ihf localEffects baseHandlers f' hf]
  | handle h body afterBind cont ihBody ihCont =>
      simp only [monomorphizeAux] at hmono ⊢
      cases hb : monomorphizeAux (h.effect :: localEffects) (h :: baseHandlers) body with
      | error _ => simp only [hb] at hmono; cases hmono
      | ok body' =>
          simp only [hb] at hmono
          cases hc : monomorphizeAux localEffects baseHandlers cont with
          | error _ => simp only [hc] at hmono; cases hmono
          | ok cont' =>
              simp only [hc, Except.ok.injEq] at hmono
              subst hmono
              have hbExt := ihBody (h.effect :: localEffects) (h :: baseHandlers) body' hb
              simp only [List.cons_append] at hbExt
              rw [hbExt, ihCont localEffects baseHandlers cont' hc]

private theorem monomorphizeAux_caps_eq (localEffects : List EffectName)
    (handlers : HandlerEnv) (p : PolyEffStmt) (m : MonoEffStmt)
    (hmono : monomorphizeAux localEffects handlers p = .ok m) :
    monoAmbientCaps m = polyAmbientCaps localEffects p := by
  induction p generalizing localEffects handlers m with
  | ret _ =>
      simp only [monomorphizeAux, Except.ok.injEq] at hmono
      subst hmono
      rfl
  | letPure _ _ next ih =>
      simp only [monomorphizeAux] at hmono
      cases hm : monomorphizeAux localEffects handlers next with
      | error _ => simp only [hm] at hmono; cases hmono
      | ok next' =>
          simp only [hm, Except.ok.injEq] at hmono
          subst hmono
          exact ih localEffects handlers next' hm
  | perform _ eff reqCap _ _ next ih =>
      simp only [monomorphizeAux] at hmono
      cases hlook : lookupHandler handlers eff with
      | none => simp only [hlook] at hmono; cases hmono
      | some h =>
          simp only [hlook] at hmono
          by_cases hcap : (h.grantedCap == reqCap) = true
          · simp only [hcap, ↓reduceIte] at hmono
            cases hm : monomorphizeAux localEffects handlers next with
            | error _ => simp only [hm] at hmono; cases hmono
            | ok next' =>
                simp only [hm, Except.ok.injEq] at hmono
                subst hmono
                simp only [monoAmbientCaps, polyAmbientCaps, ih localEffects handlers next' hm]
                cases localEffects.contains eff <;> rfl
          · simp only [hcap, Bool.false_eq_true, ↓reduceIte] at hmono
            cases hmono
  | branch _ t f iht ihf =>
      simp only [monomorphizeAux] at hmono
      cases ht : monomorphizeAux localEffects handlers t with
      | error _ => simp only [ht] at hmono; cases hmono
      | ok t' =>
          simp only [ht] at hmono
          cases hf : monomorphizeAux localEffects handlers f with
          | error _ => simp only [hf] at hmono; cases hmono
          | ok f' =>
              simp only [hf, Except.ok.injEq] at hmono
              subst hmono
              simp only [monoAmbientCaps, polyAmbientCaps,
                iht localEffects handlers t' ht, ihf localEffects handlers f' hf]
  | handle h body _ cont ihBody ihCont =>
      simp only [monomorphizeAux] at hmono
      cases hb : monomorphizeAux (h.effect :: localEffects) (h :: handlers) body with
      | error _ => simp only [hb] at hmono; cases hmono
      | ok body' =>
          simp only [hb] at hmono
          cases hc : monomorphizeAux localEffects handlers cont with
          | error _ => simp only [hc] at hmono; cases hmono
          | ok cont' =>
              simp only [hc, Except.ok.injEq] at hmono
              subst hmono
              simp only [monoAmbientCaps, polyAmbientCaps,
                ihBody (h.effect :: localEffects) (h :: handlers) body' hb,
                ihCont localEffects handlers cont' hc]

private theorem monomorphizeAux_caps_backed (localEffects : List EffectName)
    (localHs ambientHs : HandlerEnv) (p : PolyEffStmt) (m : MonoEffStmt)
    (hLocal : ∀ lh ∈ localHs, localEffects.contains lh.effect = true)
    (hmono : monomorphizeAux localEffects (localHs ++ ambientHs) p = .ok m) :
    ∀ cap ∈ monoAmbientCaps m, ∃ h ∈ ambientHs, h.grantedCap = cap := by
  induction p generalizing localEffects localHs m with
  | ret _ =>
      simp only [monomorphizeAux, Except.ok.injEq] at hmono
      subst hmono
      intro cap hc
      cases hc
  | letPure _ _ next ih =>
      simp only [monomorphizeAux] at hmono
      cases hm : monomorphizeAux localEffects (localHs ++ ambientHs) next with
      | error _ => simp only [hm] at hmono; cases hmono
      | ok next' =>
          simp only [hm, Except.ok.injEq] at hmono
          subst hmono
          exact ih localEffects localHs next' hLocal hm
  | perform _ eff reqCap _ _ next ih =>
      simp only [monomorphizeAux] at hmono
      cases hlook : lookupHandler (localHs ++ ambientHs) eff with
      | none => simp only [hlook] at hmono; cases hmono
      | some h =>
          simp only [hlook] at hmono
          by_cases hcap : (h.grantedCap == reqCap) = true
          · simp only [hcap, ↓reduceIte] at hmono
            cases hm : monomorphizeAux localEffects (localHs ++ ambientHs) next with
            | error _ => simp only [hm] at hmono; cases hmono
            | ok next' =>
                simp only [hm, Except.ok.injEq] at hmono
                subst hmono
                intro cap hmem
                simp only [monoAmbientCaps] at hmem
                cases hcont : localEffects.contains eff with
                | true =>
                    simp only [hcont, Bool.not_true, Bool.false_eq_true, ↓reduceIte] at hmem
                    exact ih localEffects localHs next' hLocal hm cap hmem
                | false =>
                    simp only [hcont, Bool.not_false, ↓reduceIte] at hmem
                    cases hmem with
                    | head _ =>
                        have hmemAmb := lookupHandler_append_not_local hLocal hcont hlook
                        exact ⟨h, hmemAmb, beq_iff_eq.mp hcap⟩
                    | tail _ hrest =>
                        exact ih localEffects localHs next' hLocal hm cap hrest
          · simp only [hcap, Bool.false_eq_true, ↓reduceIte] at hmono
            cases hmono
  | branch _ t f iht ihf =>
      simp only [monomorphizeAux] at hmono
      cases ht : monomorphizeAux localEffects (localHs ++ ambientHs) t with
      | error _ => simp only [ht] at hmono; cases hmono
      | ok t' =>
          simp only [ht] at hmono
          cases hf : monomorphizeAux localEffects (localHs ++ ambientHs) f with
          | error _ => simp only [hf] at hmono; cases hmono
          | ok f' =>
              simp only [hf, Except.ok.injEq] at hmono
              subst hmono
              intro cap hmem
              simp only [monoAmbientCaps, List.mem_append] at hmem
              cases hmem with
              | inl hmt => exact iht localEffects localHs t' hLocal ht cap hmt
              | inr hmf => exact ihf localEffects localHs f' hLocal hf cap hmf
  | handle h body _ cont ihBody ihCont =>
      simp only [monomorphizeAux] at hmono
      cases hb : monomorphizeAux (h.effect :: localEffects) (h :: (localHs ++ ambientHs)) body with
      | error _ => simp only [hb] at hmono; cases hmono
      | ok body' =>
          simp only [hb] at hmono
          cases hc : monomorphizeAux localEffects (localHs ++ ambientHs) cont with
          | error _ => simp only [hc] at hmono; cases hmono
          | ok cont' =>
              simp only [hc, Except.ok.injEq] at hmono
              subst hmono
              have hLocal' : ∀ lh ∈ h :: localHs, (h.effect :: localEffects).contains lh.effect = true := by
                intro lh hmem
                cases hmem with
                | head _ =>
                    simp only [List.contains_cons, beq_self_eq_true, Bool.true_or]
                | tail _ htl =>
                    simp only [List.contains_cons, hLocal lh htl, Bool.or_true]
              intro cap hmem
              simp only [monoAmbientCaps, List.mem_append] at hmem
              cases hmem with
              | inl hmb =>
                  exact ihBody (h.effect :: localEffects) (h :: localHs) body' hLocal' hb cap hmb
              | inr hmc =>
                  exact ihCont localEffects localHs cont' hLocal hc cap hmc

/-! ## Bounded Public Headline Theorems -/

/--
**Observable Trace Equivalence Under Effect Monomorphization**:
Whenever compile-time zero-vtable monomorphization `monomorphize handlers p`
succeeds with `m`, executing `evalMono vals m` (with no runtime handler stack)
produces the exact same return value and ordered observable `TraceEvent` trace
as dynamic row-polymorphic dispatch `evalPoly handlers vals p`.
-/
theorem mono_preserves_trace {handlers : HandlerEnv} {p : PolyEffStmt} {m : MonoEffStmt}
    (hmono : monomorphize handlers p = .ok m) (vals : EffValEnv) :
    evalMono vals m = evalPoly handlers vals p :=
  monomorphizeAux_preserves_trace [] handlers p m hmono vals

/--
**Row-Polymorphic Extension Preservation**:
A monomorphized specialization `m` compiled against `baseHandlers` remains
trace-equivalent to dynamic polymorphic dispatch under ANY tail row extension
`baseHandlers ++ tailHandlers`.
-/
theorem mono_row_polymorphic_preservation {baseHandlers tailHandlers : HandlerEnv}
    {p : PolyEffStmt} {m : MonoEffStmt}
    (hmono : monomorphize baseHandlers p = .ok m) (vals : EffValEnv) :
    evalMono vals m = evalPoly (baseHandlers ++ tailHandlers) vals p := by
  have hExt : monomorphize (baseHandlers ++ tailHandlers) p = .ok m :=
    monomorphizeAux_row_extend [] baseHandlers tailHandlers p m hmono
  exact mono_preserves_trace hExt vals

/--
**Capability Non-Dropping Invariant**:
Compile-time effect monomorphization NEVER drops a required ambient capability
token from the effect row (`cap ∈ polyAmbientCaps [] p ↔ cap ∈ monoAmbientCaps m`),
and every required ambient capability token is backed by a matching handler grant
in `handlers`.
-/
theorem mono_preserves_capabilities {handlers : HandlerEnv} {p : PolyEffStmt} {m : MonoEffStmt}
    (hmono : monomorphize handlers p = .ok m) :
    (∀ cap, cap ∈ polyAmbientCaps [] p ↔ cap ∈ monoAmbientCaps m) ∧
      (∀ cap ∈ monoAmbientCaps m, ∃ h ∈ handlers, h.grantedCap = cap) := by
  have heq := monomorphizeAux_caps_eq [] handlers p m hmono
  constructor
  · intro cap
    rw [heq]
  · exact monomorphizeAux_caps_backed [] [] handlers p m (fun _ hm => nomatch hm) hmono

/--
**Unhandled Effect Rejection (Negative Control)**:
Performing an effect `eff` with no matching handler in `handlers` is strictly
rejected with `.error (.unhandledEffect eff)` by BOTH compile-time
monomorphization and dynamic evaluation.
-/
theorem unhandled_effect_rejected (handlers : HandlerEnv) (vals : EffValEnv)
    (bindName : String) (eff : EffectName) (reqCap : CapToken) (op : OpName)
    (arg : EffExpr) (next : PolyEffStmt)
    (hNone : lookupHandler handlers eff = none) :
    monomorphize handlers (.perform bindName eff reqCap op arg next) =
        .error (.unhandledEffect eff) ∧
      evalPoly handlers vals (.perform bindName eff reqCap op arg next) =
        .error (.unhandledEffect eff) := by
  unfold monomorphize monomorphizeAux evalPoly
  simp only [hNone, and_self]

/--
**Missing Capability Rejection (Negative Control)**:
Attempting to discharge an effect `eff` whose matching handler `h` carries
`h.grantedCap ≠ reqCap` is strictly rejected with `.error (.missingCapability ...)`
by BOTH compile-time monomorphization and dynamic evaluation.
-/
theorem missing_capability_rejected (handlers : HandlerEnv) (vals : EffValEnv)
    (bindName : String) (eff : EffectName) (reqCap : CapToken) (op : OpName)
    (arg : EffExpr) (next : PolyEffStmt) (h : HandlerImpl)
    (hFound : lookupHandler handlers eff = some h)
    (hMismatch : h.grantedCap ≠ reqCap) :
    monomorphize handlers (.perform bindName eff reqCap op arg next) =
        .error (.missingCapability eff reqCap h.grantedCap) ∧
      evalPoly handlers vals (.perform bindName eff reqCap op arg next) =
        .error (.missingCapability eff reqCap h.grantedCap) := by
  have hbeq : (h.grantedCap == reqCap) = false := by
    cases hb : (h.grantedCap == reqCap) with
    | false => rfl
    | true => exact False.elim (hMismatch (beq_iff_eq.mp hb))
  unfold monomorphize monomorphizeAux evalPoly
  simp only [hFound, hbeq, Bool.false_eq_true, ↓reduceIte, and_self]

/-! ## Non-Vacuity and Paired Negative-Control Witnesses (`rfl`) -/

private def sampleClockHandler : HandlerImpl :=
  { handlerId := "clock.live"
    effect := "clock"
    grantedCap := "cap.clock.read"
    ops := [("tick", .addConst 10)]
    defaultRule := .constVal 0 }

private def sampleLogHandler : HandlerImpl :=
  { handlerId := "log.local"
    effect := "log"
    grantedCap := "cap.log.write"
    ops := [("emit", .mulConst 2)]
    defaultRule := .constVal 0 }

private def sampleRowProg : PolyEffStmt :=
  .handle sampleLogHandler
    (.perform "t" "clock" "cap.clock.read" "tick" (.lit 5)
      (.perform "logged" "log" "cap.log.write" "emit" (.var "t")
        (.ret (.var "logged"))))
    "res"
    (.ret (.add (.var "res") (.lit 1)))

/-- Non-vacuity positive control: nested local handler + ambient capability monomorphizes cleanly. -/
theorem eff_mono_positive_witness :
    (match monomorphize [sampleClockHandler] sampleRowProg with
      | .ok m =>
          monoAmbientCaps m = ["cap.clock.read"] ∧
            evalMono [] m = evalPoly [sampleClockHandler] [] sampleRowProg ∧
            evalMono [] m = .ok (31,
              [ { handlerId := "clock.live", effect := "clock", op := "tick", arg := 5, result := 15 },
                { handlerId := "log.local", effect := "log", op := "emit", arg := 15, result := 30 } ])
      | .error _ => False) :=
  ⟨rfl, rfl, rfl⟩

/-- Paired negative controls: missing handler and insufficient capability are rejected. -/
theorem eff_mono_negative_controls :
    monomorphize [] (.perform "x" "clock" "cap.clock.read" "tick" (.lit 1) (.ret (.var "x"))) =
      .error (.unhandledEffect "clock") ∧
    monomorphize [sampleClockHandler]
      (.perform "x" "clock" "cap.clock.admin" "tick" (.lit 1) (.ret (.var "x"))) =
      .error (.missingCapability "clock" "cap.clock.admin" "cap.clock.read") :=
  ⟨rfl, rfl⟩

end MicroKernel
