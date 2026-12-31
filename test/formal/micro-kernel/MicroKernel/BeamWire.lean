import MicroKernel.Levels
import MicroKernel.Syntax
import MicroKernel.Checker

/-!
# Canonical `BEAM` v1 (`deck.proof.beam`) Wire Verifier (Lean 4 Checker C)

Scope:
- Pure-Lean FIPS 180-4 SHA-256 digest (zero external dependencies).
- Fail-closed canonical `BEAM` v1 proof envelope decoder matching Checker A
  (`deck/proof/code/kernel/base.fate`) and Rust Checker B (`deck/verify-rust/`):
  - 16-byte `BEAM` v1 stream preamble (`canonical | has_schema_hash | single_shot`,
    `schema_hash = SHA-256("fate.proof.micro-kernel/v1")[0..8]`).
  - 16-byte Frame 0 uncompressed canonical data header (`frame_kind=2`,
    `frame_flags=8`, `reserved=0`, `stream_id=0`, `uncompressed_length=0`).
  - Canonical `beam-bytes` payload (`0xD1`/`0xD2`/`0xD3`, rejecting non-minimal
    length encodings and length mismatches) carrying the micro-kernel body.
  - 58-byte Frame 1 `BEAM` trailers integrity frame (`{"sha256": <32B>}`).
- Fuel-bounded 8-primitive verifier over `MicroKernel.Level`, `MicroKernel.Expr`,
  and `MicroKernel.Quantity` with Bellman-Ford universe acyclicity (reusing
  `MicroKernel.bellmanFordDist` / `MicroKernel.bellmanFordAcyclic`), QTT usage
  enforcement (including closure capture saturation and `J` linearity),
  `Prop -> Type` large elimination refusal, eta-conversion with multiplicity
  equality, proof irrelevance, and transitive axiom/open-claim/oracle/import-seal
  checking.

Does not prove:
- Additional metatheory beyond `MicroKernel.Checker` and `MicroKernel.Model`
  (this module is the executable Checker C wire frontend and CLI verifier).
-/

namespace MicroKernel.BeamWire

/-! ## Canonical Constants -/

/-- Canonical SHA-256 digest of `deck/proof/code/kernel/kernel.lock.fate`. -/
def frozenKernelLockDigest : String :=
  "3365ce72f251268b0c9b45edd440ef0601bdc9eea4c922e32653c6b809c2c537"

/-- Canonical 16-byte `BEAM` v1 proof certificate stream preamble. -/
def beamProofPreamble : ByteArray :=
  ByteArray.mk #[
    0x42, 0x45, 0x41, 0x4d, 0x01, 0x00, 0x07, 0x00,
    0x33, 0x1b, 0x46, 0x0e, 0xee, 0x2b, 0x2e, 0xcf
  ]

/-- Fixed 26-byte prefix of the 58-byte `BEAM` v1 Frame 1 trailers integrity frame. -/
def beamProofTrailerPrefix : ByteArray :=
  ByteArray.mk #[
    0x04, 0x09, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x2a, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x81, 0x56, 0x73, 0x68, 0x61, 0x32, 0x35, 0x36,
    0xd1, 0x20
  ]

def maxBeamFrameBytes : Nat := 16777216

/-! ## Pure-Lean FIPS 180-4 SHA-256 & Hex Utilities -/

private def sha256K : Array UInt32 := #[
  0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
  0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
  0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
  0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
  0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
  0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
  0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
  0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2
]

private def rotr32 (x : UInt32) (n : UInt32) : UInt32 :=
  (x >>> n) ||| (x <<< (32 - n))

private def readU32BE (buf : ByteArray) (off : Nat) : UInt32 :=
  let b0 := (buf.get! off).toUInt32
  let b1 := (buf.get! (off + 1)).toUInt32
  let b2 := (buf.get! (off + 2)).toUInt32
  let b3 := (buf.get! (off + 3)).toUInt32
  (b0 <<< 24) ||| (b1 <<< 16) ||| (b2 <<< 8) ||| b3

/-- Pure-Lean FIPS 180-4 SHA-256 returning a 32-byte `ByteArray`. -/
def sha256 (data : ByteArray) : ByteArray := Id.run do
  let bitLen : UInt64 := (UInt64.ofNat data.size) * 8
  let mut padded := data.push 0x80
  while padded.size % 64 != 56 do
    padded := padded.push 0x00
  for shift in [56, 48, 40, 32, 24, 16, 8, 0] do
    padded := padded.push ((bitLen >>> UInt64.ofNat shift) &&& 0xff).toUInt8
  let mut h0 : UInt32 := 0x6a09e667
  let mut h1 : UInt32 := 0xbb67ae85
  let mut h2 : UInt32 := 0x3c6ef372
  let mut h3 : UInt32 := 0xa54ff53a
  let mut h4 : UInt32 := 0x510e527f
  let mut h5 : UInt32 := 0x9b05688c
  let mut h6 : UInt32 := 0x1f83d9ab
  let mut h7 : UInt32 := 0x5be0cd19
  let blocks := padded.size / 64
  for blk in [0:blocks] do
    let base := blk * 64
    let mut w : Array UInt32 := Array.replicate 64 0
    for i in [0:16] do
      w := w.set! i (readU32BE padded (base + i * 4))
    for i in [16:64] do
      let w15 := w[i - 15]!
      let w2 := w[i - 2]!
      let s0 := (rotr32 w15 7) ^^^ (rotr32 w15 18) ^^^ (w15 >>> 3)
      let s1 := (rotr32 w2 17) ^^^ (rotr32 w2 19) ^^^ (w2 >>> 10)
      w := w.set! i (w[i - 16]! + s0 + w[i - 7]! + s1)
    let mut a := h0
    let mut b := h1
    let mut c := h2
    let mut d := h3
    let mut e := h4
    let mut f := h5
    let mut g := h6
    let mut hh := h7
    for i in [0:64] do
      let s1 := (rotr32 e 6) ^^^ (rotr32 e 11) ^^^ (rotr32 e 25)
      let ch := (e &&& f) ^^^ ((~~~e) &&& g)
      let t1 := hh + s1 + ch + sha256K[i]! + w[i]!
      let s0 := (rotr32 a 2) ^^^ (rotr32 a 13) ^^^ (rotr32 a 22)
      let maj := (a &&& b) ^^^ (a &&& c) ^^^ (b &&& c)
      let t2 := s0 + maj
      hh := g; g := f; f := e; e := d + t1
      d := c; c := b; b := a; a := t1 + t2
    h0 := h0 + a; h1 := h1 + b; h2 := h2 + c; h3 := h3 + d
    h4 := h4 + e; h5 := h5 + f; h6 := h6 + g; h7 := h7 + hh
  let mut out := ByteArray.emptyWithCapacity 32
  for word in [h0, h1, h2, h3, h4, h5, h6, h7] do
    out := out.push ((word >>> 24) &&& 0xff).toUInt8
    out := out.push ((word >>> 16) &&& 0xff).toUInt8
    out := out.push ((word >>> 8) &&& 0xff).toUInt8
    out := out.push (word &&& 0xff).toUInt8
  out

