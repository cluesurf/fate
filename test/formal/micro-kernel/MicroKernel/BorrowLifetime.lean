/-!
# Affine Borrow Exclusivity, Move Consumption, and Lexical Lifetime Soundness

Scope:
- Formalizes Fate's affine ownership, shared/mutable borrow exclusivity, move
  consumption, and nested lexical scope lifetimes mirroring
  `deck/compiler/code/check/frontier/borrow-lifetime.fate`.
- Represents slots (`SlotEntry`) with lexical owner scope depth (`0` = root,
  larger depth = shorter inner scope) and `OwnershipState` (`owned` / `moved`),
  plus active loans (`ActiveLoan`) tracking `BorrowKind` (`shared` / `mutable`)
  and `borrowScope`.
- Formalizes fail-closed state transitions (`stepBorrow`, `runBorrowOps`) for
  `alloc`, `useVal`, `moveVal`, `borrow`, `releaseLoan`, `enterScope`, and
  `exitScope`.
- Proves:
  1. `borrow_step_preserves_valid` / `no_aliasing_mut_and_any`: every valid
     execution preserves slot uniqueness, scope containment, zero dangling loans
     on scope exit, and strict mutable exclusivity (NEVER simultaneous
     mutable+mutable or mutable+shared borrows on the same slot).
  2. `use_after_move_rejected`: using, moving, or borrowing a moved slot is
     strictly rejected with `.error (.useAfterMove slot)`.
  3. `borrow_outlives_owner_rejected`: creating a borrow targeting an outer
     scope (`targetScope < ownerScope`) is strictly rejected with
     `.error (.borrowOutlivesOwner slot ownerScope targetScope)`.
  4. `reborrow_after_release_safe`: releasing a loan (either explicitly via NLL
     `releaseLoan` or via lexical `exitScope`) restores safe sequential
     re-borrowing for any combination of shared and mutable kinds.

Does not prove:
- Sub-field disjoint projection borrowing (`a.x` vs `a.y` simultaneously mutable)
  or interior mutability primitives (`Cell`/`Mutex`).
- Control-flow-graph liveness inference of non-lexical release points (this
  module mechanizes the borrow-state machine and safety invariants after release
  points are placed).
-/

namespace MicroKernel

/-! ## Ownership, Borrow Kinds, Lexical Scopes, and State Representation -/

abbrev SlotId := Nat
abbrev ScopeDepth := Nat

/-- Borrow mutability mirroring `borrow-mutability` in `borrow-lifetime.fate`. -/
inductive BorrowKind where
  | shared
  | mutable
  deriving DecidableEq, Repr, BEq

/-- Affine ownership status of a slot. -/
inductive OwnershipState where
  | owned
  | moved
  deriving DecidableEq, Repr, BEq

/-- A lexical binding slot with its owning scope depth (`0` = outermost). -/
structure SlotEntry where
  slot : SlotId
  ownerScope : ScopeDepth
  ownership : OwnershipState
  deriving DecidableEq, Repr, BEq

/-- An active shared or exclusive mutable loan over `slot` valid through `borrowScope`. -/
structure ActiveLoan where
  loanId : Nat
  slot : SlotId
  kind : BorrowKind
  borrowScope : ScopeDepth
  deriving DecidableEq, Repr, BEq

/-- Complete borrow-checker state at a program point. -/
structure BorrowState where
  currentScope : ScopeDepth
  slots : List SlotEntry
  loans : List ActiveLoan
  nextLoanId : Nat
  deriving DecidableEq, Repr, BEq

/-- Empty initial borrow-checker state at root scope `0`. -/
def BorrowState.empty : BorrowState :=
  { currentScope := 0, slots := [], loans := [], nextLoanId := 0 }

/-- Fail-closed borrow-checking errors. -/
inductive BorrowError where
  | duplicateSlot (slot : SlotId)
  | unknownSlot (slot : SlotId)
  | useAfterMove (slot : SlotId)
  | moveWhileBorrowed (slot : SlotId)
  | useWhileMutableBorrowed (slot : SlotId)
  | mutableAliasConflict (slot : SlotId)
  | sharedWhileMutableConflict (slot : SlotId)
  | borrowOutlivesOwner (slot : SlotId) (ownerScope targetScope : ScopeDepth)
  | invalidTargetScope (targetScope currentScope : ScopeDepth)
  | unknownLoan (loanId : Nat)
  | scopeUnderflow
  deriving DecidableEq, Repr, BEq

/-- Borrow-checker transition operations. -/
inductive BorrowOp where
  | alloc (slot : SlotId)
  | useVal (slot : SlotId)
  | moveVal (slot : SlotId)
  | borrow (slot : SlotId) (kind : BorrowKind) (targetScope : ScopeDepth)
  | releaseLoan (loanId : Nat)
  | enterScope
  | exitScope
  deriving DecidableEq, Repr, BEq

/-! ## Executable State Queries and Transition Function -/

/-- Find a slot entry by id. -/
def findSlot : List SlotEntry → SlotId → Option SlotEntry
  | [], _ => none
  | s :: rest, id => if s.slot == id then some s else findSlot rest id

/-- True iff ANY active loan (shared or mutable) currently targets `id`. -/
def hasAnyLoan (loans : List ActiveLoan) (id : SlotId) : Bool :=
  loans.any (fun l => l.slot == id)

