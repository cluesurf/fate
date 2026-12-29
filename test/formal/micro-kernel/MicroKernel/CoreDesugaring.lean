/-!
# Surface-to-Core Desugaring Soundness and Lexical Binding Isolation

Scope:
- Formalizes Fate surface imperative/pure expressions and statements
  (`firm`, `flex`, `save`, `fork`/`case`/`miss`, `sift`/`case`/`miss`,
  `walk`, and lexical `block`) lowering to a clean Core IR (`CoreExpr`,
  `CoreStmt`) mirroring `deck/compiler/code/core/desugar.fate`.
- Defines exact big-step environment semantics for both surface Fate
  (`evalSurfaceExpr`, `evalSurfaceStmt`) and Core IR (`evalCoreExpr`,
  `evalCoreStmt`) with explicit `firm` (immutable) vs `flex` (mutable)
  binding entries, lexical scope entry/exit isolation, and fail-closed
  loop fuel bounds.
- Defines arbitrary-order small-step contextual reduction (`CoreExprStep`,
  `CoreExprSteps`) for pure Core expressions.
- Proves:
  1. `desugar_preserves_expr`: exact semantic equivalence between surface
     and desugared pure expressions (including short-circuit `and` lowered
     to Core `cond`).
  2. `desugar_preserves_eval`: exact semantic equivalence between surface
     statements (`firm`, `flex`, `save`, multi-branch `fork`, tagged-union
     `sift`, `walk` loops, and nested blocks) and lowered Core IR across
     every loop fuel bound and environment.
  3. `desugared_expr_confluent`: Church-Rosser confluence and unique normal
     form for all evaluating pure desugared expressions under arbitrary
     small-step reduction order.
  4. `core_scope_isolates_shadowed_mutation`: lexical binding isolation
     theorem proving that inner shadowed `flex`/`save` mutations never
     clobber outer bindings.
  5. `firm_mutation_rejected`: attempting `save` on an immutable `firm`
     binding is strictly rejected.
  6. `misdesugared_shadow_rejected`: paired negative control proving a
     scope-eliding mis-desugaring diverges from surface semantics and is
     rejected by semantic equivalence.

Does not prove:
- Surface parser fidelity from `.fate` concrete text syntax to `SurfaceStmt`.
- Mutable heap references, aliasing pointers, or I/O side effects (borrow
  exclusivity is mechanized separately in `MicroKernel.BorrowLifetime` and
  effectful traces in `MicroKernel.EffectMonomorphization`).
-/

namespace MicroKernel

/-! ## Core Runtime Values, Binding Environments, and Errors -/

/-- Runtime values for the surface-to-core fragment. -/
inductive CoreVal where
  | int (n : Int)
  | bool (b : Bool)
  | tag (ctor : String) (payload : Int)
  | unit
  deriving DecidableEq, Repr, BEq

/-- A lexical environment entry recording mutability (`firm` = false, `flex` = true). -/
structure BindingEntry where
  name : String
  isMutable : Bool
  value : CoreVal
  deriving DecidableEq, Repr, BEq

/-- Lexical binding stack (head is innermost binding). -/
abbrev CoreEnv := List BindingEntry

/-- Fail-closed evaluation error taxonomy for surface and Core IR semantics. -/
inductive EvalError where
  | unboundVar (name : String)
  | immutableAssign (name : String)
  | typeError
  | outOfFuel
  deriving DecidableEq, Repr, BEq

/-- Look up the innermost binding of `name` in `env`. -/
def lookupEnv : CoreEnv → String → Option BindingEntry
  | [], _ => none
  | entry :: rest, name =>
      if entry.name == name then some entry else lookupEnv rest name

/-- Mutate the innermost binding of `name`, rejecting unbound or immutable (`firm`) targets. -/
def assignEnv : CoreEnv → String → CoreVal → Except EvalError CoreEnv
  | [], name, _ => .error (.unboundVar name)
  | entry :: rest, name, val =>
      if entry.name == name then
        if entry.isMutable then
          .ok ({ entry with value := val } :: rest)
        else
          .error (.immutableAssign name)
      else
        match assignEnv rest name val with
        | .error err => .error err
        | .ok rest' => .ok (entry :: rest')

/-- Pop inner lexical bindings introduced after `outerDepth`, preserving outer mutations. -/
def exitLexicalScope (outerDepth : Nat) (env : CoreEnv) : CoreEnv :=
  env.drop (env.length - outerDepth)

/-! ## Surface Fate Expressions and Statements -/

/-- Pure surface Fate expressions. -/
inductive SurfaceExpr where
  | litInt (n : Int)
  | litBool (b : Bool)
  | litTag (ctor : String) (payload : Int)
  | litUnit
  | var (name : String)
  | add (lhs rhs : SurfaceExpr)
  | sub (lhs rhs : SurfaceExpr)
  | eq (lhs rhs : SurfaceExpr)
  | lt (lhs rhs : SurfaceExpr)
  | and (lhs rhs : SurfaceExpr)
  | not (inner : SurfaceExpr)
  deriving DecidableEq, Repr, BEq

/-- Surface Fate core statements (`firm`, `flex`, `save`, `fork`, `sift`, `walk`, `block`). -/
inductive SurfaceStmt where
  | firm (name : String) (init : SurfaceExpr)
  | flex (name : String) (init : SurfaceExpr)
  | save (name : String) (val : SurfaceExpr)
  | fork (branches : List (SurfaceExpr × List SurfaceStmt)) (miss : List SurfaceStmt)
  | sift (scrutinee : SurfaceExpr) (cases : List (String × String × List SurfaceStmt))
      (miss : List SurfaceStmt)
  | walk (cond : SurfaceExpr) (body : List SurfaceStmt)
  | block (body : List SurfaceStmt)
  deriving Repr, BEq

/-! ## Core IR Expressions and Statements -/

/-- Binary operators in Core IR. -/
inductive CoreBinOp where
  | add
  | sub
  | eq
  | lt
  deriving DecidableEq, Repr, BEq

/-- Lowered pure Core IR expressions (`and` desugars to `cond`). -/
inductive CoreExpr where
  | lit (v : CoreVal)
  | var (name : String)
  | binOp (op : CoreBinOp) (lhs rhs : CoreExpr)
  | unaryNot (inner : CoreExpr)
  | cond (guard thenExpr elseExpr : CoreExpr)
  deriving DecidableEq, Repr, BEq

/-- Lowered Core IR statements. -/
inductive CoreStmt where
  | bind (name : String) (isMutable : Bool) (init : CoreExpr)
  | assign (name : String) (val : CoreExpr)
  | eval (expr : CoreExpr)
  | branch (cond : CoreExpr) (thenBody elseBody : List CoreStmt)
  | switchTag (scrutinee : CoreExpr) (ctor payloadBind : String)
      (matchBody fallthrough : List CoreStmt)
  | loop (cond : CoreExpr) (body : List CoreStmt)
  | scope (body : List CoreStmt)
  deriving Repr, BEq

/-! ## Canonical Surface-to-Core Desugaring Pass -/

/-- Desugar a surface expression into Core IR. -/
def desugarExpr : SurfaceExpr → CoreExpr
  | .litInt n => .lit (.int n)
  | .litBool b => .lit (.bool b)
  | .litTag c p => .lit (.tag c p)
  | .litUnit => .lit .unit
  | .var x => .var x
  | .add l r => .binOp .add (desugarExpr l) (desugarExpr r)
  | .sub l r => .binOp .sub (desugarExpr l) (desugarExpr r)
  | .eq l r => .binOp .eq (desugarExpr l) (desugarExpr r)
  | .lt l r => .binOp .lt (desugarExpr l) (desugarExpr r)
  | .and l r => .cond (desugarExpr l) (desugarExpr r) (.lit (.bool false))
  | .not e => .unaryNot (desugarExpr e)