private def hexDigit (n : UInt8) : Char :=
  let v := n.toNat
  if v < 10 then Char.ofNat (48 + v) else Char.ofNat (87 + v)

def toHex (bytes : ByteArray) : String := Id.run do
  let mut chars : List Char := []
  for i in [0:bytes.size] do
    let b := bytes.get! i
    chars := hexDigit (b &&& 0x0f) :: hexDigit (b >>> 4) :: chars
  String.ofList chars.reverse

private def parseNibble (c : Char) : Option UInt8 :=
  let code := c.toNat
  if 48 <= code && code <= 57 then some (UInt8.ofNat (code - 48))
  else if 97 <= code && code <= 102 then some (UInt8.ofNat (code - 87))
  else if 65 <= code && code <= 70 then some (UInt8.ofNat (code - 55))
  else none

def fromHex (text : String) : Except String ByteArray := do
  let trimmed := text.trimAscii.toString
  let chars := trimmed.toList.toArray
  if chars.size % 2 != 0 then
    throw "invalid-hex-length"
  let mut out := ByteArray.emptyWithCapacity (chars.size / 2)
  let mut i := 0
  while i < chars.size do
    match parseNibble chars[i]!, parseNibble chars[i + 1]! with
    | some hi, some lo => out := out.push ((hi <<< 4) ||| lo)
    | _, _ => throw "invalid-hex-character"
    i := i + 2
  pure out

private def bytesEqual (a b : ByteArray) : Bool :=
  a.data == b.data

/-! ## Wire AST & Policy Structures -/

inductive WireLevelConstraint where
  | offset (fromLevel toLevel : String) (weight : Int)
  | imax (left right target : Level)
  deriving Repr

structure WireDecl where
  kind : UInt8
  name : String
  universeParamCount : UInt32
  expectedType : Expr
  value : Option Expr
  axiomFlags : UInt32
  deriving Repr

structure ImportSeal where
  modulePath : String
  digest : String
  deriving Repr, BEq

structure WireModule where
  lockDigest : String
  constraints : Array WireLevelConstraint
  declarations : Array WireDecl
  declaredAxioms : Array String
  declaredOpenClaims : Array String
  declaredOracles : Array String
  importSeals : Array ImportSeal
  deriving Repr

structure WirePolicy where
  expectedLockDigest : String := frozenKernelLockDigest
  expectedImportSeals : List (String × String) := []
  enforcePureConstructive : Bool := true
  allowedAxioms : List String := []
  stepLimit : Nat := 50000
  deriving Repr

structure TrustManifest where
  ok : Bool
  axioms : List String
  openClaims : List String
  oracles : List String
  importSeals : List ImportSeal
  verifiedCount : Nat
  errorCode : String
  errorMessage : String
  deriving Repr

def TrustManifest.fail (code : String) : TrustManifest :=
  { ok := false
    axioms := []
    openClaims := []
    oracles := []
    importSeals := []
    verifiedCount := 0
    errorCode := code
    errorMessage := s!"Kernel rejected proof: {code}" }

private def escapeJson (s : String) : String := Id.run do
  let mut out := "\""
  for c in s.toList do
    if c == '"' then out := out ++ "\\\""
    else if c == '\\' then out := out ++ "\\\\"
    else if c == '\n' then out := out ++ "\\n"
    else if c == '\r' then out := out ++ "\\r"
    else if c == '\t' then out := out ++ "\\t"
    else out := out.push c
  out.push '"'

private def jsonStringArray (items : List String) : String :=
  "[" ++ String.intercalate "," (items.map escapeJson) ++ "]"

def TrustManifest.toJson (m : TrustManifest) : String :=
  let okStr := if m.ok then "true" else "false"
  let seals := String.intercalate "," (m.importSeals.map fun s =>
    "{\"module_path\":" ++ escapeJson s.modulePath ++ ",\"digest\":" ++ escapeJson s.digest ++ "}")
  "{\"ok\":" ++ okStr ++
    ",\"axioms\":" ++ jsonStringArray m.axioms ++
    ",\"open_claims\":" ++ jsonStringArray m.openClaims ++
    ",\"oracles\":" ++ jsonStringArray m.oracles ++
    ",\"import_seals\":[" ++ seals ++ "]" ++
    ",\"verified_count\":" ++ toString m.verifiedCount ++
    ",\"error_code\":" ++ escapeJson m.errorCode ++
    ",\"error_message\":" ++ escapeJson m.errorMessage ++ "}"

def TrustManifest.toText (m : TrustManifest) : String :=
  let okStr := if m.ok then "true" else "false"
  "ok=" ++ okStr ++ "\n" ++
  "verified_count=" ++ toString m.verifiedCount ++ "\n" ++
  "axioms=" ++ String.intercalate "," m.axioms ++ "\n" ++
  "open_claims=" ++ String.intercalate "," m.openClaims ++ "\n" ++
  "oracles=" ++ String.intercalate "," m.oracles ++ "\n" ++
  "error_code=" ++ m.errorCode ++ "\n"

/-! ## Canonical `BEAM` v1 Proof Decoder -/

private structure ReaderState where
  buf : ByteArray
  pos : Nat

private abbrev ReaderM := StateT ReaderState (Except String)

private def readSlice (n : Nat) : ReaderM ByteArray := do
  let st ← get
  if st.pos + n > st.buf.size then
    throw "unexpected-eof"
  let out := st.buf.extract st.pos (st.pos + n)
  set { st with pos := st.pos + n }
  pure out

private def readU8 : ReaderM UInt8 := do
  let b ← readSlice 1
  pure (b.get! 0)

private def readU16LE : ReaderM Nat := do
  let b ← readSlice 2
  pure ((b.get! 0).toNat + (b.get! 1).toNat * 256)

private def readU32LE : ReaderM Nat := do
  let b ← readSlice 4
  pure ((b.get! 0).toNat + (b.get! 1).toNat * 256 + (b.get! 2).toNat * 65536 + (b.get! 3).toNat * 16777216)

private def readI32LE : ReaderM Int := do
  let u ← readU32LE
  if u >= 2147483648 then
    pure ((Int.ofNat u) - 4294967296)
  else
    pure (Int.ofNat u)