/-- True iff ANY active exclusive mutable loan currently targets `id`. -/
def hasMutableLoan (loans : List ActiveLoan) (id : SlotId) : Bool :=
  loans.any (fun l => l.slot == id && l.kind == .mutable)

/-- True iff a loan with `lid` is active. -/
def hasLoanId (loans : List ActiveLoan) (lid : Nat) : Bool :=
  loans.any (fun l => l.loanId == lid)

/-- Mark `id` as `.moved`, preserving all other slots. -/
def markSlotMoved (slots : List SlotEntry) (id : SlotId) : List SlotEntry :=
  slots.map (fun s => if s.slot == id then { s with ownership := .moved } else s)

/-- Single fail-closed borrow-checker transition step. -/
def stepBorrow (st : BorrowState) : BorrowOp → Except BorrowError BorrowState
  | .alloc slot =>
      match findSlot st.slots slot with
      | some _ => .error (.duplicateSlot slot)
      | none =>
          .ok { st with
            slots := { slot := slot, ownerScope := st.currentScope, ownership := .owned } :: st.slots }
  | .useVal slot =>
      match findSlot st.slots slot with
      | none => .error (.unknownSlot slot)
      | some s =>
          match s.ownership with
          | .moved => .error (.useAfterMove slot)
          | .owned =>
              if hasMutableLoan st.loans slot then
                .error (.useWhileMutableBorrowed slot)
              else
                .ok st
  | .moveVal slot =>
      match findSlot st.slots slot with
      | none => .error (.unknownSlot slot)
      | some s =>
          match s.ownership with
          | .moved => .error (.useAfterMove slot)
          | .owned =>
              if hasAnyLoan st.loans slot then
                .error (.moveWhileBorrowed slot)
              else
                .ok { st with slots := markSlotMoved st.slots slot }
  | .borrow slot kind targetScope =>
      match findSlot st.slots slot with
      | none => .error (.unknownSlot slot)
      | some s =>
          match s.ownership with
          | .moved => .error (.useAfterMove slot)
          | .owned =>
              if targetScope < s.ownerScope then
                .error (.borrowOutlivesOwner slot s.ownerScope targetScope)
              else if st.currentScope < targetScope then
                .error (.invalidTargetScope targetScope st.currentScope)
              else
                match kind with
                | .mutable =>
                    if hasAnyLoan st.loans slot then
                      .error (.mutableAliasConflict slot)
                    else
                      let loan : ActiveLoan := {
                        loanId := st.nextLoanId
                        slot := slot
                        kind := .mutable
                        borrowScope := targetScope
                      }
                      .ok { st with
                        loans := loan :: st.loans
                        nextLoanId := st.nextLoanId + 1 }
                | .shared =>
                    if hasMutableLoan st.loans slot then
                      .error (.sharedWhileMutableConflict slot)
                    else
                      let loan : ActiveLoan := {
                        loanId := st.nextLoanId
                        slot := slot
                        kind := .shared
                        borrowScope := targetScope
                      }
                      .ok { st with
                        loans := loan :: st.loans
                        nextLoanId := st.nextLoanId + 1 }
  | .releaseLoan lid =>
      if hasLoanId st.loans lid then
        .ok { st with loans := st.loans.filter (fun l => l.loanId != lid) }
      else
        .error (.unknownLoan lid)
  | .enterScope =>
      .ok { st with currentScope := st.currentScope + 1 }
  | .exitScope =>
      match st.currentScope with
      | 0 => .error .scopeUnderflow
      | d + 1 =>
          .ok { st with
            currentScope := d
            loans := st.loans.filter (fun l => decide (l.borrowScope ≤ d))
            slots := st.slots.filter (fun s => decide (s.ownerScope ≤ d)) }

/-- Execute a sequence of borrow-checker operations fail-closed. -/
def runBorrowOps (st : BorrowState) : List BorrowOp → Except BorrowError BorrowState
  | [] => .ok st
  | op :: rest =>
      match stepBorrow st op with
      | .error err => .error err
      | .ok st1 => runBorrowOps st1 rest

/-! ## Core Safety Invariant `BorrowStateValid` -/

/--
Exclusivity predicate on active loans: if a mutable loan targets `slot`, no
other distinct loan (mutable or shared) may simultaneously target `slot`.
-/
def LoansExclusive (loans : List ActiveLoan) : Prop :=
  ∀ (i j : Nat) (l₁ l₂ : ActiveLoan),
    loans[i]? = some l₁ →
    loans[j]? = some l₂ →
    l₁.slot = l₂.slot →
    l₁.kind = .mutable →
    i = j

/--
Global safety invariant preserved by every accepted borrow-checker step:
1. Unique slot IDs in `slots`.
2. Every slot's `ownerScope ≤ currentScope`.
3. Strict mutable exclusivity (`LoansExclusive`).
4. Every active loan points to a live `.owned` slot whose lifetime covers the
   borrow (`ownerScope ≤ borrowScope ≤ currentScope`) — ruling out both
   use-after-move and dangling references.