mutual
  /-- Desugar a single surface statement into a Core IR statement. -/
  def desugarStmt : SurfaceStmt → CoreStmt
    | .firm name init => .bind name false (desugarExpr init)
    | .flex name init => .bind name true (desugarExpr init)
    | .save name val => .assign name (desugarExpr val)
    | .fork branches miss => desugarFork branches miss
    | .sift scrut cases miss => desugarSift (desugarExpr scrut) cases miss
    | .walk cond body => .loop (desugarExpr cond) (desugarStmts body)
    | .block body => .scope (desugarStmts body)
  termination_by s => sizeOf s

  /-- Desugar a list of surface statements in order. -/
  def desugarStmts : List SurfaceStmt → List CoreStmt
    | [] => []
    | s :: ss => desugarStmt s :: desugarStmts ss
  termination_by ss => sizeOf ss

  /-- Desugar a multi-branch `fork`/`case`/`miss` chain into nested binary `CoreStmt.branch`. -/
  def desugarFork : List (SurfaceExpr × List SurfaceStmt) → List SurfaceStmt → CoreStmt
    | [], miss => .scope (desugarStmts miss)
    | (cond, body) :: rest, miss =>
        .branch (desugarExpr cond) (desugarStmts body) [desugarFork rest miss]
  termination_by branches miss => sizeOf branches + sizeOf miss

  /-- Desugar a tagged-union `sift` into a binary `CoreStmt.switchTag` decision chain. -/
  def desugarSift (scrut : CoreExpr) :
      List (String × String × List SurfaceStmt) → List SurfaceStmt → CoreStmt
    | [], miss => .scope [.eval scrut, .scope (desugarStmts miss)]
    | (ctor, payloadBind, body) :: rest, miss =>
        .switchTag scrut ctor payloadBind (desugarStmts body) [desugarSift scrut rest miss]
  termination_by cases miss => sizeOf cases + sizeOf miss
end

/-! ## Expression Evaluation Semantics (Surface and Core) -/

/-- Apply a Core binary operator to two values. -/
def evalBinOp : CoreBinOp → CoreVal → CoreVal → Except EvalError CoreVal
  | .add, .int a, .int b => .ok (.int (a + b))
  | .sub, .int a, .int b => .ok (.int (a - b))
  | .eq, .int a, .int b => .ok (.bool (decide (a = b)))
  | .eq, .bool a, .bool b => .ok (.bool (decide (a = b)))
  | .lt, .int a, .int b => .ok (.bool (decide (a < b)))
  | _, _, _ => .error .typeError

/-- Big-step evaluation of pure surface Fate expressions. -/
def evalSurfaceExpr (env : CoreEnv) : SurfaceExpr → Except EvalError CoreVal
  | .litInt n => .ok (.int n)
  | .litBool b => .ok (.bool b)
  | .litTag c p => .ok (.tag c p)
  | .litUnit => .ok .unit
  | .var x =>
      match lookupEnv env x with
      | some entry => .ok entry.value
      | none => .error (.unboundVar x)
  | .add l r =>
      match evalSurfaceExpr env l with
      | .error err => .error err
      | .ok vl =>
          match evalSurfaceExpr env r with
          | .error err => .error err
          | .ok vr => evalBinOp .add vl vr
  | .sub l r =>
      match evalSurfaceExpr env l with
      | .error err => .error err
      | .ok vl =>
          match evalSurfaceExpr env r with
          | .error err => .error err
          | .ok vr => evalBinOp .sub vl vr
  | .eq l r =>
      match evalSurfaceExpr env l with
      | .error err => .error err
      | .ok vl =>
          match evalSurfaceExpr env r with
          | .error err => .error err
          | .ok vr => evalBinOp .eq vl vr
  | .lt l r =>
      match evalSurfaceExpr env l with
      | .error err => .error err
      | .ok vl =>
          match evalSurfaceExpr env r with
          | .error err => .error err
          | .ok vr => evalBinOp .lt vl vr
  | .and l r =>
      match evalSurfaceExpr env l with
      | .error err => .error err
      | .ok vl =>
          match vl with
          | .bool true => evalSurfaceExpr env r
          | .bool false => .ok (.bool false)
          | _ => .error .typeError
  | .not e =>
      match evalSurfaceExpr env e with
      | .error err => .error err
      | .ok ve =>
          match ve with
          | .bool b => .ok (.bool (!b))
          | _ => .error .typeError

/-- Big-step evaluation of pure Core IR expressions. -/
def evalCoreExpr (env : CoreEnv) : CoreExpr → Except EvalError CoreVal
  | .lit v => .ok v
  | .var x =>
      match lookupEnv env x with
      | some entry => .ok entry.value
      | none => .error (.unboundVar x)
  | .binOp op l r =>
      match evalCoreExpr env l with
      | .error err => .error err
      | .ok vl =>
          match evalCoreExpr env r with
          | .error err => .error err
          | .ok vr => evalBinOp op vl vr
  | .unaryNot e =>
      match evalCoreExpr env e with
      | .error err => .error err
      | .ok ve =>
          match ve with
          | .bool b => .ok (.bool (!b))
          | _ => .error .typeError
  | .cond c t f =>
      match evalCoreExpr env c with
      | .error err => .error err
      | .ok vc =>
          match vc with
          | .bool true => evalCoreExpr env t
          | .bool false => evalCoreExpr env f
          | _ => .error .typeError

/-! ## Small-Step Contextual Reduction for Pure Core Expressions -/