private def readUtf8 : ReaderM String := do
  let len ← readU32LE
  let raw ← readSlice len
  match String.fromUTF8? raw with
  | some s => pure s
  | none => throw "invalid-utf8"

private def pickStr (pool : Array String) : ReaderM String := do
  let id ← readU32LE
  if h : id < pool.size then pure pool[id]
  else throw "invalid-string-id"

private def pickDag {α : Type} (pool : Array α) (upper : Nat) : ReaderM α := do
  let id ← readU32LE
  if id >= upper then throw "cyclic-dag-index"
  if h : id < pool.size then pure pool[id]
  else throw "cyclic-dag-index"

private def readStrList (pool : Array String) : ReaderM (Array String) := do
  let count ← readU32LE
  let mut out : Array String := #[]
  for _ in [0:count] do
    out := out.push (← pickStr pool)
  pure out

private def decodeQuantity (raw : UInt8) : Except String Quantity :=
  match raw.toNat with
  | 0 => .ok .zero
  | 1 => .ok .one
  | 2 => .ok .many
  | _ => .error "invalid-quantity-tag"

private def decodeBody : ReaderM WireModule := do
  let lockDigest := toHex (← readSlice 32)
  let strCount ← readU32LE
  let mut strings : Array String := #[]
  for _ in [0:strCount] do
    strings := strings.push (← readUtf8)

  let lvCount ← readU32LE
  let mut levels : Array Level := #[]
  for id in [0:lvCount] do
    let tag ← readU8
    let lv ← match tag.toNat with
      | 0 => pure Level.zero
      | 1 => pure (Level.succ (← pickDag levels id))
      | 2 =>
          let a ← pickDag levels id
          let b ← pickDag levels id
          pure (Level.max a b)
      | 3 =>
          let a ← pickDag levels id
          let b ← pickDag levels id
          pure (Level.imax a b)
      | 4 => pure (Level.param (← pickStr strings))
      | _ => throw "invalid-level-tag"
    levels := levels.push lv

  let cCount ← readU32LE
  let mut constraints : Array WireLevelConstraint := #[]
  for _ in [0:cCount] do
    let kind ← readU8
    match kind.toNat with
    | 0 =>
        let fromLv ← pickStr strings
        let toLv ← pickStr strings
        let weight ← readI32LE
        constraints := constraints.push (.offset fromLv toLv weight)
    | 1 =>
        let l ← pickDag levels levels.size
        let r ← pickDag levels levels.size
        let t ← pickDag levels levels.size
        constraints := constraints.push (.imax l r t)
    | _ => throw "unsupported-universe-constraint"

  let tCount ← readU32LE
  let mut terms : Array Expr := #[]
  for id in [0:tCount] do
    let tag ← readU8
    let expr ← match tag.toNat with
      | 0 => pure (Expr.var (← readU32LE))
      | 1 => pure (Expr.const (← pickStr strings))
      | 2 => pure (Expr.sort (← pickDag levels levels.size))
      | 3 =>
          let q ← liftM (decodeQuantity (← readU8))
          let a ← pickDag terms id
          let b ← pickDag terms id
          pure (Expr.pi q a b)
      | 4 =>
          let q ← liftM (decodeQuantity (← readU8))
          let a ← pickDag terms id
          let b ← pickDag terms id
          pure (Expr.lam q a b)
      | 5 => pure (Expr.app (← pickDag terms id) (← pickDag terms id))
      | 6 => pure (Expr.sigma (← pickDag terms id) (← pickDag terms id))
      | 7 => pure (Expr.pair (← pickDag terms id) (← pickDag terms id) (← pickDag terms id))
      | 8 => pure (Expr.fst (← pickDag terms id))
      | 9 => pure (Expr.snd (← pickDag terms id))
      | 10 => pure Expr.empty
      | 11 => pure (Expr.emptyElim (← pickDag terms id) (← pickDag terms id))
      | 12 => pure Expr.unit
      | 13 => pure Expr.star
      | 14 => pure (Expr.unitElim (← pickDag terms id) (← pickDag terms id) (← pickDag terms id))
      | 15 => pure Expr.bit
      | 16 => pure Expr.bit0
      | 17 => pure Expr.bit1
      | 18 => pure (Expr.bitElim (← pickDag terms id) (← pickDag terms id) (← pickDag terms id) (← pickDag terms id))
      | 19 => pure (Expr.wtype (← pickDag terms id) (← pickDag terms id))
      | 20 => pure (Expr.sup (← pickDag terms id) (← pickDag terms id) (← pickDag terms id))
      | 21 => pure (Expr.wrec (← pickDag terms id) (← pickDag terms id) (← pickDag terms id))
      | 22 => pure (Expr.id (← pickDag terms id) (← pickDag terms id) (← pickDag terms id))
      | 23 => pure (Expr.refl (← pickDag terms id) (← pickDag terms id))
      | 24 => pure (Expr.jElim (← pickDag terms id) (← pickDag terms id) (← pickDag terms id))
      | 25 => pure (Expr.quot (← pickDag terms id) (← pickDag terms id))
      | 26 => pure (Expr.qmk (← pickDag terms id) (← pickDag terms id))
      | 27 => pure (Expr.qlift (← pickDag terms id) (← pickDag terms id) (← pickDag terms id))
      | 28 => pure (Expr.qsound (← pickDag terms id) (← pickDag terms id) (← pickDag terms id) (← pickDag terms id))
      | _ => throw "invalid-expression-tag"
    terms := terms.push expr

  let dCount ← readU32LE
  let mut decls : Array WireDecl := #[]
  for _ in [0:dCount] do
    let kind ← readU8
    let name ← pickStr strings
    let univParams ← readU32LE
    let expTy ← pickDag terms terms.size
    let hasVal ← readU8
    if kind.toNat > 2 || hasVal.toNat > 1 then
      throw "invalid-declaration"
    let val ← if hasVal.toNat == 1 then pure (some (← pickDag terms terms.size)) else pure none
    let axFlags ← readU32LE
    decls := decls.push {
      kind := kind
      name := name
      universeParamCount := UInt32.ofNat univParams
      expectedType := expTy
      value := val
      axiomFlags := UInt32.ofNat axFlags
    }

  let declaredAxioms ← readStrList strings
  let declaredOpenClaims ← readStrList strings
  let declaredOracles ← readStrList strings
  let sealCount ← readU32LE
  let mut seals : Array ImportSeal := #[]
  for _ in [0:sealCount] do
    let modPath ← pickStr strings
    let dig := toHex (← readSlice 32)
    seals := seals.push { modulePath := modPath, digest := dig }

  let finalState ← get
  if finalState.pos != finalState.buf.size then
    throw "trailing-bytes"
  pure {
    lockDigest := lockDigest
    constraints := constraints
    declarations := decls
    declaredAxioms := declaredAxioms
    declaredOpenClaims := declaredOpenClaims
    declaredOracles := declaredOracles
    importSeals := seals
  }