5. Every active loan id is strictly below `nextLoanId`.
-/
structure BorrowStateValid (st : BorrowState) : Prop where
  slotsUnique : ∀ (i j : Nat) (s₁ s₂ : SlotEntry),
    st.slots[i]? = some s₁ → st.slots[j]? = some s₂ → s₁.slot = s₂.slot → i = j
  slotsInScope : ∀ s ∈ st.slots, s.ownerScope ≤ st.currentScope
  loansExclusive : LoansExclusive st.loans
  loansBacked : ∀ l ∈ st.loans,
    ∃ s ∈ st.slots,
      s.slot = l.slot ∧ s.ownership = .owned ∧
      s.ownerScope ≤ l.borrowScope ∧ l.borrowScope ≤ st.currentScope
  loanIdsFresh : ∀ l ∈ st.loans, l.loanId < st.nextLoanId

/-! ## Private Helper Lemmas -/

private theorem findSlot_some_mem {slots : List SlotEntry} {id : SlotId} {s : SlotEntry}
    (h : findSlot slots id = some s) : s ∈ slots ∧ s.slot = id := by
  induction slots with
  | nil => cases h
  | cons hd tl ih =>
      simp only [findSlot] at h
      by_cases heq : (hd.slot == id) = true
      · simp only [heq, ↓reduceIte, Option.some.injEq] at h
        subst h
        exact ⟨List.Mem.head tl, beq_iff_eq.mp heq⟩
      · simp only [heq, Bool.false_eq_true, ↓reduceIte] at h
        rcases ih h with ⟨hmem, hsid⟩
        exact ⟨List.Mem.tail hd hmem, hsid⟩

private theorem findSlot_none_not_mem {slots : List SlotEntry} {id : SlotId}
    (h : findSlot slots id = none) : ∀ s ∈ slots, s.slot ≠ id := by
  induction slots with
  | nil => intro _ hm; cases hm
  | cons hd tl ih =>
      simp only [findSlot] at h
      by_cases heq : (hd.slot == id) = true
      · simp only [heq, ↓reduceIte] at h; cases h
      · simp only [heq, Bool.false_eq_true, ↓reduceIte] at h
        intro s hm
        cases hm with
        | head _ =>
            intro hEq
            have ht : (hd.slot == id) = true := beq_iff_eq.mpr hEq
            exact heq ht
        | tail _ htl => exact ih h s htl

private theorem hasAnyLoan_false_no_mem {loans : List ActiveLoan} {id : SlotId}
    (h : hasAnyLoan loans id = false) : ∀ l ∈ loans, l.slot ≠ id := by
  intro l hmem hEq
  unfold hasAnyLoan at h
  have htrue : loans.any (fun x => x.slot == id) = true := by
    rw [List.any_eq_true]
    exact ⟨l, hmem, beq_iff_eq.mpr hEq⟩
  rw [htrue] at h
  cases h

private theorem hasMutableLoan_false_no_mut {loans : List ActiveLoan} {id : SlotId}
    (h : hasMutableLoan loans id = false) : ∀ l ∈ loans, l.slot = id → l.kind ≠ .mutable := by
  intro l hmem hEq hMut
  unfold hasMutableLoan at h
  have htrue : loans.any (fun x => x.slot == id && x.kind == .mutable) = true := by
    rw [List.any_eq_true]
    refine ⟨l, hmem, ?_⟩
    rw [hEq, hMut]
    simp only [beq_self_eq_true]
    rfl
  rw [htrue] at h
  cases h

private theorem getElem?_mem {α : Type} {xs : List α} {i : Nat} {x : α}
    (h : xs[i]? = some x) : x ∈ xs := by
  induction xs generalizing i with
  | nil => cases h
  | cons hd tl ih =>
      cases i with
      | zero =>
          simp only [List.getElem?_cons_zero, Option.some.injEq] at h
          subst h
          exact List.Mem.head tl
      | succ k =>
          simp only [List.getElem?_cons_succ] at h
          exact List.Mem.tail hd (ih h)

private theorem loansExclusive_filter {loans : List ActiveLoan} (p : ActiveLoan → Bool)
    (hex : LoansExclusive loans) : LoansExclusive (loans.filter p) := by
  induction loans with
  | nil =>
      unfold LoansExclusive
      intro _ _ _ _ h1
      cases h1
  | cons hd tl ih =>
      have hexTl : LoansExclusive tl := by
        unfold LoansExclusive
        intro i j l₁ l₂ h1 h2 hslot hmut
        have hEq := hex (i + 1) (j + 1) l₁ l₂ h1 h2 hslot hmut
        omega
      simp only [List.filter_cons]
      cases hp : p hd with
      | false =>
          exact ih hexTl
      | true =>
          simp only [↓reduceIte]
          unfold LoansExclusive
          intro i j l₁ l₂ h1 h2 hslot hmut
          cases i with
          | zero =>
              cases j with
              | zero => rfl
              | succ j' =>
                  simp only [List.getElem?_cons_zero, Option.some.injEq] at h1
                  subst h1
                  simp only [List.getElem?_cons_succ] at h2
                  have hmem : l₂ ∈ tl.filter p := getElem?_mem h2
                  have hmemTl : l₂ ∈ tl := (List.mem_filter.mp hmem).1
                  obtain ⟨k, hk, hget⟩ := List.getElem_of_mem hmemTl
                  have hk' : tl[k]? = some l₂ := by
                    rw [List.getElem?_eq_getElem hk, hget]
                  have hEq := hex 0 (k + 1) hd l₂ rfl hk' hslot hmut
                  omega
          | succ i' =>
              cases j with
              | zero =>
                  simp only [List.getElem?_cons_zero, Option.some.injEq] at h2
                  subst h2
                  simp only [List.getElem?_cons_succ] at h1
                  have hmem : l₁ ∈ tl.filter p := getElem?_mem h1
                  have hmemTl : l₁ ∈ tl := (List.mem_filter.mp hmem).1
                  obtain ⟨k, hk, hget⟩ := List.getElem_of_mem hmemTl
                  have hk' : tl[k]? = some l₁ := by
                    rw [List.getElem?_eq_getElem hk, hget]
                  have hEq := hex (k + 1) 0 l₁ hd hk' rfl hslot hmut
                  omega
              | succ j' =>
                  simp only [List.getElem?_cons_succ] at h1 h2
                  have hEq := ih hexTl i' j' l₁ l₂ h1 h2 hslot hmut
                  omega