/-- Arbitrary-order one-step reduction for pure Core IR expressions. -/
inductive CoreExprStep (env : CoreEnv) : CoreExpr → CoreExpr → Prop where
  | varLookup {x : String} {entry : BindingEntry} :
      lookupEnv env x = some entry →
      CoreExprStep env (.var x) (.lit entry.value)
  | binOpLhs {op l l' r} :
      CoreExprStep env l l' →
      CoreExprStep env (.binOp op l r) (.binOp op l' r)
  | binOpRhs {op l r r'} :
      CoreExprStep env r r' →
      CoreExprStep env (.binOp op l r) (.binOp op l r')
  | binOpBeta {op vl vr v} :
      evalBinOp op vl vr = .ok v →
      CoreExprStep env (.binOp op (.lit vl) (.lit vr)) (.lit v)
  | notCong {e e'} :
      CoreExprStep env e e' →
      CoreExprStep env (.unaryNot e) (.unaryNot e')
  | notBeta (b : Bool) :
      CoreExprStep env (.unaryNot (.lit (.bool b))) (.lit (.bool (!b)))
  | condGuard {c c' t f} :
      CoreExprStep env c c' →
      CoreExprStep env (.cond c t f) (.cond c' t f)
  | condTrue (t f : CoreExpr) :
      CoreExprStep env (.cond (.lit (.bool true)) t f) t
  | condFalse (t f : CoreExpr) :
      CoreExprStep env (.cond (.lit (.bool false)) t f) f

/-- Reflexive-transitive closure of one-step Core expression reduction. -/
inductive CoreExprSteps (env : CoreEnv) : CoreExpr → CoreExpr → Prop where
  | refl (e : CoreExpr) : CoreExprSteps env e e
  | step {a b c : CoreExpr} :
      CoreExprStep env a b →
      CoreExprSteps env b c →
      CoreExprSteps env a c

/-! ## Big-Step Statement Semantics (Surface and Core) -/

mutual
  /-- Evaluate a single surface Fate statement with fail-closed loop fuel. -/
  def evalSurfaceStmt (loopFuel : Nat) (env : CoreEnv) :
      SurfaceStmt → Except EvalError CoreEnv
    | .firm name init =>
        match evalSurfaceExpr env init with
        | .error err => .error err
        | .ok v => .ok ({ name := name, isMutable := false, value := v } :: env)
    | .flex name init =>
        match evalSurfaceExpr env init with
        | .error err => .error err
        | .ok v => .ok ({ name := name, isMutable := true, value := v } :: env)
    | .save name val =>
        match evalSurfaceExpr env val with
        | .error err => .error err
        | .ok v => assignEnv env name v
    | .fork branches miss => evalSurfaceFork loopFuel env branches miss
    | .sift scrut cases miss =>
        match evalSurfaceExpr env scrut with
        | .error err => .error err
        | .ok v => evalSurfaceSift loopFuel env v cases miss
    | .walk cond body =>
        match loopFuel with
        | 0 => .error .outOfFuel
        | k + 1 =>
            match evalSurfaceExpr env cond with
            | .error err => .error err
            | .ok vc =>
                match vc with
                | .bool false => .ok env
                | .bool true =>
                    match evalSurfaceStmts k env body with
                    | .error err => .error err
                    | .ok bodyEnv =>
                        let env1 := exitLexicalScope env.length bodyEnv
                        evalSurfaceStmt k env1 (.walk cond body)
                | _ => .error .typeError
    | .block body =>
        match evalSurfaceStmts loopFuel env body with
        | .error err => .error err
        | .ok bodyEnv => .ok (exitLexicalScope env.length bodyEnv)
  termination_by s => (loopFuel, sizeOf s)

  /-- Evaluate a sequence of surface Fate statements. -/
  def evalSurfaceStmts (loopFuel : Nat) (env : CoreEnv) :
      List SurfaceStmt → Except EvalError CoreEnv
    | [] => .ok env
    | s :: ss =>
        match evalSurfaceStmt loopFuel env s with
        | .error err => .error err
        | .ok env1 => evalSurfaceStmts loopFuel env1 ss
  termination_by ss => (loopFuel, sizeOf ss)

  /-- Evaluate a `fork`/`case`/`miss` branch chain with lexical isolation on each arm. -/
  def evalSurfaceFork (loopFuel : Nat) (env : CoreEnv) :
      List (SurfaceExpr × List SurfaceStmt) → List SurfaceStmt → Except EvalError CoreEnv
    | [], miss =>
        match evalSurfaceStmts loopFuel env miss with
        | .error err => .error err
        | .ok missEnv => .ok (exitLexicalScope env.length missEnv)
    | (cond, body) :: rest, miss =>
        match evalSurfaceExpr env cond with
        | .error err => .error err
        | .ok vc =>
            match vc with
            | .bool true =>
                match evalSurfaceStmts loopFuel env body with
                | .error err => .error err
                | .ok bodyEnv => .ok (exitLexicalScope env.length bodyEnv)
            | .bool false =>
                evalSurfaceFork loopFuel env rest miss
            | _ => .error .typeError
  termination_by branches miss => (loopFuel, sizeOf branches + sizeOf miss)

  /-- Evaluate a `sift` tagged-union match chain with lexical isolation on each arm. -/
  def evalSurfaceSift (loopFuel : Nat) (env : CoreEnv) (v : CoreVal) :
      List (String × String × List SurfaceStmt) → List SurfaceStmt → Except EvalError CoreEnv
    | [], miss =>
        match evalSurfaceStmts loopFuel env miss with
        | .error err => .error err
        | .ok missEnv => .ok (exitLexicalScope env.length missEnv)
    | (ctor, payloadBind, body) :: rest, miss =>
        match v with
        | .tag c p =>
            if c == ctor then
              let innerEnv := { name := payloadBind, isMutable := false, value := .int p } :: env
              match evalSurfaceStmts loopFuel innerEnv body with
              | .error err => .error err
              | .ok bodyEnv => .ok (exitLexicalScope env.length bodyEnv)
            else
              evalSurfaceSift loopFuel env v rest miss
        | _ =>
            evalSurfaceSift loopFuel env v rest miss
  termination_by cases miss => (loopFuel, sizeOf cases + sizeOf miss)
end

mutual
  /-- Evaluate a single Core IR statement with fail-closed loop fuel. -/
  def evalCoreStmt (loopFuel : Nat) (env : CoreEnv) :
      CoreStmt → Except EvalError CoreEnv
    | .bind name isMut init =>
        match evalCoreExpr env init with
        | .error err => .error err
        | .ok v => .ok ({ name := name, isMutable := isMut, value := v } :: env)
    | .assign name val =>
        match evalCoreExpr env val with
        | .error err => .error err
        | .ok v => assignEnv env name v
    | .eval e =>
        match evalCoreExpr env e with
        | .error err => .error err
        | .ok _ => .ok env
    | .branch cond thenBody elseBody =>
        match evalCoreExpr env cond with
        | .error err => .error err
        | .ok vc =>
            match vc with
            | .bool true =>
                match evalCoreStmts loopFuel env thenBody with
                | .error err => .error err
                | .ok thenEnv => .ok (exitLexicalScope env.length thenEnv)
            | .bool false =>
                match evalCoreStmts loopFuel env elseBody with
                | .error err => .error err
                | .ok elseEnv => .ok (exitLexicalScope env.length elseEnv)
            | _ => .error .typeError
    | .switchTag scrut ctor payloadBind matchBody fallthrough =>
        match evalCoreExpr env scrut with
        | .error err => .error err
        | .ok vs =>
            match vs with
            | .tag c p =>
                if c == ctor then
                  let innerEnv := { name := payloadBind, isMutable := false, value := .int p } :: env
                  match evalCoreStmts loopFuel innerEnv matchBody with
                  | .error err => .error err
                  | .ok bodyEnv => .ok (exitLexicalScope env.length bodyEnv)
                else
                  match evalCoreStmts loopFuel env fallthrough with
                  | .error err => .error err
                  | .ok fallEnv => .ok (exitLexicalScope env.length fallEnv)
            | _ =>
                match evalCoreStmts loopFuel env fallthrough with
                | .error err => .error err
                | .ok fallEnv => .ok (exitLexicalScope env.length fallEnv)
    | .loop cond body =>
        match loopFuel with
        | 0 => .error .outOfFuel
        | k + 1 =>
            match evalCoreExpr env cond with
            | .error err => .error err
            | .ok vc =>
                match vc with
                | .bool false => .ok env
                | .bool true =>
                    match evalCoreStmts k env body with
                    | .error err => .error err
                    | .ok bodyEnv =>
                        let env1 := exitLexicalScope env.length bodyEnv
                        evalCoreStmt k env1 (.loop cond body)
                | _ => .error .typeError
    | .scope body =>
        match evalCoreStmts loopFuel env body with
        | .error err => .error err
        | .ok bodyEnv => .ok (exitLexicalScope env.length bodyEnv)
  termination_by s => (loopFuel, sizeOf s)

  /-- Evaluate a sequence of Core IR statements. -/
  def evalCoreStmts (loopFuel : Nat) (env : CoreEnv) :
      List CoreStmt → Except EvalError CoreEnv
    | [] => .ok env
    | s :: ss =>
        match evalCoreStmt loopFuel env s with
        | .error err => .error err
        | .ok env1 => evalCoreStmts loopFuel env1 ss
  termination_by ss => (loopFuel, sizeOf ss)
end

/-! ## Private Lemmas: Length Preservation, Scope Idempotence, and Small-Step Adequacy -/

private theorem assignEnv_length {env env' : CoreEnv} {name : String} {val : CoreVal}
    (h : assignEnv env name val = .ok env') : env'.length = env.length := by
  induction env generalizing env' with
  | nil =>
      simp only [assignEnv] at h
      cases h
  | cons entry rest ih =>
      simp only [assignEnv] at h
      by_cases hname : (entry.name == name) = true
      · simp only [hname, ↓reduceIte] at h
        cases hmut : entry.isMutable with
        | false =>
            simp only [hmut, Bool.false_eq_true, ↓reduceIte] at h
            cases h
        | true =>
            simp only [hmut, ↓reduceIte, Except.ok.injEq] at h
            subst h
            rfl
      · simp only [hname, Bool.false_eq_true, ↓reduceIte] at h
        cases ha : assignEnv rest name val with
        | error err =>
            simp only [ha] at h
            cases h
        | ok rest' =>
            simp only [ha, Except.ok.injEq] at h
            subst h
            simp only [List.length_cons, ih ha]

private theorem exitLexicalScope_idem (n : Nat) (env : CoreEnv) (hlen : n ≤ env.length) :
    exitLexicalScope n (exitLexicalScope n env) = exitLexicalScope n env := by
  unfold exitLexicalScope
  have hlen' : (env.drop (env.length - n)).length = n := by
    rw [List.length_drop]
    omega
  rw [hlen', Nat.sub_self, List.drop_zero]

private theorem evalCoreStmt_preserves_min_length (loopFuel : Nat) (env env' : CoreEnv)
    (s : CoreStmt) (h : evalCoreStmt loopFuel env s = .ok env') :
    env.length ≤ env'.length := by
  cases s with
  | bind name isMut init =>
      simp only [evalCoreStmt] at h
      cases he : evalCoreExpr env init with
      | error _ => simp only [he] at h; cases h
      | ok _ =>
          simp only [he, Except.ok.injEq] at h
          subst h
          simp only [List.length_cons]
          omega
  | assign name val =>
      simp only [evalCoreStmt] at h
      cases he : evalCoreExpr env val with
      | error _ => simp only [he] at h; cases h
      | ok v =>
          simp only [he] at h
          rw [assignEnv_length h]
          exact Nat.le_refl _
  | eval e =>
      simp only [evalCoreStmt] at h
      cases he : evalCoreExpr env e with
      | error _ => simp only [he] at h; cases h
      | ok _ =>
          simp only [he, Except.ok.injEq] at h
          subst h
          exact Nat.le_refl _
  | branch cond thenBody elseBody =>
      simp only [evalCoreStmt] at h
      cases hc : evalCoreExpr env cond with
      | error _ => simp only [hc] at h; cases h
      | ok vc =>
          simp only [hc] at h
          cases vc with
          | bool b =>
              cases b with
              | true =>
                  cases ht : evalCoreStmts loopFuel env thenBody with
                  | error _ => simp only [ht] at h; cases h
                  | ok thenEnv =>
                      simp only [ht, Except.ok.injEq] at h
                      subst h
                      have hle : env.length ≤ thenEnv.length :=
                        evalCoreStmts_preserves_min_length loopFuel env thenEnv thenBody ht
                      unfold exitLexicalScope
                      rw [List.length_drop]
                      omega
              | false =>
                  cases hf : evalCoreStmts loopFuel env elseBody with
                  | error _ => simp only [hf] at h; cases h
                  | ok elseEnv =>
                      simp only [hf, Except.ok.injEq] at h
                      subst h
                      have hle : env.length ≤ elseEnv.length :=
                        evalCoreStmts_preserves_min_length loopFuel env elseEnv elseBody hf
                      unfold exitLexicalScope
                      rw [List.length_drop]
                      omega
          | int _ | tag _ _ | unit => cases h
  | switchTag scrut ctor payloadBind matchBody fallthrough =>
      simp only [evalCoreStmt] at h
      cases hs : evalCoreExpr env scrut with
      | error _ => simp only [hs] at h; cases h
      | ok vs =>
          simp only [hs] at h
          cases vs with
          | tag c p =>
              by_cases hceq : (c == ctor) = true
              · simp only [hceq, ↓reduceIte] at h
                cases hm : evalCoreStmts loopFuel ({ name := payloadBind, isMutable := false, value := .int p } :: env) matchBody with
                | error _ => simp only [hm] at h; cases h
                | ok bodyEnv =>
                    simp only [hm, Except.ok.injEq] at h
                    subst h
                    have hle : ({ name := payloadBind, isMutable := false, value := .int p } :: env).length ≤ bodyEnv.length :=
                      evalCoreStmts_preserves_min_length loopFuel _ bodyEnv matchBody hm
                    simp only [List.length_cons] at hle
                    unfold exitLexicalScope
                    rw [List.length_drop]
                    omega
              · simp only [hceq, Bool.false_eq_true, ↓reduceIte] at h
                cases hf : evalCoreStmts loopFuel env fallthrough with
                | error _ => simp only [hf] at h; cases h
                | ok fallEnv =>
                    simp only [hf, Except.ok.injEq] at h
                    subst h
                    have hle : env.length ≤ fallEnv.length :=
                      evalCoreStmts_preserves_min_length loopFuel env fallEnv fallthrough hf
                    unfold exitLexicalScope
                    rw [List.length_drop]
                    omega
          | int _ | bool _ | unit =>
              cases hf : evalCoreStmts loopFuel env fallthrough with
              | error _ => simp only [hf] at h; cases h
              | ok fallEnv =>
                  simp only [hf, Except.ok.injEq] at h
                  subst h
                  have hle : env.length ≤ fallEnv.length :=
                    evalCoreStmts_preserves_min_length loopFuel env fallEnv fallthrough hf
                  unfold exitLexicalScope
                  rw [List.length_drop]
                  omega
  | loop cond body =>
      cases loopFuel with
      | zero => simp only [evalCoreStmt] at h; cases h
      | succ k =>
          simp only [evalCoreStmt] at h
          cases hc : evalCoreExpr env cond with
          | error _ => simp only [hc] at h; cases h
          | ok vc =>
              simp only [hc] at h
              cases vc with
              | bool b =>
                  cases b with
                  | false =>
                      simp only [Except.ok.injEq] at h
                      subst h
                      exact Nat.le_refl _
                  | true =>
                      cases hb : evalCoreStmts k env body with
                      | error _ => simp only [hb] at h; cases h
                      | ok bodyEnv =>
                          simp only [hb] at h
                          have hle : env.length ≤ bodyEnv.length :=
                            evalCoreStmts_preserves_min_length k env bodyEnv body hb
                          have h1len : (exitLexicalScope env.length bodyEnv).length = env.length := by
                            unfold exitLexicalScope
                            rw [List.length_drop]
                            omega
                          have hrec :=
                            evalCoreStmt_preserves_min_length k (exitLexicalScope env.length bodyEnv)
                              env' (.loop cond body) h
                          omega
              | int _ | tag _ _ | unit => cases h
  | scope body =>
      simp only [evalCoreStmt] at h
      cases hb : evalCoreStmts loopFuel env body with
      | error _ => simp only [hb] at h; cases h
      | ok bodyEnv =>
          simp only [hb, Except.ok.injEq] at h
          subst h
          have hle : env.length ≤ bodyEnv.length :=
            evalCoreStmts_preserves_min_length loopFuel env bodyEnv body hb
          unfold exitLexicalScope
          rw [List.length_drop]
          omega
termination_by (loopFuel, sizeOf s)

where
  evalCoreStmts_preserves_min_length (loopFuel : Nat) (env env' : CoreEnv)
      (ss : List CoreStmt) (h : evalCoreStmts loopFuel env ss = .ok env') :
      env.length ≤ env'.length := by
    cases ss with
    | nil =>
        simp only [evalCoreStmts, Except.ok.injEq] at h
        subst h
        exact Nat.le_refl _
    | cons s rest =>
        simp only [evalCoreStmts] at h
        cases hs : evalCoreStmt loopFuel env s with
        | error _ => simp only [hs] at h; cases h
        | ok env1 =>
            simp only [hs] at h
            have h1 := evalCoreStmt_preserves_min_length loopFuel env env1 s hs
            have h2 := evalCoreStmts_preserves_min_length loopFuel env1 env' rest h
            omega
  termination_by (loopFuel, sizeOf ss)

private theorem desugarFork_preserves_length (loopFuel : Nat) (env env' : CoreEnv)
    (branches : List (SurfaceExpr × List SurfaceStmt)) (miss : List SurfaceStmt)
    (h : evalCoreStmt loopFuel env (desugarFork branches miss) = .ok env') :
    env'.length = env.length := by
  cases branches with
  | nil =>
      simp only [desugarFork, evalCoreStmt] at h
      cases hm : evalCoreStmts loopFuel env (desugarStmts miss) with
      | error _ => simp only [hm] at h; cases h
      | ok missEnv =>
          simp only [hm, Except.ok.injEq] at h
          subst h
          have hle := evalCoreStmt_preserves_min_length.evalCoreStmts_preserves_min_length
            loopFuel env missEnv (desugarStmts miss) hm
          unfold exitLexicalScope
          rw [List.length_drop]
          omega
  | cons br rest =>
      rcases br with ⟨cond, body⟩
      simp only [desugarFork, evalCoreStmt] at h
      cases hc : evalCoreExpr env (desugarExpr cond) with
      | error _ => simp only [hc] at h; cases h
      | ok vc =>
          simp only [hc] at h
          cases vc with
          | bool b =>
              cases b with
              | true =>
                  cases ht : evalCoreStmts loopFuel env (desugarStmts body) with
                  | error _ => simp only [ht] at h; cases h
                  | ok bodyEnv =>
                      simp only [ht, Except.ok.injEq] at h
                      subst h
                      have hle := evalCoreStmt_preserves_min_length.evalCoreStmts_preserves_min_length
                        loopFuel env bodyEnv (desugarStmts body) ht
                      unfold exitLexicalScope
                      rw [List.length_drop]
                      omega
              | false =>
                  cases hf : evalCoreStmts loopFuel env [desugarFork rest miss] with
                  | error _ => simp only [hf] at h; cases h
                  | ok elseEnv =>
                      simp only [hf, Except.ok.injEq] at h
                      subst h
                      have hle := evalCoreStmt_preserves_min_length.evalCoreStmts_preserves_min_length
                        loopFuel env elseEnv [desugarFork rest miss] hf
                      unfold exitLexicalScope
                      rw [List.length_drop]
                      omega
          | int _ | tag _ _ | unit => cases h

private theorem desugarSift_preserves_length (loopFuel : Nat) (env env' : CoreEnv)
    (scrut : CoreExpr) (casesList : List (String × String × List SurfaceStmt))
    (miss : List SurfaceStmt)
    (h : evalCoreStmt loopFuel env (desugarSift scrut casesList miss) = .ok env') :
    env'.length = env.length := by
  cases casesList with
  | nil =>
      simp only [desugarSift, evalCoreStmt] at h
      cases hb : evalCoreStmts loopFuel env [.eval scrut, .scope (desugarStmts miss)] with
      | error _ => simp only [hb] at h; cases h
      | ok bodyEnv =>
          simp only [hb, Except.ok.injEq] at h
          subst h
          have hle := evalCoreStmt_preserves_min_length.evalCoreStmts_preserves_min_length
            loopFuel env bodyEnv [.eval scrut, .scope (desugarStmts miss)] hb
          unfold exitLexicalScope
          rw [List.length_drop]
          omega
  | cons arm rest =>
      rcases arm with ⟨ctor, payloadBind, body⟩
      simp only [desugarSift, evalCoreStmt] at h
      cases hs : evalCoreExpr env scrut with
      | error _ => simp only [hs] at h; cases h
      | ok vs =>
          simp only [hs] at h
          cases vs with
          | tag c p =>
              by_cases hceq : (c == ctor) = true
              · simp only [hceq, ↓reduceIte] at h
                cases hm : evalCoreStmts loopFuel ({ name := payloadBind, isMutable := false, value := .int p } :: env) (desugarStmts body) with
                | error _ => simp only [hm] at h; cases h
                | ok bodyEnv =>
                    simp only [hm, Except.ok.injEq] at h
                    subst h
                    have hle := evalCoreStmt_preserves_min_length.evalCoreStmts_preserves_min_length
                      loopFuel ({ name := payloadBind, isMutable := false, value := .int p } :: env)
                      bodyEnv (desugarStmts body) hm
                    simp only [List.length_cons] at hle
                    unfold exitLexicalScope
                    rw [List.length_drop]
                    omega
              · simp only [hceq, Bool.false_eq_true, ↓reduceIte] at h
                cases hf : evalCoreStmts loopFuel env [desugarSift scrut rest miss] with
                | error _ => simp only [hf] at h; cases h
                | ok fallEnv =>
                    simp only [hf, Except.ok.injEq] at h
                    subst h
                    have hle := evalCoreStmt_preserves_min_length.evalCoreStmts_preserves_min_length
                      loopFuel env fallEnv [desugarSift scrut rest miss] hf
                    unfold exitLexicalScope
                    rw [List.length_drop]
                    omega
          | int _ | bool _ | unit =>
              cases hf : evalCoreStmts loopFuel env [desugarSift scrut rest miss] with
              | error _ => simp only [hf] at h; cases h
              | ok fallEnv =>
                  simp only [hf, Except.ok.injEq] at h
                  subst h
                  have hle := evalCoreStmt_preserves_min_length.evalCoreStmts_preserves_min_length
                    loopFuel env fallEnv [desugarSift scrut rest miss] hf
                  unfold exitLexicalScope
                  rw [List.length_drop]
                  omega

private theorem coreExprSteps_trans {env : CoreEnv} {a b c : CoreExpr}
    (h1 : CoreExprSteps env a b) (h2 : CoreExprSteps env b c) :
    CoreExprSteps env a c := by
  induction h1 with
  | refl _ => exact h2
  | step hs _ ih => exact .step hs (ih h2)

private theorem coreExprSteps_lift {env : CoreEnv} {f : CoreExpr → CoreExpr}
    (hf : ∀ {x y}, CoreExprStep env x y → CoreExprStep env (f x) (f y))
    {a b : CoreExpr} (h : CoreExprSteps env a b) :
    CoreExprSteps env (f a) (f b) := by
  induction h with
  | refl _ => exact .refl _
  | step hs _ ih => exact .step (hf hs) ih

private theorem coreExprStep_preserves_eval {env : CoreEnv} {e₁ e₂ : CoreExpr}
    (h : CoreExprStep env e₁ e₂) :
    evalCoreExpr env e₁ = evalCoreExpr env e₂ := by
  induction h with
  | varLookup hlook =>
      simp only [evalCoreExpr, hlook]
  | binOpLhs _ ih =>
      simp only [evalCoreExpr, ih]
  | binOpRhs _ ih =>
      simp only [evalCoreExpr, ih]
  | binOpBeta hbin =>
      simp only [evalCoreExpr, hbin]
  | notCong _ ih =>
      simp only [evalCoreExpr, ih]
  | notBeta b =>
      simp only [evalCoreExpr]
  | condGuard _ ih =>
      simp only [evalCoreExpr, ih]
  | condTrue t f =>
      simp only [evalCoreExpr]
  | condFalse t f =>
      simp only [evalCoreExpr]

private theorem coreExprSteps_preserves_eval {env : CoreEnv} {e₁ e₂ : CoreExpr}
    (h : CoreExprSteps env e₁ e₂) :
    evalCoreExpr env e₁ = evalCoreExpr env e₂ := by
  induction h with
  | refl _ => rfl
  | step hs _ ih => exact (coreExprStep_preserves_eval hs).trans ih

private theorem evalCoreExpr_implies_steps {env : CoreEnv} {e : CoreExpr} {v : CoreVal}
    (h : evalCoreExpr env e = .ok v) :
    CoreExprSteps env e (.lit v) := by
  induction e generalizing v with
  | lit v0 =>
      simp only [evalCoreExpr, Except.ok.injEq] at h
      subst h
      exact .refl _
  | var x =>
      simp only [evalCoreExpr] at h
      cases hlook : lookupEnv env x with
      | none => simp only [hlook] at h; cases h
      | some entry =>
          simp only [hlook, Except.ok.injEq] at h
          subst h
          exact .step (.varLookup hlook) (.refl _)
  | binOp op l r ihl ihr =>
      simp only [evalCoreExpr] at h
      cases hl : evalCoreExpr env l with
      | error _ => simp only [hl] at h; cases h
      | ok vl =>
          simp only [hl] at h
          cases hr : evalCoreExpr env r with
          | error _ => simp only [hr] at h; cases h
          | ok vr =>
              simp only [hr] at h
              have hsl : CoreExprSteps env (.binOp op l r) (.binOp op (.lit vl) r) :=
                coreExprSteps_lift CoreExprStep.binOpLhs (ihl hl)
              have hsr : CoreExprSteps env (.binOp op (.lit vl) r) (.binOp op (.lit vl) (.lit vr)) :=
                coreExprSteps_lift CoreExprStep.binOpRhs (ihr hr)
              exact coreExprSteps_trans hsl (coreExprSteps_trans hsr (.step (.binOpBeta h) (.refl _)))
  | unaryNot e ih =>
      simp only [evalCoreExpr] at h
      cases he : evalCoreExpr env e with
      | error _ => simp only [he] at h; cases h
      | ok ve =>
          simp only [he] at h
          cases ve with
          | bool b =>
              simp only [Except.ok.injEq] at h
              subst h
              exact coreExprSteps_trans
                (coreExprSteps_lift CoreExprStep.notCong (ih he))
                (.step (.notBeta b) (.refl _))
          | int _ | tag _ _ | unit => cases h
  | cond c t f ihc iht ihf =>
      simp only [evalCoreExpr] at h
      cases hc : evalCoreExpr env c with
      | error _ => simp only [hc] at h; cases h
      | ok vc =>
          simp only [hc] at h
          cases vc with
          | bool b =>
              cases b with
              | true =>
                  exact coreExprSteps_trans
                    (coreExprSteps_lift CoreExprStep.condGuard (ihc hc))
                    (.step (.condTrue t f) (iht h))
              | false =>
                  exact coreExprSteps_trans
                    (coreExprSteps_lift CoreExprStep.condGuard (ihc hc))
                    (.step (.condFalse t f) (ihf h))
          | int _ | tag _ _ | unit => cases h

/-! ## Bounded Public Headline Theorems -/

/--
**Pure Expression Desugaring Soundness**:
Desugaring any surface Fate expression (`add`, `sub`, `eq`, `lt`, short-circuit
`and`, `not`, tags, literals, variables) into Core IR preserves exact evaluation
results and error behavior for every environment.
-/
theorem desugar_preserves_expr (env : CoreEnv) (e : SurfaceExpr) :
    evalCoreExpr env (desugarExpr e) = evalSurfaceExpr env e := by
  induction e with
  | litInt _ | litBool _ | litTag _ _ | litUnit | var _ => rfl
  | add l r ihl ihr => simp only [desugarExpr, evalCoreExpr, evalSurfaceExpr, ihl, ihr]
  | sub l r ihl ihr => simp only [desugarExpr, evalCoreExpr, evalSurfaceExpr, ihl, ihr]
  | eq l r ihl ihr => simp only [desugarExpr, evalCoreExpr, evalSurfaceExpr, ihl, ihr]
  | lt l r ihl ihr => simp only [desugarExpr, evalCoreExpr, evalSurfaceExpr, ihl, ihr]
  | not e ih => simp only [desugarExpr, evalCoreExpr, evalSurfaceExpr, ih]
  | and l r ihl ihr =>
      simp only [desugarExpr, evalCoreExpr, evalSurfaceExpr, ihl]
      cases evalSurfaceExpr env l with
      | error _ => rfl
      | ok vl =>
          cases vl with
          | bool b =>
              cases b with
              | true => exact ihr
              | false => rfl
          | int _ | tag _ _ | unit => rfl

private theorem desugar_preserves_eval_mutual :
    ∀ (loopFuel : Nat),
      (∀ (env : CoreEnv) (s : SurfaceStmt),
        evalCoreStmt loopFuel env (desugarStmt s) = evalSurfaceStmt loopFuel env s) ∧
      (∀ (env : CoreEnv) (ss : List SurfaceStmt),
        evalCoreStmts loopFuel env (desugarStmts ss) = evalSurfaceStmts loopFuel env ss) := by
  intro loopFuel
  induction loopFuel with
  | zero =>
      exact desugar_at_fuel 0 (fun _ h => absurd h (Nat.not_lt_zero _))
  | succ k ih =>
      exact desugar_at_fuel (k + 1) (fun m hm => by
        have hle : m ≤ k := Nat.lt_succ_iff.mp hm
        exact desugar_at_fuel_le k ih m hle)
where
  desugar_at_fuel_le (k : Nat)
      (hk : (∀ (env : CoreEnv) (s : SurfaceStmt),
              evalCoreStmt k env (desugarStmt s) = evalSurfaceStmt k env s) ∧
            (∀ (env : CoreEnv) (ss : List SurfaceStmt),
              evalCoreStmts k env (desugarStmts ss) = evalSurfaceStmts k env ss))
      (m : Nat) (hm : m ≤ k) :
      (∀ (env : CoreEnv) (s : SurfaceStmt),
        evalCoreStmt m env (desugarStmt s) = evalSurfaceStmt m env s) ∧
      (∀ (env : CoreEnv) (ss : List SurfaceStmt),
        evalCoreStmts m env (desugarStmts ss) = evalSurfaceStmts m env ss) := by
    by_cases heq : m = k
    · subst heq; exact hk
    · cases m with
      | zero => exact desugar_at_fuel 0 (fun _ h => absurd h (Nat.not_lt_zero _))
      | succ m' =>
          have hlt : m' + 1 < k := by omega
          exact desugar_at_fuel (m' + 1) (fun j hj =>
            desugar_at_fuel_le k hk j (by omega))
  termination_by m

  desugar_at_fuel (fuel : Nat)
      (hprev : ∀ m < fuel,
        (∀ (env : CoreEnv) (s : SurfaceStmt),
          evalCoreStmt m env (desugarStmt s) = evalSurfaceStmt m env s) ∧
        (∀ (env : CoreEnv) (ss : List SurfaceStmt),
          evalCoreStmts m env (desugarStmts ss) = evalSurfaceStmts m env ss)) :
      (∀ (env : CoreEnv) (s : SurfaceStmt),
        evalCoreStmt fuel env (desugarStmt s) = evalSurfaceStmt fuel env s) ∧
      (∀ (env : CoreEnv) (ss : List SurfaceStmt),
        evalCoreStmts fuel env (desugarStmts ss) = evalSurfaceStmts fuel env ss) := by
    have hStmt : ∀ (n : Nat) (env : CoreEnv) (s : SurfaceStmt), sizeOf s ≤ n →
        evalCoreStmt fuel env (desugarStmt s) = evalSurfaceStmt fuel env s := by
      intro n
      induction n with
      | zero =>
          intro _ s hsz
          cases s with
          | firm _ _ => simp only [SurfaceStmt.firm.sizeOf_spec] at hsz; omega
          | flex _ _ => simp only [SurfaceStmt.flex.sizeOf_spec] at hsz; omega
          | save _ _ => simp only [SurfaceStmt.save.sizeOf_spec] at hsz; omega
          | fork _ _ => simp only [SurfaceStmt.fork.sizeOf_spec] at hsz; omega
          | sift _ _ _ => simp only [SurfaceStmt.sift.sizeOf_spec] at hsz; omega
          | walk _ _ => simp only [SurfaceStmt.walk.sizeOf_spec] at hsz; omega
          | block _ => simp only [SurfaceStmt.block.sizeOf_spec] at hsz; omega
      | succ n ih =>
          have ihList : ∀ (env : CoreEnv) (ss : List SurfaceStmt), sizeOf ss ≤ n →
              evalCoreStmts fuel env (desugarStmts ss) = evalSurfaceStmts fuel env ss := by
            intro env ss
            induction ss generalizing env with
            | nil =>
                intro _
                simp only [desugarStmts, evalCoreStmts, evalSurfaceStmts]
            | cons hd tl ihtl =>
                intro hsz
                simp only [desugarStmts, evalCoreStmts, evalSurfaceStmts]
                have hhd : sizeOf hd ≤ n := by
                  simp only [List.cons.sizeOf_spec] at hsz; omega
                have htl : sizeOf tl ≤ n := by
                  simp only [List.cons.sizeOf_spec] at hsz; omega
                rw [ih env hd hhd]
                cases evalSurfaceStmt fuel env hd with
                | error _ => rfl
                | ok env1 => exact ihtl env1 htl
          have ihFork : ∀ (env : CoreEnv) (branches : List (SurfaceExpr × List SurfaceStmt))
              (miss : List SurfaceStmt), sizeOf branches + sizeOf miss ≤ n →
              evalCoreStmt fuel env (desugarFork branches miss) =
                evalSurfaceFork fuel env branches miss := by
            intro env branches
            induction branches generalizing env with
            | nil =>
                intro miss hsz
                have hmiss : sizeOf miss ≤ n := by omega
                simp only [desugarFork, evalCoreStmt, evalSurfaceFork, ihList env miss hmiss]
            | cons br rest ihrest =>
                intro miss hsz
                rcases br with ⟨cond, body⟩
                have hbody : sizeOf body ≤ n := by
                  simp only [List.cons.sizeOf_spec, Prod.mk.sizeOf_spec] at hsz; omega
                have hrest : sizeOf rest + sizeOf miss ≤ n := by
                  simp only [List.cons.sizeOf_spec, Prod.mk.sizeOf_spec] at hsz; omega
                simp only [desugarFork, evalCoreStmt, evalSurfaceFork, desugar_preserves_expr]
                cases evalSurfaceExpr env cond with
                | error _ => rfl
                | ok vc =>
                    cases vc with
                    | bool b =>
                        cases b with
                        | true =>
                            simp only [ihList env body hbody]
                        | false =>
                            simp only [evalCoreStmts]
                            cases hrec : evalCoreStmt fuel env (desugarFork rest miss) with
                            | error _ =>
                                rw [← ihrest env miss hrest, hrec]
                            | ok env1 =>
                                have hlen := desugarFork_preserves_length fuel env env1 rest miss hrec
                                rw [← ihrest env miss hrest, hrec]
                                dsimp only
                                congr 1
                                unfold exitLexicalScope
                                rw [hlen, Nat.sub_self, List.drop_zero]
                    | int _ | tag _ _ | unit => rfl
          have ihSift : ∀ (env : CoreEnv) (scrut : CoreExpr) (v : CoreVal)
              (casesList : List (String × String × List SurfaceStmt)) (miss : List SurfaceStmt),
              sizeOf casesList + sizeOf miss ≤ n →
              evalCoreExpr env scrut = .ok v →
              evalCoreStmt fuel env (desugarSift scrut casesList miss) =
                evalSurfaceSift fuel env v casesList miss := by
            intro env scrut v casesList
            induction casesList generalizing env with
            | nil =>
                intro miss hsz hscrut
                have hmiss : sizeOf miss ≤ n := by omega
                simp only [desugarSift, evalCoreStmt, evalCoreStmts, evalSurfaceSift, hscrut,
                  ihList env miss hmiss]
                cases hms : evalSurfaceStmts fuel env miss with
                | error _ => rfl
                | ok missEnv =>
                    have hle : env.length ≤ missEnv.length := by
                      rw [← ihList env miss hmiss] at hms
                      exact evalCoreStmt_preserves_min_length.evalCoreStmts_preserves_min_length
                        fuel env missEnv (desugarStmts miss) hms
                    dsimp only
                    congr 1
                    exact exitLexicalScope_idem env.length missEnv hle
            | cons arm rest ihrest =>
                intro miss hsz hscrut
                rcases arm with ⟨ctor, payloadBind, body⟩
                have hbody : sizeOf body ≤ n := by
                  simp only [List.cons.sizeOf_spec, Prod.mk.sizeOf_spec] at hsz; omega
                have hrest : sizeOf rest + sizeOf miss ≤ n := by
                  simp only [List.cons.sizeOf_spec, Prod.mk.sizeOf_spec] at hsz; omega
                simp only [desugarSift, evalCoreStmt, hscrut]
                cases v with
                | tag c p =>
                    simp only [evalSurfaceSift]
                    by_cases hceq : (c == ctor) = true
                    · simp only [hceq, ↓reduceIte, ihList _ body hbody]
                    · simp only [hceq, Bool.false_eq_true, ↓reduceIte, evalCoreStmts]
                      cases hrec : evalCoreStmt fuel env (desugarSift scrut rest miss) with
                      | error _ =>
                          rw [← ihrest env miss hrest hscrut, hrec]
                      | ok env1 =>
                          have hlen := desugarSift_preserves_length fuel env env1 scrut rest miss hrec
                          rw [← ihrest env miss hrest hscrut, hrec]
                          dsimp only
                          congr 1
                          unfold exitLexicalScope
                          rw [hlen, Nat.sub_self, List.drop_zero]
                | int _ | bool _ | unit =>
                    simp only [evalSurfaceSift, evalCoreStmts]
                    cases hrec : evalCoreStmt fuel env (desugarSift scrut rest miss) with
                    | error _ =>
                        rw [← ihrest env miss hrest hscrut, hrec]
                    | ok env1 =>
                        have hlen := desugarSift_preserves_length fuel env env1 scrut rest miss hrec
                        rw [← ihrest env miss hrest hscrut, hrec]
                        dsimp only
                        congr 1
                        unfold exitLexicalScope
                        rw [hlen, Nat.sub_self, List.drop_zero]
          intro env s hsz
          cases s with
          | firm name init =>
              simp only [desugarStmt, evalCoreStmt, evalSurfaceStmt, desugar_preserves_expr]
          | flex name init =>
              simp only [desugarStmt, evalCoreStmt, evalSurfaceStmt, desugar_preserves_expr]
          | save name val =>
              simp only [desugarStmt, evalCoreStmt, evalSurfaceStmt, desugar_preserves_expr]
          | fork branches miss =>
              have hfm : sizeOf branches + sizeOf miss ≤ n := by
                simp only [SurfaceStmt.fork.sizeOf_spec] at hsz; omega
              simp only [desugarStmt, evalSurfaceStmt]
              exact ihFork env branches miss hfm
          | sift scrut casesList miss =>
              have hsm : sizeOf casesList + sizeOf miss ≤ n := by
                simp only [SurfaceStmt.sift.sizeOf_spec] at hsz; omega
              simp only [desugarStmt, evalSurfaceStmt]
              cases hse : evalSurfaceExpr env scrut with
              | error err =>
                  have hce : evalCoreExpr env (desugarExpr scrut) = .error err := by
                    rw [desugar_preserves_expr]; exact hse
                  cases casesList with
                  | nil =>
                      simp only [desugarSift, evalCoreStmt, evalCoreStmts, hce]
                  | cons arm rest =>
                      rcases arm with ⟨ctor, payloadBind, body⟩
                      simp only [desugarSift, evalCoreStmt, hce]
              | ok v =>
                  have hce : evalCoreExpr env (desugarExpr scrut) = .ok v := by
                    rw [desugar_preserves_expr]; exact hse
                  exact ihSift env (desugarExpr scrut) v casesList miss hsm hce
          | walk cond body =>
              cases fuel with
              | zero =>
                  simp only [desugarStmt, evalCoreStmt, evalSurfaceStmt]
              | succ k =>
                  simp only [desugarStmt, evalCoreStmt, evalSurfaceStmt, desugar_preserves_expr]
                  cases evalSurfaceExpr env cond with
                  | error _ => rfl
                  | ok vc =>
                      cases vc with
                      | bool b =>
                          cases b with
                          | false => rfl
                          | true =>
                              have hlt : k < k + 1 := Nat.lt_succ_self k
                              have hprevK := hprev k hlt
                              rw [hprevK.2 env body]
                              cases evalSurfaceStmts k env body with
                              | error _ => rfl
                              | ok bodyEnv =>
                                  have hloop := hprevK.1 (exitLexicalScope env.length bodyEnv) (.walk cond body)
                                  simp only [desugarStmt] at hloop
                                  exact hloop
                      | int _ | tag _ _ | unit => rfl
          | block body =>
              have hb : sizeOf body ≤ n := by
                simp only [SurfaceStmt.block.sizeOf_spec] at hsz; omega
              simp only [desugarStmt, evalCoreStmt, evalSurfaceStmt, ihList env body hb]
    have hStmtAll : ∀ env s, evalCoreStmt fuel env (desugarStmt s) = evalSurfaceStmt fuel env s :=
      fun env s => hStmt (sizeOf s) env s (Nat.le_refl _)
    have hStmtsAll : ∀ env ss, evalCoreStmts fuel env (desugarStmts ss) = evalSurfaceStmts fuel env ss := by
      intro env ss
      induction ss generalizing env with
      | nil =>
          simp only [desugarStmts, evalCoreStmts, evalSurfaceStmts]
      | cons hd tl ih =>
          simp only [desugarStmts, evalCoreStmts, evalSurfaceStmts, hStmtAll]
          cases evalSurfaceStmt fuel env hd with
          | error _ => rfl
          | ok env1 => exact ih env1
    exact ⟨hStmtAll, hStmtsAll⟩

/--
**Surface-to-Core Desugaring Semantic Preservation**:
For every loop fuel bound, environment, and surface Fate statement (`firm`,
`flex`, `save`, `fork`/`case`/`miss`, `sift`/`case`/`miss`, `walk`, `block`),
evaluating the lowered Core IR produces the exact same result and environment
as evaluating the surface statement directly.
-/
theorem desugar_preserves_eval (loopFuel : Nat) (env : CoreEnv) (s : SurfaceStmt) :
    evalCoreStmt loopFuel env (desugarStmt s) = evalSurfaceStmt loopFuel env s :=
  (desugar_preserves_eval_mutual loopFuel).1 env s

/--
**Pure Desugared Expression Confluence and Unique Normal Form**:
For any pure surface expression `e` that evaluates to `v` in `env`, ANY two
arbitrary-order small-step reduction paths from `desugarExpr e` to `e₁` and `e₂`
rejoin at the unique literal normal form `.lit v`.
-/
theorem desugared_expr_confluent {env : CoreEnv} {e : SurfaceExpr} {v : CoreVal}
    {e₁ e₂ : CoreExpr}
    (heval : evalSurfaceExpr env e = .ok v)
    (h1 : CoreExprSteps env (desugarExpr e) e₁)
    (h2 : CoreExprSteps env (desugarExpr e) e₂) :
    CoreExprSteps env e₁ (.lit v) ∧ CoreExprSteps env e₂ (.lit v) ∧
      (∀ v₁ v₂, e₁ = .lit v₁ → e₂ = .lit v₂ → v₁ = v₂) := by
  have hc : evalCoreExpr env (desugarExpr e) = .ok v := by
    rw [desugar_preserves_expr]
    exact heval
  have he1 : evalCoreExpr env e₁ = .ok v := (coreExprSteps_preserves_eval h1).symm.trans hc
  have he2 : evalCoreExpr env e₂ = .ok v := (coreExprSteps_preserves_eval h2).symm.trans hc
  refine ⟨evalCoreExpr_implies_steps he1, evalCoreExpr_implies_steps he2, ?_⟩
  intro v₁ v₂ hlit1 hlit2
  subst hlit1; subst hlit2
  simp only [evalCoreExpr, Except.ok.injEq] at he1 he2
  exact he1.trans he2.symm

/--
**Lexical Binding Isolation Theorem**:
Shadowing an outer variable `x` inside a lexical scope (`block`/`fork`/`sift`/
`walk`) with a local `flex x` and mutating it via `save x` NEVER alters or
clobbers the outer binding of `x` (returning the outer environment unchanged).
-/
theorem core_scope_isolates_shadowed_mutation (loopFuel : Nat) (env : CoreEnv)
    (x : String) (initExpr updateExpr : SurfaceExpr) (vInit vUpd : CoreVal)
    (hInit : evalSurfaceExpr env initExpr = .ok vInit)
    (hUpd : evalSurfaceExpr ({ name := x, isMutable := true, value := vInit } :: env)
      updateExpr = .ok vUpd) :
    evalCoreStmt loopFuel env
      (desugarStmt (.block [.flex x initExpr, .save x updateExpr])) = .ok env := by
  rw [desugar_preserves_eval]
  simp only [evalSurfaceStmt, evalSurfaceStmts, hInit, hUpd, assignEnv,
    beq_self_eq_true, ↓reduceIte]
  congr 1
  unfold exitLexicalScope
  simp only [List.length_cons, Nat.add_sub_cancel_left, List.drop_one, List.tail_cons]

/--
**Immutable `firm` Mutation Rejection (Negative Control)**:
Attempting `save x, val` when the innermost binding of `x` is `firm`
(`isMutable = false`) is strictly rejected with `.error (.immutableAssign x)`
in both surface semantics and lowered Core IR.
-/
theorem firm_mutation_rejected (loopFuel : Nat) (env : CoreEnv)
    (x : String) (vOld vNew : CoreVal) (valExpr : SurfaceExpr)
    (hVal : evalSurfaceExpr ({ name := x, isMutable := false, value := vOld } :: env)
      valExpr = .ok vNew) :
    evalCoreStmt loopFuel ({ name := x, isMutable := false, value := vOld } :: env)
      (desugarStmt (.save x valExpr)) = .error (.immutableAssign x) := by
  rw [desugar_preserves_eval]
  simp only [evalSurfaceStmt, hVal, assignEnv, beq_self_eq_true, Bool.false_eq_true, ↓reduceIte]

/-! ## Paired Mis-Desugaring Negative Control and Computable Witnesses -/

/--
Intentionally buggy lowering that forgets lexical scope isolation on `block`
by converting a shadowed `flex` directly into an outer `assign`.
-/
def buggyScopeFlatten (x : String) (initVal : CoreExpr) : CoreStmt :=
  .assign x initVal

/--
**Mis-Desugaring Rejection (Negative Control)**:
A buggy lowering that flattens an inner shadowed `flex x` into an outer `assign`
clobbers outer `x` from `1` to `99`, strictly diverging from surface semantics,
whereas canonical `desugarStmt` preserves `x = 1`.
-/
theorem misdesugared_shadow_rejected :
    let outerEnv : CoreEnv := [{ name := "x", isMutable := true, value := .int 1 }]
    let surfaceProg : SurfaceStmt := .block [.flex "x" (.litInt 99)]
    evalCoreStmt 5 outerEnv (desugarStmt surfaceProg) = evalSurfaceStmt 5 outerEnv surfaceProg ∧
      evalCoreStmt 5 outerEnv (buggyScopeFlatten "x" (.lit (.int 99))) ≠
        evalSurfaceStmt 5 outerEnv surfaceProg := by
  constructor
  · exact desugar_preserves_eval 5 _ _
  · intro h
    simp only [buggyScopeFlatten, evalCoreStmt, evalCoreExpr, assignEnv,
      evalSurfaceStmt, evalSurfaceStmts, evalSurfaceExpr, exitLexicalScope] at h
    cases h

/-- Non-vacuity positive control: `fork`/`sift`/`walk` countdown loop matches surface vs Core IR. -/
theorem desugar_walk_and_sift_witness :
    let initEnv : CoreEnv := [{ name := "n", isMutable := true, value := .int 3 }]
    let prog : SurfaceStmt :=
      .walk (.lt (.litInt 0) (.var "n"))
        [ .sift (.litTag "step" 1)
            [("step", "d", [.save "n" (.sub (.var "n") (.var "d"))])]
            [] ]
    evalCoreStmt 5 initEnv (desugarStmt prog) =
      .ok [{ name := "n", isMutable := true, value := .int 0 }] ∧
    evalSurfaceStmt 5 initEnv prog =
      .ok [{ name := "n", isMutable := true, value := .int 0 }] := by
  have hSurf :
      evalSurfaceStmt 5 [{ name := "n", isMutable := true, value := .int 3 }]
        (.walk (.lt (.litInt 0) (.var "n"))
          [ .sift (.litTag "step" 1)
              [("step", "d", [.save "n" (.sub (.var "n") (.var "d"))])]
              [] ]) =
      .ok [{ name := "n", isMutable := true, value := .int 0 }] := by
    simp only [evalSurfaceStmt, evalSurfaceStmts, evalSurfaceSift, evalSurfaceExpr,
      evalBinOp, lookupEnv, assignEnv, exitLexicalScope]
    rfl
  exact ⟨(desugar_preserves_eval 5 _ _).trans hSurf, hSurf⟩

/-- Negative control: `firm` binding followed by `save` is rejected. -/
theorem desugar_firm_save_rejected_witness :
    evalCoreStmts 5 [] (desugarStmts [.firm "k" (.litInt 7), .save "k" (.litInt 8)]) =
      .error (.immutableAssign "k") := by
  simp only [desugarStmts, desugarStmt, desugarExpr, evalCoreStmts, evalCoreStmt,
    evalCoreExpr, assignEnv]
  rfl

end MicroKernel