/-- Decode and authenticate a canonical `BEAM` v1 (`deck.proof.beam`) byte array. -/
def decodeProofBeam (raw : ByteArray) : Except String WireModule := do
  if raw.size < 124 then
    throw "truncated-artifact"
  let sealedLen := raw.size - 58
  let trailerPrefix := raw.extract sealedLen (sealedLen + 26)
  if !bytesEqual trailerPrefix beamProofTrailerPrefix then
    throw "invalid-beam-trailer"
  let sealedBytes := raw.extract 0 sealedLen
  let trailerDigest := raw.extract (sealedLen + 26) raw.size
  if !bytesEqual (sha256 sealedBytes) trailerDigest then
    throw "sha256-trailer-mismatch"
  if !bytesEqual (sealedBytes.extract 0 16) beamProofPreamble then
    throw "invalid-header"
  let decodeFrame : ReaderM WireModule := do
    let _ ← readSlice 16
    let frameKind ← readU8
    let frameFlags ← readU8
    let frameReserved ← readU16LE
    let streamId ← readU32LE
    let framePayloadLen ← readU32LE
    let uncompressedLen ← readU32LE
    let expectedFrameLen := sealedLen - 32
    if frameKind.toNat != 2 || frameFlags.toNat != 8 || frameReserved != 0 ||
        streamId != 0 || uncompressedLen != 0 ||
        framePayloadLen > maxBeamFrameBytes || framePayloadLen != expectedFrameLen then
      throw "invalid-beam-frame"
    let bytesTag ← readU8
    let (bodyHeaderLen, bodyLen) ← match bytesTag.toNat with
      | 209 => pure (2, (← readU8).toNat)
      | 210 =>
          let n ← readU16LE
          if n < 256 then throw "invalid-beam-bytes"
          pure (3, n)
      | 211 =>
          let n ← readU32LE
          if n < 65536 then throw "invalid-beam-bytes"
          pure (5, n)
      | _ => throw "invalid-beam-bytes"
    if bodyHeaderLen + bodyLen != framePayloadLen then
      throw "invalid-beam-bytes"
    decodeBody
  match decodeFrame.run { buf := sealedBytes, pos := 0 } with
  | .ok (mod, _) => .ok mod
  | .error e => .error e

/-! ## Universe Normalization, Comparison & Bellman-Ford Acyclicity -/

private def splitOffsetGo : Nat → Level → Int → Option (String × Int)
  | 0, _, _ => none
  | fuel + 1, .succ inner, steps => splitOffsetGo fuel inner (steps + 1)
  | _, .zero, steps => some (zeroNode, steps)
  | _, .param name, steps => some (name, steps)
  | _, _, _ => none

private def splitOffset (lv : Level) : Option (String × Int) :=
  splitOffsetGo 65 lv 0

private def isNonzeroLevel : Nat → Level → Bool
  | 0, _ => false
  | _ + 1, .succ _ => true
  | n + 1, .max a b => isNonzeroLevel n a || isNonzeroLevel n b
  | n + 1, .imax _ b => isNonzeroLevel n b
  | _ + 1, .zero | _ + 1, .param _ => false

private def normalizeLevel : Nat → Level → Level
  | 0, lv => lv
  | _ + 1, .zero => .zero
  | _ + 1, .param s => .param s
  | n + 1, .succ a => .succ (normalizeLevel n a)
  | n + 1, .max a b =>
      let l := normalizeLevel n a
      let r := normalizeLevel n b
      match l, r with
      | .zero, _ => r
      | _, .zero => l
      | .succ x, .succ y => .succ (normalizeLevel n (.max x y))
      | _, _ => .max l r
  | n + 1, .imax a b =>
      let l := normalizeLevel n a
      let r := normalizeLevel n b
      match r with
      | .zero => .zero
      | .succ _ => normalizeLevel n (.max l r)
      | _ => .imax l r

private def isPropLevel (lv : Level) : Bool :=
  match normalizeLevel 64 lv with
  | .zero => true
  | _ => false

private def levelLeq : Nat → Level → Level → Bool
  | 0, _, _ => false
  | _ + 1, .zero, _ => true
  | n + 1, .max a b, right => levelLeq n a right && levelLeq n b right
  | n + 1, .imax a b, right => levelLeq n a right && levelLeq n b right
  | n + 1, left, .max a b => levelLeq n left a || levelLeq n left b
  | n + 1, left, .imax a b => isNonzeroLevel n b && levelLeq n left (.max a b)
  | _ + 1, left, right =>
      match splitOffset left, splitOffset right with
      | some (lb, lc), some (rb, rc) => (lb == zeroNode || lb == rb) && decide (lc <= rc)
      | _, _ => false

private def levelsEqual (a b : Level) : Bool :=
  let l := normalizeLevel 64 a
  let r := normalizeLevel 64 b
  levelLeq 64 l r && levelLeq 64 r l

private def toLevelEdge (lhs rhs : Level) : Option LevelConstraint :=
  match splitOffset (normalizeLevel 64 lhs), splitOffset (normalizeLevel 64 rhs) with
  | some (lb, lc), some (rb, rc) => some { fromLevel := lb, toLevel := rb, weight := lc - rc }
  | _, _ => none

private def getDist (dist : Array (String × Int)) (key : String) : Int :=
  match dist.find? (fun p => p.1 == key) with
  | some (_, v) => v
  | none => 0

private def setDist (dist : Array (String × Int)) (key : String) (value : Int) : Array (String × Int) :=
  match dist.findIdx? (fun p => p.1 == key) with
  | some idx => dist.set! idx (key, value)
  | none => dist.push (key, value)

private def checkUniverseAcyclicity (constraints : Array WireLevelConstraint) : Except String Unit := do
  let mut edges : Array LevelConstraint := #[]
  for c in constraints do
    match c with
    | .offset fromLv toLv w =>
        edges := edges.push { fromLevel := fromLv, toLevel := toLv, weight := w }
    | .imax l r t =>
        if !isPropLevel r then
          match toLevelEdge l t, toLevelEdge r t with
          | some e1, some e2 =>
              edges := edges.push e1
              edges := edges.push e2
          | _, _ => throw "unsupported-imax-constraint"
  if edges.isEmpty then
    return ()
  let mut dist : Array (String × Int) := #[(zeroNode, 0)]
  for _ in [0 : edges.size + 1] do
    let mut changed := false
    for e in edges do
      let candidate := getDist dist e.fromLevel + e.weight
      if candidate > getDist dist e.toLevel then
        dist := setDist dist e.toLevel candidate
        changed := true
    if getDist dist zeroNode > 0 then
      throw "universe-below-zero"
    if !changed then
      return ()
  throw "universe-cycle"