private theorem slotsUnique_filter {slots : List SlotEntry} (p : SlotEntry → Bool)
    (huniq : ∀ (i j : Nat) (s₁ s₂ : SlotEntry),
      slots[i]? = some s₁ → slots[j]? = some s₂ → s₁.slot = s₂.slot → i = j) :
    ∀ (i j : Nat) (s₁ s₂ : SlotEntry),
      (slots.filter p)[i]? = some s₁ → (slots.filter p)[j]? = some s₂ →
      s₁.slot = s₂.slot → i = j := by
  induction slots with
  | nil =>
      intro i _ _ _ h1
      cases h1
  | cons hd tl ih =>
      have huniqTl : ∀ (i j : Nat) (s₁ s₂ : SlotEntry),
          tl[i]? = some s₁ → tl[j]? = some s₂ → s₁.slot = s₂.slot → i = j := by
        intro i j s₁ s₂ h1 h2 hslot
        have hEq := huniq (i + 1) (j + 1) s₁ s₂ h1 h2 hslot
        omega
      simp only [List.filter_cons]
      cases hp : p hd with
      | false => exact ih huniqTl
      | true =>
          simp only [↓reduceIte]
          intro i j s₁ s₂ h1 h2 hslot
          cases i with
          | zero =>
              cases j with
              | zero => rfl
              | succ j' =>
                  simp only [List.getElem?_cons_zero, Option.some.injEq] at h1
                  subst h1
                  simp only [List.getElem?_cons_succ] at h2
                  have hmemTl : s₂ ∈ tl := (List.mem_filter.mp (getElem?_mem h2)).1
                  obtain ⟨k, hk, hget⟩ := List.getElem_of_mem hmemTl
                  have hk' : tl[k]? = some s₂ := by
                    rw [List.getElem?_eq_getElem hk, hget]
                  have hEq := huniq 0 (k + 1) hd s₂ rfl hk' hslot
                  omega
          | succ i' =>
              cases j with
              | zero =>
                  simp only [List.getElem?_cons_zero, Option.some.injEq] at h2
                  subst h2
                  simp only [List.getElem?_cons_succ] at h1
                  have hmemTl : s₁ ∈ tl := (List.mem_filter.mp (getElem?_mem h1)).1
                  obtain ⟨k, hk, hget⟩ := List.getElem_of_mem hmemTl
                  have hk' : tl[k]? = some s₁ := by
                    rw [List.getElem?_eq_getElem hk, hget]
                  have hEq := huniq (k + 1) 0 s₁ hd hk' rfl hslot
                  omega
              | succ j' =>
                  simp only [List.getElem?_cons_succ] at h1 h2
                  have hEq := ih huniqTl i' j' s₁ s₂ h1 h2 hslot
                  omega

private theorem filter_fresh_self {loans : List ActiveLoan} {lid : Nat}
    (hfresh : ∀ l ∈ loans, l.loanId < lid) :
    loans.filter (fun l => l.loanId != lid) = loans := by
  induction loans with
  | nil => rfl
  | cons hd tl ih =>
      have hlt : hd.loanId < lid := hfresh hd (List.Mem.head tl)
      have hne : (hd.loanId != lid) = true := by
        simp only [bne_iff_ne]
        omega
      simp only [List.filter_cons, hne, ↓reduceIte]
      rw [ih (fun l hm => hfresh l (List.Mem.tail hd hm))]

/-! ## Bounded Public Headline Theorems -/

/-- The initial empty borrow state satisfies `BorrowStateValid`. -/
theorem empty_borrowState_valid : BorrowStateValid BorrowState.empty where
  slotsUnique := fun _ _ _ _ h1 => nomatch h1
  slotsInScope := fun _ hm => nomatch hm
  loansExclusive := fun _ _ _ _ h1 => nomatch h1
  loansBacked := fun _ hm => nomatch hm
  loanIdsFresh := fun _ hm => nomatch hm

/--
**Borrow Transition Preservation**:
Every accepted single borrow-checker operation preserves `BorrowStateValid`,
including strict mutable exclusivity, live-owner backing, and zero dangling
references across lexical scope exits.
-/
theorem borrow_step_preserves_valid {st st' : BorrowState} {op : BorrowOp}
    (hval : BorrowStateValid st) (hstep : stepBorrow st op = .ok st') :
    BorrowStateValid st' := by
  cases op with
  | alloc slot =>
      simp only [stepBorrow] at hstep
      cases hf : findSlot st.slots slot with
      | some _ => simp only [hf] at hstep; cases hstep
      | none =>
          simp only [hf, Except.ok.injEq] at hstep
          subst hstep
          have hNotMem := findSlot_none_not_mem hf
          refine ⟨?_, ?_, hval.loansExclusive, ?_, hval.loanIdsFresh⟩
          · intro i j s₁ s₂ h1 h2 hslot
            cases i with
            | zero =>
                cases j with
                | zero => rfl
                | succ j' =>
                    simp only [List.getElem?_cons_zero, Option.some.injEq] at h1
                    subst h1
                    simp only [List.getElem?_cons_succ] at h2
                    exact False.elim (hNotMem s₂ (getElem?_mem h2) hslot.symm)
            | succ i' =>
                cases j with
                | zero =>
                    simp only [List.getElem?_cons_zero, Option.some.injEq] at h2
                    subst h2
                    simp only [List.getElem?_cons_succ] at h1
                    exact False.elim (hNotMem s₁ (getElem?_mem h1) hslot)
                | succ j' =>
                    simp only [List.getElem?_cons_succ] at h1 h2
                    exact congrArg Nat.succ (hval.slotsUnique i' j' s₁ s₂ h1 h2 hslot)
          · intro s hm
            cases hm with
            | head _ => exact Nat.le_refl _
            | tail _ htl => exact hval.slotsInScope s htl
          · intro l hl
            rcases hval.loansBacked l hl with ⟨s, hms, hrest⟩
            exact ⟨s, List.Mem.tail _ hms, hrest⟩
  | useVal slot =>
      simp only [stepBorrow] at hstep
      cases hf : findSlot st.slots slot with
      | none => simp only [hf] at hstep; cases hstep
      | some s =>
          simp only [hf] at hstep
          cases ho : s.ownership with
          | moved => simp only [ho] at hstep; cases hstep
          | owned =>
              simp only [ho] at hstep
              cases hm : hasMutableLoan st.loans slot with
              | true => simp only [hm, ↓reduceIte] at hstep; cases hstep
              | false =>
                  simp only [hm, Bool.false_eq_true, ↓reduceIte, Except.ok.injEq] at hstep
                  subst hstep
                  exact hval
  | moveVal slot =>
      simp only [stepBorrow] at hstep
      cases hf : findSlot st.slots slot with
      | none => simp only [hf] at hstep; cases hstep
      | some s =>
          simp only [hf] at hstep
          cases ho : s.ownership with
          | moved => simp only [ho] at hstep; cases hstep
          | owned =>
              simp only [ho] at hstep
              cases ha : hasAnyLoan st.loans slot with
              | true => simp only [ha, ↓reduceIte] at hstep; cases hstep
              | false =>
                  simp only [ha, Bool.false_eq_true, ↓reduceIte, Except.ok.injEq] at hstep
                  subst hstep
                  have hNoLoans := hasAnyLoan_false_no_mem ha
                  refine ⟨?_, ?_, hval.loansExclusive, ?_, hval.loanIdsFresh⟩
                  · intro i j s₁ s₂ h1 h2 hslot
                    unfold markSlotMoved at h1 h2
                    rw [List.getElem?_map] at h1 h2
                    cases hi : st.slots[i]? with
                    | none => simp only [hi, Option.map_none] at h1; cases h1
                    | some orig₁ =>
                        cases hj : st.slots[j]? with
                        | none => simp only [hj, Option.map_none] at h2; cases h2
                        | some orig₂ =>
                            simp only [hi, hj, Option.map_some, Option.some.injEq] at h1 h2
                            subst h1; subst h2
                            have hEq1 : (if orig₁.slot == slot then { orig₁ with ownership := .moved } else orig₁).slot = orig₁.slot := by
                              split <;> rfl
                            have hEq2 : (if orig₂.slot == slot then { orig₂ with ownership := .moved } else orig₂).slot = orig₂.slot := by
                              split <;> rfl
                            rw [hEq1, hEq2] at hslot
                            exact hval.slotsUnique i j orig₁ orig₂ hi hj hslot
                  · intro s' hm'
                    unfold markSlotMoved at hm'
                    rcases List.mem_map.mp hm' with ⟨orig, hmemOrig, hEq⟩
                    subst hEq
                    have hScopeEq : (if orig.slot == slot then { orig with ownership := .moved } else orig).ownerScope = orig.ownerScope := by
                      split <;> rfl
                    rw [hScopeEq]
                    exact hval.slotsInScope orig hmemOrig
                  · intro l hl
                    rcases hval.loansBacked l hl with ⟨orig, hmemOrig, hsid, hown, hsc1, hsc2⟩
                    have hne : orig.slot ≠ slot := by
                      rw [hsid]; exact hNoLoans l hl
                    have hbeq : (orig.slot == slot) = false := by
                      cases hb : (orig.slot == slot) with
                      | false => rfl
                      | true => exact False.elim (hne (beq_iff_eq.mp hb))
                    refine ⟨orig, ?_, hsid, hown, hsc1, hsc2⟩
                    unfold markSlotMoved
                    rw [List.mem_map]
                    refine ⟨orig, hmemOrig, ?_⟩
                    simp only [hbeq, Bool.false_eq_true, ↓reduceIte]
  | borrow slot kind targetScope =>
      simp only [stepBorrow] at hstep
      cases hf : findSlot st.slots slot with
      | none => simp only [hf] at hstep; cases hstep
      | some s =>
          simp only [hf] at hstep
          rcases findSlot_some_mem hf with ⟨hMemS, hSidS⟩
          cases ho : s.ownership with
          | moved => simp only [ho] at hstep; cases hstep
          | owned =>
              simp only [ho] at hstep
              by_cases hout : targetScope < s.ownerScope
              · simp only [hout, ↓reduceIte] at hstep; cases hstep
              · simp only [hout, ↓reduceIte] at hstep
                by_cases hcur : st.currentScope < targetScope
                · simp only [hcur, ↓reduceIte] at hstep; cases hstep
                · simp only [hcur, ↓reduceIte] at hstep
                  cases kind with
                  | mutable =>
                      cases ha : hasAnyLoan st.loans slot with
                      | true => simp only [ha, ↓reduceIte] at hstep; cases hstep
                      | false =>
                          simp only [ha, Bool.false_eq_true, ↓reduceIte, Except.ok.injEq] at hstep
                          subst hstep
                          have hNoLoans := hasAnyLoan_false_no_mem ha
                          refine ⟨hval.slotsUnique, hval.slotsInScope, ?_, ?_, ?_⟩
                          · intro i j l₁ l₂ h1 h2 hslot hmut
                            cases i with
                            | zero =>
                                cases j with
                                | zero => rfl
                                | succ j' =>
                                    simp only [List.getElem?_cons_zero, Option.some.injEq] at h1
                                    subst h1
                                    simp only [List.getElem?_cons_succ] at h2
                                    exact False.elim (hNoLoans l₂ (getElem?_mem h2) hslot.symm)
                            | succ i' =>
                                cases j with
                                | zero =>
                                    simp only [List.getElem?_cons_zero, Option.some.injEq] at h2
                                    subst h2
                                    simp only [List.getElem?_cons_succ] at h1
                                    exact False.elim (hNoLoans l₁ (getElem?_mem h1) hslot)
                                | succ j' =>
                                    simp only [List.getElem?_cons_succ] at h1 h2
                                    exact congrArg Nat.succ (hval.loansExclusive i' j' l₁ l₂ h1 h2 hslot hmut)
                          · intro l hl
                            cases hl with
                            | head _ =>
                                exact ⟨s, hMemS, hSidS, ho, Nat.le_of_not_lt hout, Nat.le_of_not_lt hcur⟩
                            | tail _ htl =>
                                exact hval.loansBacked l htl
                          · intro l hl
                            cases hl with
                            | head _ => dsimp only; omega
                            | tail _ htl =>
                                have hlt := hval.loanIdsFresh l htl
                                dsimp only; omega
                  | shared =>
                      cases hm : hasMutableLoan st.loans slot with
                      | true => simp only [hm, ↓reduceIte] at hstep; cases hstep
                      | false =>
                          simp only [hm, Bool.false_eq_true, ↓reduceIte, Except.ok.injEq] at hstep
                          subst hstep
                          have hNoMut := hasMutableLoan_false_no_mut hm
                          refine ⟨hval.slotsUnique, hval.slotsInScope, ?_, ?_, ?_⟩
                          · intro i j l₁ l₂ h1 h2 hslot hmut
                            cases i with
                            | zero =>
                                simp only [List.getElem?_cons_zero, Option.some.injEq] at h1
                                subst h1
                                cases hmut
                            | succ i' =>
                                cases j with
                                | zero =>
                                    simp only [List.getElem?_cons_zero, Option.some.injEq] at h2
                                    subst h2
                                    simp only [List.getElem?_cons_succ] at h1
                                    exact False.elim (hNoMut l₁ (getElem?_mem h1) hslot hmut)
                                | succ j' =>
                                    simp only [List.getElem?_cons_succ] at h1 h2
                                    exact congrArg Nat.succ (hval.loansExclusive i' j' l₁ l₂ h1 h2 hslot hmut)
                          · intro l hl
                            cases hl with
                            | head _ =>
                                exact ⟨s, hMemS, hSidS, ho, Nat.le_of_not_lt hout, Nat.le_of_not_lt hcur⟩
                            | tail _ htl =>
                                exact hval.loansBacked l htl
                          · intro l hl
                            cases hl with
                            | head _ => dsimp only; omega
                            | tail _ htl =>
                                have hlt := hval.loanIdsFresh l htl
                                dsimp only; omega
  | releaseLoan lid =>
      simp only [stepBorrow] at hstep
      cases hl : hasLoanId st.loans lid with
      | false => simp only [hl, Bool.false_eq_true, ↓reduceIte] at hstep; cases hstep
      | true =>
          simp only [hl, ↓reduceIte, Except.ok.injEq] at hstep
          subst hstep
          refine ⟨hval.slotsUnique, hval.slotsInScope,
            loansExclusive_filter _ hval.loansExclusive, ?_, ?_⟩
          · intro l hmem
            exact hval.loansBacked l (List.mem_filter.mp hmem).1
          · intro l hmem
            exact hval.loanIdsFresh l (List.mem_filter.mp hmem).1
  | enterScope =>
      simp only [stepBorrow, Except.ok.injEq] at hstep
      subst hstep
      refine ⟨hval.slotsUnique, ?_, hval.loansExclusive, ?_, hval.loanIdsFresh⟩
      · intro s hm
        exact Nat.le_succ_of_le (hval.slotsInScope s hm)
      · intro l hl
        rcases hval.loansBacked l hl with ⟨s, hms, hsid, hown, hsc1, hsc2⟩
        exact ⟨s, hms, hsid, hown, hsc1, Nat.le_succ_of_le hsc2⟩
  | exitScope =>
      simp only [stepBorrow] at hstep
      cases hcur : st.currentScope with
      | zero => simp only [hcur] at hstep; cases hstep
      | succ d =>
          simp only [hcur, Except.ok.injEq] at hstep
          subst hstep
          refine ⟨slotsUnique_filter _ hval.slotsUnique, ?_,
            loansExclusive_filter _ hval.loansExclusive, ?_, ?_⟩
          · intro s hm
            have hdec := (List.mem_filter.mp hm).2
            exact of_decide_eq_true hdec
          · intro l hl
            rcases List.mem_filter.mp hl with ⟨hlOrig, hlScopeDec⟩
            have hlScope : l.borrowScope ≤ d := of_decide_eq_true hlScopeDec
            rcases hval.loansBacked l hlOrig with ⟨s, hms, hsid, hown, hsc1, _⟩
            have hsScope : s.ownerScope ≤ d := Nat.le_trans hsc1 hlScope
            have hms' : s ∈ st.slots.filter (fun x => decide (x.ownerScope ≤ d)) :=
              List.mem_filter.mpr ⟨hms, decide_eq_true hsScope⟩
            exact ⟨s, hms', hsid, hown, hsc1, hlScope⟩
          · intro l hl
            exact hval.loanIdsFresh l (List.mem_filter.mp hl).1

/--
**Borrow Exclusivity Invariant (`no_aliasing_mut_and_any`)**:
Across ANY accepted sequence of borrow-checker operations starting from a valid
state, no slot can EVER simultaneously hold a mutable borrow together with
either another mutable borrow or any shared borrow.
-/
theorem no_aliasing_mut_and_any {st st' : BorrowState} {ops : List BorrowOp}
    (hval : BorrowStateValid st) (hrun : runBorrowOps st ops = .ok st') :
    LoansExclusive st'.loans ∧ BorrowStateValid st' := by
  induction ops generalizing st with
  | nil =>
      simp only [runBorrowOps, Except.ok.injEq] at hrun
      subst hrun
      exact ⟨hval.loansExclusive, hval⟩
  | cons op rest ih =>
      simp only [runBorrowOps] at hrun
      cases hs : stepBorrow st op with
      | error _ => simp only [hs] at hrun; cases hrun
      | ok st1 =>
          simp only [hs] at hrun
          exact ih (borrow_step_preserves_valid hval hs) hrun

/--
**Use-After-Move Rejection (Negative Control)**:
Whenever a slot `slot` is in `.moved` state, attempting to use, re-move, or
borrow (shared or mutable) that slot is strictly rejected with
`.error (.useAfterMove slot)`.
-/
theorem use_after_move_rejected {st : BorrowState} {slot : SlotId} {s : SlotEntry}
    (hFound : findSlot st.slots slot = some s)
    (hMoved : s.ownership = .moved)
    (kind : BorrowKind) (targetScope : ScopeDepth) :
    stepBorrow st (.useVal slot) = .error (.useAfterMove slot) ∧
      stepBorrow st (.moveVal slot) = .error (.useAfterMove slot) ∧
      stepBorrow st (.borrow slot kind targetScope) = .error (.useAfterMove slot) := by
  simp only [stepBorrow, hFound, hMoved, and_self]

/--
**Lifetime-Escape Rejection (Negative Control)**:
Attempting to borrow an owned slot into an enclosing scope (`targetScope < ownerScope`)
is strictly rejected with `.error (.borrowOutlivesOwner slot ownerScope targetScope)`,
ruling out dangling references that outlive their owner.
-/
theorem borrow_outlives_owner_rejected {st : BorrowState} {slot : SlotId} {s : SlotEntry}
    {kind : BorrowKind} {targetScope : ScopeDepth}
    (hFound : findSlot st.slots slot = some s)
    (hOwned : s.ownership = .owned)
    (hEscapes : targetScope < s.ownerScope) :
    stepBorrow st (.borrow slot kind targetScope) =
      .error (.borrowOutlivesOwner slot s.ownerScope targetScope) := by
  simp only [stepBorrow, hFound, hOwned, hEscapes, ↓reduceIte]

/--
**Safe Sequential Re-Borrow After Release**:
From any valid state where `slot` is owned in scope with no active loans,
borrowing with `kind₁`, releasing that loan, and re-borrowing with ANY `kind₂`
(shared or mutable) ALWAYS succeeds and preserves `BorrowStateValid`.
-/
theorem reborrow_after_release_safe {st : BorrowState} {slot : SlotId} {s : SlotEntry}
    (hval : BorrowStateValid st)
    (hFound : findSlot st.slots slot = some s)
    (hOwned : s.ownership = .owned)
    (hNoLoans : hasAnyLoan st.loans slot = false)
    (kind₁ kind₂ : BorrowKind) :
    ∃ st',
      runBorrowOps st
        [ .borrow slot kind₁ st.currentScope,
          .releaseLoan st.nextLoanId,
          .borrow slot kind₂ st.currentScope ] = .ok st' ∧
        BorrowStateValid st' := by
  rcases findSlot_some_mem hFound with ⟨hMemS, _⟩
  have hScope : s.ownerScope ≤ st.currentScope := hval.slotsInScope s hMemS
  have hNotOut : ¬ (st.currentScope < s.ownerScope) := Nat.not_lt.mpr hScope
  have hNotCur : ¬ (st.currentScope < st.currentScope) := Nat.lt_irrefl _
  have hNoMut : hasMutableLoan st.loans slot = false := by
    cases hm : hasMutableLoan st.loans slot with
    | false => rfl
    | true =>
        unfold hasMutableLoan at hm
        rw [List.any_eq_true] at hm
        rcases hm with ⟨l, hml, hcond⟩
        rw [Bool.and_eq_true] at hcond
        have hEq : l.slot = slot := beq_iff_eq.mp hcond.1
        exact False.elim (hasAnyLoan_false_no_mem hNoLoans l hml hEq)
  let st1 : BorrowState := {
    st with
    loans := { loanId := st.nextLoanId, slot := slot, kind := kind₁,
               borrowScope := st.currentScope } :: st.loans
    nextLoanId := st.nextLoanId + 1
  }
  have hStep1 : stepBorrow st (.borrow slot kind₁ st.currentScope) = .ok st1 := by
    cases kind₁ <;>
      simp only [stepBorrow, st1, hFound, hOwned, hNotOut, hNotCur, hNoLoans, hNoMut,
        Bool.false_eq_true, ↓reduceIte]
  have hHasId : hasLoanId st1.loans st.nextLoanId = true := by
    unfold hasLoanId
    simp only [st1, List.any_cons, beq_self_eq_true, Bool.true_or]
  have hFilterEq : st1.loans.filter (fun l => l.loanId != st.nextLoanId) = st.loans := by
    simp only [st1, List.filter_cons, bne_self_eq_false, Bool.false_eq_true, ↓reduceIte]
    exact filter_fresh_self hval.loanIdsFresh
  let st2 : BorrowState := { st with nextLoanId := st.nextLoanId + 1 }
  have hStep2 : stepBorrow st1 (.releaseLoan st.nextLoanId) = .ok st2 := by
    simp only [stepBorrow, hHasId, ↓reduceIte, hFilterEq, st1, st2]
  let st3 : BorrowState := {
    st2 with
    loans := { loanId := st2.nextLoanId, slot := slot, kind := kind₂,
               borrowScope := st2.currentScope } :: st2.loans
    nextLoanId := st2.nextLoanId + 1
  }
  have hStep3 : stepBorrow st2 (.borrow slot kind₂ st.currentScope) = .ok st3 := by
    cases kind₂ <;>
      simp only [stepBorrow, st2, st3, hFound, hOwned, hNotOut, hNotCur, hNoLoans, hNoMut,
        Bool.false_eq_true, ↓reduceIte]
  have hRun :
      runBorrowOps st
        [ .borrow slot kind₁ st.currentScope,
          .releaseLoan st.nextLoanId,
          .borrow slot kind₂ st.currentScope ] = .ok st3 := by
    simp only [runBorrowOps, hStep1, hStep2, hStep3]
  exact ⟨st3, hRun, (no_aliasing_mut_and_any hval hRun).2⟩

/-! ## Non-Vacuity and Paired Negative-Control Witnesses (`rfl`) -/

/-- Paired negative controls: mut+mut alias, mut+shared alias, use-after-move, and lifetime escape. -/
theorem borrow_negative_controls :
    runBorrowOps BorrowState.empty
      [ .alloc 1, .borrow 1 .mutable 0, .borrow 1 .mutable 0 ] =
        .error (.mutableAliasConflict 1) ∧
    runBorrowOps BorrowState.empty
      [ .alloc 1, .borrow 1 .mutable 0, .borrow 1 .shared 0 ] =
        .error (.sharedWhileMutableConflict 1) ∧
    runBorrowOps BorrowState.empty
      [ .alloc 1, .moveVal 1, .useVal 1 ] =
        .error (.useAfterMove 1) ∧
    runBorrowOps BorrowState.empty
      [ .enterScope, .alloc 2, .borrow 2 .shared 0 ] =
        .error (.borrowOutlivesOwner 2 1 0) :=
  ⟨rfl, rfl, rfl, rfl⟩

/-- Non-vacuity positive controls: simultaneous shared borrows and lexical-scope re-borrow pass. -/
theorem borrow_positive_controls :
    (runBorrowOps BorrowState.empty
      [ .alloc 1, .borrow 1 .shared 0, .borrow 1 .shared 0 ]).isOk = true ∧
    (runBorrowOps BorrowState.empty
      [ .alloc 1, .enterScope, .borrow 1 .mutable 1, .exitScope, .borrow 1 .mutable 0 ]).isOk = true :=
  ⟨rfl, rfl⟩

end MicroKernel