/-! ## Bidirectional 8-Primitive Typechecker (Checker C) -/

private def isTypeFormer : Expr → Bool
  | .sort _ | .pi _ _ _ | .sigma _ _ | .empty | .unit | .bit
  | .wtype _ _ | .id _ _ _ | .quot _ _ => true
  | _ => false

private def mentionsVar (target : Nat) : Expr → Bool
  | .var i => i == target
  | .sort _ | .const _ | .empty | .unit | .star | .bit | .bit0 | .bit1 => false
  | .pi _ d c | .lam _ d c | .sigma d c | .wtype d c =>
      mentionsVar target d || mentionsVar (target + 1) c
  | .app a b | .emptyElim a b | .refl a b | .quot a b | .qmk a b =>
      mentionsVar target a || mentionsVar target b
  | .fst a | .snd a => mentionsVar target a
  | .pair a b c | .unitElim a b c | .sup a b c | .wrec a b c
  | .id a b c | .jElim a b c | .qlift a b c =>
      mentionsVar target a || mentionsVar target b || mentionsVar target c
  | .bitElim a b c d | .qsound a b c d =>
      mentionsVar target a || mentionsVar target b || mentionsVar target c || mentionsVar target d

private def lookupAssoc {α : Type} (xs : List (String × α)) (key : String) : Option α :=
  match xs with
  | [] => none
  | (k, v) :: rest => if k == key then some v else lookupAssoc rest key

private def insertUnique (xs : List String) (s : String) : List String :=
  if xs.contains s then xs else xs ++ [s]

private def sortStrings (xs : List String) : List String :=
  xs.mergeSort (· <= ·)

private def exprArrow (a b : Expr) : Expr := .pi .many a b

private structure CheckState where
  symbolTypes : List (String × Expr) := []
  defValues : List (String × Expr) := []
  defAxioms : List (String × List String) := []
  axiomNames : List String := []
  axiomLedger : List String := []
  allowedAxioms : List String := []
  enforcePure : Bool := true
  context : Array Expr := #[]
  allowPropIrrelevance : Bool := true
  remaining : Nat := 50000

private abbrev CheckM := StateT CheckState (Except String)

private def stepBudget : CheckM Unit := do
  let st ← get
  if st.remaining == 0 then
    throw "step-budget-exhausted"
  set { st with remaining := st.remaining - 1 }

private def withContext {α : Type} (dom : Expr) (act : CheckM α) : CheckM α := do
  let st ← get
  set { st with context := st.context.push dom }
  try
    let res ← act
    let st' ← get
    set { st' with context := st'.context.pop }
    pure res
  catch e =>
    let st' ← get
    set { st' with context := st'.context.pop }
    throw e

private def withPropIrrelevanceDisabled {α : Type} (act : CheckM α) : CheckM α := do
  let st ← get
  set { st with allowPropIrrelevance := false }
  try
    let res ← act
    let st' ← get
    set { st' with allowPropIrrelevance := true }
    pure res
  catch e =>
    let st' ← get
    set { st' with allowPropIrrelevance := true }
    throw e

private def collectAxiomsExpr (e : Expr) : CheckM (List String) := do
  let st ← get
  let rec go (acc : List String) (expr : Expr) : List String :=
    match expr with
    | .sort _ | .var _ | .empty | .unit | .star | .bit | .bit0 | .bit1 => acc
    | .const name =>
        let acc1 := if st.axiomNames.contains name then insertUnique acc name else acc
        match lookupAssoc st.defAxioms name with
        | some axs => axs.foldl insertUnique acc1
        | none => acc1
    | .qsound q l r p =>
        let acc1 := insertUnique acc "quot-sound"
        go (go (go (go acc1 q) l) r) p
    | .pi _ a b | .lam _ a b | .app a b | .sigma a b | .emptyElim a b
    | .wtype a b | .refl a b | .quot a b | .qmk a b => go (go acc a) b
    | .fst a | .snd a => go acc a
    | .pair a b c | .unitElim a b c | .sup a b c | .wrec a b c
    | .id a b c | .jElim a b c | .qlift a b c => go (go (go acc a) b) c
    | .bitElim a b c d => go (go (go (go acc a) b) c) d
  pure (go [] e)

private def cap2 (n : Nat) : Nat := if n >= 2 then 2 else n
private def addUse (a b : Nat × Nat) : Nat × Nat := (cap2 (a.1 + b.1), cap2 (a.2 + b.2))
private def scaleManyUse (u : Nat × Nat) : Nat × Nat := if u.2 == 0 then (0, 0) else (0, 2)

mutual

partial def whnfC (expr : Expr) : CheckM Expr := do
  stepBudget
  match expr with
  | .const name =>
      let st ← get
      match lookupAssoc st.defValues name with
      | some v => whnfC v
      | none => pure expr
  | .app fn arg =>
      let head ← whnfC fn
      match head with
      | .lam _ _ body => whnfC (subst0 body arg)
      | _ => pure (.app head arg)
  | .fst inner =>
      let head ← whnfC inner
      match head with
      | .pair a _ _ => whnfC a
      | _ => pure (.fst head)
  | .snd inner =>
      let head ← whnfC inner
      match head with
      | .pair _ b _ => whnfC b
      | _ => pure (.snd head)
  | .unitElim _ base target =>
      match ← whnfC target with
      | .star => whnfC base
      | _ => pure expr
  | .bitElim _ z o target =>
      match ← whnfC target with
      | .bit0 => whnfC z
      | .bit1 => whnfC o
      | _ => pure expr
  | .wrec m step target =>
      match ← whnfC target with
      | .sup a f ty =>
          match ← whnfC ty with
          | .wtype _ pos =>
              let recTerm := Expr.wrec (shift1 m) (shift1 step) (.app (shift1 f) (.var 0))
              let ih := Expr.lam .many (subst0 pos a) recTerm
              whnfC (.app (.app (.app step a) f) ih)
          | _ => pure expr
      | _ => pure expr
  | .jElim _ base pf =>
      match ← whnfC pf with
      | .refl _ _ => whnfC base
      | _ => pure expr
  | .qlift fn _ target =>
      match ← whnfC target with
      | .qmk _ v => whnfC (.app fn v)
      | _ => pure expr
  | _ => pure expr

partial def countUsageC (expr : Expr) (target : Nat) (linear : Bool) : CheckM (Nat × Nat) := do
  stepBudget
  match expr with
  | .var idx => pure (if idx == target then (1, 1) else (0, 0))
  | .lam _ dom body =>
      let res ← withContext dom (countUsageC body (target + 1) linear)
      pure (if res.2 == 0 then res else scaleManyUse res)
  | .app fn arg =>
      let fu ← countUsageC fn target linear
      let au ← countUsageC arg target linear
      let ft ← whnfC (← inferTypeC fn)
      match ft with
      | .pi .zero _ _ => pure fu
      | .pi .one _ _ => pure (addUse fu au)
      | _ => pure (addUse fu (scaleManyUse au))
  | .pair a b _ | .sup a b _ =>
      pure (addUse (← countUsageC a target linear) (← countUsageC b target linear))
  | .fst a | .snd a | .emptyElim _ a | .qmk _ a => countUsageC a target linear
  | .unitElim _ b t =>
      pure (addUse (← countUsageC b target linear) (← countUsageC t target linear))
  | .bitElim _ z o t =>
      let zu ← countUsageC z target linear
      let ou ← countUsageC o target linear
      let tu ← countUsageC t target linear
      pure (addUse (Nat.min zu.1 ou.1, Nat.max zu.2 ou.2) tu)
  | .wrec _ step t =>
      pure (addUse (← countUsageC t target linear) (scaleManyUse (← countUsageC step target linear)))
  | .jElim _ base pf =>
      let bu ← countUsageC base target linear
      if linear then pure (addUse bu (← countUsageC pf target linear)) else pure bu
  | .qlift fn _ t =>
      pure (addUse (← countUsageC fn target linear) (← countUsageC t target linear))
  | _ => pure (0, 0)

partial def equalUnderC (domain left right : Expr) : CheckM Bool :=
  withContext domain (defeqC left right)

partial def etaMatchesLambdaC (q : Quantity) (dom body other : Expr) (lamOnLeft : Bool) : CheckM Bool := do
  let otherTyOpt ← try
    let ty ← inferTypeC other
    let pi ← whnfC ty
    pure (some pi)
  catch e =>
    if e == "step-budget-exhausted" then throw e
    else pure none
  match otherTyOpt with
  | some (.pi q' dom' _) =>
      if q != q' then pure false
      else if !(← defeqC dom dom') then pure false
      else
        let applied := Expr.app (shift1 other) (.var 0)
        if lamOnLeft then equalUnderC dom body applied else equalUnderC dom applied body
  | _ => pure false

partial def defeqHeadC (left right : Expr) : CheckM Bool := do
  match left, right with
  | .lam q1 d1 b1, .lam q2 d2 b2 =>
      if q1 != q2 then pure false
      else if !(← defeqC d1 d2) then pure false
      else equalUnderC d1 b1 b2
  | .lam q d b, other => etaMatchesLambdaC q d b other true
  | other, .lam q d b => etaMatchesLambdaC q d b other false
  | .pair a1 b1 _, .pair a2 b2 _ =>
      if !(← defeqC a1 a2) then pure false else defeqC b1 b2
  | .pair a1 b1 _, other =>
      if !(← defeqC a1 (.fst other)) then pure false else defeqC b1 (.snd other)
  | other, .pair a2 b2 _ =>
      if !(← defeqC (.fst other) a2) then pure false else defeqC (.snd other) b2
  | .var i, .var j => pure (i == j)
  | .const a, .const b => pure (a == b)
  | .sort u, .sort v => pure (levelsEqual u v)
  | .pi q1 d1 c1, .pi q2 d2 c2 =>
      if q1 != q2 then pure false
      else if !(← defeqC d1 d2) then pure false
      else equalUnderC d1 c1 c2
  | .sigma a1 b1, .sigma a2 b2 =>
      if !(← defeqC a1 a2) then pure false else equalUnderC a1 b1 b2
  | .wtype a1 b1, .wtype a2 b2 =>
      if !(← defeqC a1 a2) then pure false else equalUnderC a1 b1 b2
  | .sup a1 f1 _, .sup a2 f2 _ =>
      if !(← defeqC a1 a2) then pure false else defeqC f1 f2
  | .empty, .empty | .unit, .unit | .star, .star | .bit, .bit | .bit0, .bit0 | .bit1, .bit1 =>
      pure true
  | .fst a, .fst b | .snd a, .snd b => defeqC a b
  | .app a1 b1, .app a2 b2 | .emptyElim a1 b1, .emptyElim a2 b2
  | .refl a1 b1, .refl a2 b2 | .quot a1 b1, .quot a2 b2 | .qmk a1 b1, .qmk a2 b2 =>
      if !(← defeqC a1 a2) then pure false else defeqC b1 b2
  | .unitElim a1 b1 c1, .unitElim a2 b2 c2 | .wrec a1 b1 c1, .wrec a2 b2 c2
  | .id a1 b1 c1, .id a2 b2 c2 | .jElim a1 b1 c1, .jElim a2 b2 c2
  | .qlift a1 b1 c1, .qlift a2 b2 c2 =>
      if !(← defeqC a1 a2) then pure false
      else if !(← defeqC b1 b2) then pure false
      else defeqC c1 c2
  | .bitElim a1 b1 c1 d1, .bitElim a2 b2 c2 d2 | .qsound a1 b1 c1 d1, .qsound a2 b2 c2 d2 =>
      if !(← defeqC a1 a2) then pure false
      else if !(← defeqC b1 b2) then pure false
      else if !(← defeqC c1 c2) then pure false
      else defeqC d1 d2
  | _, _ => pure false

partial def defeqC (left right : Expr) : CheckM Bool := do
  stepBudget
  match left, right with
  | .const a, .const b => if a == b then return true
  | _, _ => pure ()
  let lh ← whnfC left
  let rh ← whnfC right
  if ← defeqHeadC lh rh then
    return true
  let st ← get
  if st.allowPropIrrelevance && !isTypeFormer lh && !isTypeFormer rh then
    let ltOpt ← try pure (some (← inferTypeC lh)) catch e =>
      if e == "step-budget-exhausted" then throw e else pure none
    match ltOpt with
    | none => return false
    | some lt =>
        let lsOpt ← try pure (some (← inferSortC lt)) catch e =>
          if e == "step-budget-exhausted" then throw e else pure none
        match lsOpt with
        | none => return false
        | some ls =>
            if isPropLevel ls then
              let rtOpt ← try pure (some (← inferTypeC rh)) catch e =>
                if e == "step-budget-exhausted" then throw e else pure none
              match rtOpt with
              | none => return false
              | some rt =>
                  withPropIrrelevanceDisabled (defeqC lt rt)
            else
              return false
  else
    return false

partial def inferSortC (subject : Expr) : CheckM Level := do
  let ty ← inferTypeC subject
  match ← whnfC ty with
  | .sort lv => pure lv
  | _ => throw "unexpected-form"

partial def checkTypeC (subject expected : Expr) : CheckM Unit := do
  let actual ← inferTypeC subject
  if !(← defeqC actual expected) then
    throw "type-mismatch"

partial def checkMotiveC (motive targetTy : Expr) : CheckM Unit := do
  let mt ← whnfC (← inferTypeC motive)
  match mt with
  | .pi _ dom cod =>
      if !(← defeqC dom targetTy) then
        throw "invalid-motive"
      let ok ← withContext targetTy do
        match ← whnfC cod with
        | .sort _ => pure true
        | _ => pure false
      if !ok then throw "invalid-motive"
  | _ => throw "invalid-motive"

partial def inferTypeC (subject : Expr) : CheckM Expr := do
  stepBudget
  match subject with
  | .var idx =>
      let st ← get
      if idx >= st.context.size then
        throw "unbound-variable"
      match st.context[st.context.size - 1 - idx]? with
      | some entry => pure (shift (idx + 1) entry)
      | none => throw "unbound-variable"
  | .const name =>
      let st ← get
      match lookupAssoc st.symbolTypes name with
      | some ty => pure ty
      | none => throw "unknown-constant"
  | .sort u => pure (.sort (.succ u))
  | .star => pure .unit
  | .bit0 | .bit1 => pure .bit
  | .empty | .unit | .bit => pure (.sort (.succ .zero))
  | .pi _ dom cod =>
      let lu ← inferSortC dom
      let rv ← withContext dom (inferSortC cod)
      pure (.sort (.imax lu rv))
  | .sigma a b =>
      let lu ← inferSortC a
      let rv ← withContext a (inferSortC b)
      pure (.sort (.max lu rv))
  | .wtype a b =>
      let lu ← inferSortC a
      let rv ← withContext a (inferSortC b)
      pure (.sort (.max (.succ .zero) (.max lu rv)))
  | .lam q dom body =>
      let _ ← inferSortC dom
      let bodyTy ← withContext dom do
        let bTy ← inferTypeC body
        let bLv ← inferSortC bTy
        match q with
        | .zero =>
            let used ← countUsageC body 0 false
            if !isPropLevel bLv && used.2 > 0 then
              throw "qtt-erased-variable-used"
        | .one =>
            let used ← countUsageC body 0 true
            if !(used.1 == 1 && used.2 == 1) then
              throw "qtt-linear-violation"
        | .many => pure ()
        pure bTy
      pure (.pi q dom bodyTy)
  | .app fn arg =>
      match ← whnfC (← inferTypeC fn) with
      | .pi _ dom cod =>
          checkTypeC arg dom
          pure (subst0 cod arg)
      | _ => throw "unexpected-form"
  | .pair a b asTy =>
      let _ ← inferSortC asTy
      match ← whnfC asTy with
      | .sigma dom cod =>
          checkTypeC a dom
          checkTypeC b (subst0 cod a)
          pure asTy
      | _ => throw "unexpected-form"
  | .sup a f asTy =>
      let _ ← inferSortC asTy
      match ← whnfC asTy with
      | .wtype shape pos =>
          checkTypeC a shape
          let childTy := exprArrow (subst0 pos a) (shift1 asTy)
          checkTypeC f childTy
          pure asTy
      | _ => throw "unexpected-form"
  | .fst inner =>
      match ← whnfC (← inferTypeC inner) with
      | .sigma dom _ => pure dom
      | _ => throw "unexpected-form"
  | .snd inner =>
      match ← whnfC (← inferTypeC inner) with
      | .sigma _ cod => pure (subst0 cod (.fst inner))
      | _ => throw "unexpected-form"
  | .emptyElim motive pf =>
      let _ ← inferSortC motive
      checkTypeC pf .empty
      pure motive
  | .unitElim motive base target =>
      checkTypeC target .unit
      checkMotiveC motive .unit
      checkTypeC base (.app motive .star)
      pure (.app motive target)
  | .bitElim motive z o target =>
      checkTypeC target .bit
      checkMotiveC motive .bit
      checkTypeC z (.app motive .bit0)
      checkTypeC o (.app motive .bit1)
      pure (.app motive target)
  | .wrec motive step target =>
      match ← whnfC (← inferTypeC target) with
      | .wtype shape pos =>
          let wt := Expr.wtype shape pos
          checkMotiveC motive wt
          let stepTy :=
            exprArrow shape
              (exprArrow (exprArrow pos (shift 2 wt))
                (exprArrow
                  (exprArrow (shift1 pos) (.app (shift 3 motive) (.app (.var 1) (.var 0))))
                  (.app (shift 3 motive) (.sup (.var 2) (.var 1) (shift 3 wt)))))
          checkTypeC step stepTy
          pure (.app motive target)
      | _ => throw "unexpected-form"
  | .id carrier lhs rhs =>
      let _ ← inferSortC carrier
      checkTypeC lhs carrier
      checkTypeC rhs carrier
      pure (.sort .zero)
  | .refl carrier val =>
      let _ ← inferSortC carrier
      checkTypeC val carrier
      pure (.id carrier val val)
  | .jElim motive base pf =>
      match ← whnfC (← inferTypeC pf) with
      | .id carrier lhs rhs =>
          match ← whnfC (← inferTypeC motive) with
          | .pi q1 dom1 cod1 =>
              if q1 == .one || !(← defeqC dom1 carrier) then
                throw "invalid-identity-motive"
              let innerValid ← withContext carrier do
                match ← whnfC cod1 with
                | .pi q2 dom2 cod2 =>
                    let expDom := Expr.id (shift1 carrier) (shift1 lhs) (.var 0)
                    if q2 == .one || !(← defeqC dom2 expDom) then
                      pure false
                    else
                      withContext dom2 do
                        match ← whnfC cod2 with
                        | .sort _ => pure true
                        | _ => pure false
                | _ => pure false
              if !innerValid then
                throw "invalid-identity-motive"
              checkTypeC base (.app (.app motive lhs) (.refl carrier lhs))
              pure (.app (.app motive rhs) pf)
          | _ => throw "invalid-identity-motive"
      | _ => throw "unexpected-form"
  | .quot carrier rel =>
      let clv ← inferSortC carrier
      checkTypeC rel (exprArrow carrier (exprArrow (shift1 carrier) (.sort .zero)))
      pure (.sort clv)
  | .qmk qTy val =>
      let _ ← inferSortC qTy
      match ← whnfC qTy with
      | .quot carrier _ =>
          checkTypeC val carrier
          pure qTy
      | _ => throw "unexpected-form"
  | .qsound qTy lhs rhs relPf =>
      let _ ← inferSortC qTy
      match ← whnfC qTy with
      | .quot carrier rel =>
          checkTypeC lhs carrier
          checkTypeC rhs carrier
          checkTypeC relPf (.app (.app rel lhs) rhs)
          pure (.id qTy (.qmk qTy lhs) (.qmk qTy rhs))
      | _ => throw "unexpected-form"
  | .qlift fn resp target =>
      match ← whnfC (← inferTypeC target) with
      | .quot carrier rel =>
          match ← whnfC (← inferTypeC fn) with
          | .pi _ fDom fCod =>
              if !(← defeqC fDom carrier) then
                throw "quotient-lift-domain-mismatch"
              let cod ← if mentionsVar 0 fCod then
                withContext carrier (whnfC fCod)
              else
                pure fCod
              if mentionsVar 0 cod then
                throw "quotient-lift-dependent-codomain"
              let resTy := subst0 cod .star
              let carrierLv ← inferSortC carrier
              let resLv ← inferSortC resTy
              if isPropLevel carrierLv && !isPropLevel resLv then
                throw "prop-large-elimination-forbidden"
              let respTy :=
                exprArrow carrier
                  (exprArrow (shift1 carrier)
                    (exprArrow (.app (.app (shift 2 rel) (.var 1)) (.var 0))
                      (.id (shift 3 resTy) (.app (shift 3 fn) (.var 2)) (.app (shift 3 fn) (.var 1)))))
              checkTypeC resp respTy
              pure resTy
          | _ => throw "quotient-lift-domain-mismatch"
      | _ => throw "unexpected-form"

end

private def checkDeclarationC (decl : WireDecl) : CheckM Unit := do
  let st0 ← get
  if (lookupAssoc st0.symbolTypes decl.name).isSome then
    throw "duplicate-declaration"
  if (decl.axiomFlags &&& 16) != 0 then
    throw "open-claims-forbidden"
  set { st0 with context := #[], allowPropIrrelevance := true }
  let _ ← inferSortC decl.expectedType
  let mut used ← collectAxiomsExpr decl.expectedType
  match decl.value with
  | none =>
      if decl.kind.toNat != 2 then
        throw "missing-proof-body"
      used := insertUnique used decl.name
      let st1 ← get
      let mut ledger := st1.axiomLedger
      for ax in used do
        if st1.enforcePure && !st1.allowedAxioms.contains ax then
          throw "axiom-not-allowed"
        ledger := insertUnique ledger ax
      set { st1 with
        axiomLedger := ledger
        symbolTypes := (decl.name, decl.expectedType) :: st1.symbolTypes
        axiomNames := insertUnique st1.axiomNames decl.name }
  | some val =>
      if decl.kind.toNat == 2 then
        throw "axiom-with-body"
      checkTypeC val decl.expectedType
      for ax in (← collectAxiomsExpr val) do
        used := insertUnique used ax
      let st1 ← get
      let mut ledger := st1.axiomLedger
      for ax in used do
        if st1.enforcePure && !st1.allowedAxioms.contains ax then
          throw "axiom-not-allowed"
        ledger := insertUnique ledger ax
      set { st1 with
        axiomLedger := ledger
        symbolTypes := (decl.name, decl.expectedType) :: st1.symbolTypes
        defValues := (decl.name, val) :: st1.defValues
        defAxioms := (decl.name, used) :: st1.defAxioms }

/-- Verify a decoded `WireModule` against `WirePolicy`. -/
def verifyWireModule (mod : WireModule) (policy : WirePolicy) : TrustManifest :=
  if policy.expectedLockDigest.isEmpty || mod.lockDigest != policy.expectedLockDigest then
    TrustManifest.fail "kernel-lock-digest-mismatch"
  else if !mod.declaredOpenClaims.isEmpty then
    TrustManifest.fail "open-claims-forbidden"
  else if !mod.declaredOracles.isEmpty then
    TrustManifest.fail "oracles-forbidden"
  else
    let checkSeals : Except String Unit := do
      let mut actual : List (String × String) := []
      for s in mod.importSeals do
        match lookupAssoc actual s.modulePath with
        | some prev => if prev != s.digest then throw "import-seal-mismatch"
        | none => actual := (s.modulePath, s.digest) :: actual
      for (expPath, expDig) in policy.expectedImportSeals do
        if expDig.isEmpty then throw "import-seal-mismatch"
        match lookupAssoc actual expPath with
        | none => throw "missing-import-seal"
        | some got => if got != expDig then throw "import-seal-mismatch"
    match checkSeals with
    | .error code => TrustManifest.fail code
    | .ok () =>
        match checkUniverseAcyclicity mod.constraints with
        | .error code => TrustManifest.fail code
        | .ok () =>
            let runDecls : CheckM Nat := do
              let mut verified := 0
              for d in mod.declarations do
                checkDeclarationC d
                if d.kind.toNat == 1 then
                  verified := verified + 1
              let st ← get
              let mut ledger := st.axiomLedger
              for ax in mod.declaredAxioms do
                if st.enforcePure && !st.allowedAxioms.contains ax then
                  throw "axiom-not-allowed"
                ledger := insertUnique ledger ax
              set { st with axiomLedger := ledger }
              pure verified
            let initState : CheckState := {
              allowedAxioms := policy.allowedAxioms
              enforcePure := policy.enforcePureConstructive
              remaining := policy.stepLimit
            }
            match runDecls.run initState with
            | .error code => TrustManifest.fail code
            | .ok (verified, finalSt) =>
                { ok := true
                  axioms := sortStrings finalSt.axiomLedger
                  openClaims := []
                  oracles := []
                  importSeals := mod.importSeals.toList
                  verifiedCount := verified
                  errorCode := ""
                  errorMessage := "" }

/-- Decode and verify canonical `BEAM` v1 (`deck.proof.beam`) bytes with Checker C. -/
def verifyProofBeam (raw : ByteArray) (policy : WirePolicy) : TrustManifest :=
  match decodeProofBeam raw with
  | .ok mod => verifyWireModule mod policy
  | .error code => TrustManifest.fail code

end MicroKernel.BeamWire
