-- Opt-in formally specified FIPS 180-4 SHA-256 in Lean 4.
-- Translated directly into executable Fate 4.0+ by `@fate/lean`.

namespace VerifiedSha256

structure DigestState where
  word0 : UInt32
  word1 : UInt32
  word2 : UInt32
  word3 : UInt32
  word4 : UInt32
  word5 : UInt32
  word6 : UInt32
  word7 : UInt32

def rotateRight32 (value : UInt32) (amount : UInt32) : UInt32 :=
  (value >>> amount) ||| (value <<< (32 - amount))

def chooseWord (x : UInt32) (y : UInt32) (z : UInt32) : UInt32 :=
  (x &&& y) ^^^ ((~~~x) &&& z)

def majorityWord (x : UInt32) (y : UInt32) (z : UInt32) : UInt32 :=
  (x &&& y) ^^^ (x &&& z) ^^^ (y &&& z)

def upperSigma0 (x : UInt32) : UInt32 :=
  (rotateRight32 x 2) ^^^ (rotateRight32 x 13) ^^^ (rotateRight32 x 22)

def upperSigma1 (x : UInt32) : UInt32 :=
  (rotateRight32 x 6) ^^^ (rotateRight32 x 11) ^^^ (rotateRight32 x 25)

def lowerSigma0 (x : UInt32) : UInt32 :=
  (rotateRight32 x 7) ^^^ (rotateRight32 x 18) ^^^ (x >>> 3)

def lowerSigma1 (x : UInt32) : UInt32 :=
  (rotateRight32 x 17) ^^^ (rotateRight32 x 19) ^^^ (x >>> 10)

def initialDigestState : DigestState :=
  { word0 := 1779033703,
    word1 := 3144134277,
    word2 := 1013904242,
    word3 := 2773480762,
    word4 := 1359893119,
    word5 := 2600822924,
    word6 := 528734635,
    word7 := 1541459225 }

def roundConstants : Array UInt32 :=
  #[1116352408, 1899447441, 3049323471, 3921009573,
    961987163, 1508970993, 2453635748, 2870763221,
    3624381080, 310598401, 607225278, 1426881987,
    1925078388, 2162078206, 2614888103, 3248222580,
    3835390401, 4022224774, 264347078, 604807628,
    770255983, 1249150122, 1555081692, 1996064986,
    2554220882, 2821834349, 2952996808, 3210313671,
    3336571891, 3584528711, 113926993, 338241895,
    666307205, 773529912, 1294757372, 1396182291,
    1695183700, 1986661051, 2177026350, 2456956037,
    2730485921, 2820302411, 3259730800, 3345764771,
    3516065817, 3600352804, 4094571909, 275423344,
    430227734, 506948616, 659060556, 883997877,
    958139571, 1322822218, 1537002063, 1747873779,
    1955562222, 2024104815, 2227730452, 2361852424,
    2428436474, 2756734187, 3204031479, 3329325298]

def readBigEndianWord (bytes : Array UInt8) (offset : Nat) : UInt32 :=
  let b0 : UInt32 := (bytes.get! offset).toUInt32 <<< 24
  let b1 : UInt32 := (bytes.get! (offset + 1)).toUInt32 <<< 16
  let b2 : UInt32 := (bytes.get! (offset + 2)).toUInt32 <<< 8
  let b3 : UInt32 := (bytes.get! (offset + 3)).toUInt32
  b0 ||| b1 ||| b2 ||| b3

def copyInputLoop (source : Array UInt8) (target : Array UInt8) (index : Nat) (remaining : Nat) : Array UInt8 :=
  if remaining > 0 then
    copyInputLoop source (target.push (source.get! index)) (index + 1) (remaining - 1)
  else
    target

def appendZeroLoop (buffer : Array UInt8) (remaining : Nat) : Array UInt8 :=
  if remaining > 0 then
    appendZeroLoop (buffer.push 0) (remaining - 1)
  else
    buffer

def padMessage (message : Array UInt8) : Array UInt8 :=
  let copied := copyInputLoop message Array.empty 0 message.size
  let withMarker := copied.push 128
  let remMod := withMarker.size % 64
  let zeroCount := if remMod <= 56 then 56 - remMod else 120 - remMod
  let withZeros := appendZeroLoop withMarker zeroCount
  let highBits : UInt32 := (message.size.toUInt32) >>> 29
  let lowBits : UInt32 := (message.size.toUInt32) <<< 3
  let p0 := withZeros.push ((highBits >>> 24) &&& 255).toUInt8
  let p1 := p0.push ((highBits >>> 16) &&& 255).toUInt8
  let p2 := p1.push ((highBits >>> 8) &&& 255).toUInt8
  let p3 := p2.push (highBits &&& 255).toUInt8
  let p4 := p3.push ((lowBits >>> 24) &&& 255).toUInt8
  let p5 := p4.push ((lowBits >>> 16) &&& 255).toUInt8
  let p6 := p5.push ((lowBits >>> 8) &&& 255).toUInt8
  p6.push (lowBits &&& 255).toUInt8

def loadInitialWords (padded : Array UInt8) (offset : Nat) (schedule : Array UInt32) (index : Nat) (remaining : Nat) : Array UInt32 :=
  if remaining > 0 then
    let word := readBigEndianWord padded (offset + index * 4)
    loadInitialWords padded offset (schedule.push word) (index + 1) (remaining - 1)
  else
    schedule

def extendScheduleLoop (schedule : Array UInt32) (index : Nat) (remaining : Nat) : Array UInt32 :=
  if remaining > 0 then
    let s1 : UInt32 := lowerSigma1 (schedule.get! (index - 2))
    let w7 : UInt32 := schedule.get! (index - 7)
    let s0 : UInt32 := lowerSigma0 (schedule.get! (index - 15))
    let w16 : UInt32 := schedule.get! (index - 16)
    let sumA : UInt32 := s1 + w7
    let sumB : UInt32 := s0 + w16
    let nextWord : UInt32 := sumA + sumB
    extendScheduleLoop (schedule.push nextWord) (index + 1) (remaining - 1)
  else
    schedule

def expandMessageSchedule (padded : Array UInt8) (offset : Nat) : Array UInt32 :=
  let first16 := loadInitialWords padded offset Array.empty 0 16
  extendScheduleLoop first16 16 48

def compressRoundLoop (constants : Array UInt32) (schedule : Array UInt32) (work : DigestState) (roundIndex : Nat) (remaining : Nat) : DigestState :=
  if remaining > 0 then
    let t1a : UInt32 := work.word7 + upperSigma1 work.word4
    let t1b : UInt32 := t1a + chooseWord work.word4 work.word5 work.word6
    let t1c : UInt32 := t1b + constants.get! roundIndex
    let temp1 : UInt32 := t1c + schedule.get! roundIndex
    let temp2 : UInt32 := upperSigma0 work.word0 + majorityWord work.word0 work.word1 work.word2
    let nextWord0 : UInt32 := temp1 + temp2
    let nextWord4 : UInt32 := work.word3 + temp1
    let nextWork :=
      { word0 := nextWord0,
        word1 := work.word0,
        word2 := work.word1,
        word3 := work.word2,
        word4 := nextWord4,
        word5 := work.word4,
        word6 := work.word5,
        word7 := work.word6 }
    compressRoundLoop constants schedule nextWork (roundIndex + 1) (remaining - 1)
  else
    work

def compressBlock (constants : Array UInt32) (state : DigestState) (padded : Array UInt8) (offset : Nat) : DigestState :=
  let schedule := expandMessageSchedule padded offset
  let mixed := compressRoundLoop constants schedule state 0 64
  let next0 : UInt32 := state.word0 + mixed.word0
  let next1 : UInt32 := state.word1 + mixed.word1
  let next2 : UInt32 := state.word2 + mixed.word2
  let next3 : UInt32 := state.word3 + mixed.word3
  let next4 : UInt32 := state.word4 + mixed.word4
  let next5 : UInt32 := state.word5 + mixed.word5
  let next6 : UInt32 := state.word6 + mixed.word6
  let next7 : UInt32 := state.word7 + mixed.word7
  { word0 := next0,
    word1 := next1,
    word2 := next2,
    word3 := next3,
    word4 := next4,
    word5 := next5,
    word6 := next6,
    word7 := next7 }

def processBlocksLoop (constants : Array UInt32) (state : DigestState) (padded : Array UInt8) (offset : Nat) (remaining : Nat) : DigestState :=
  if remaining > 0 then
    let nextState := compressBlock constants state padded offset
    processBlocksLoop constants nextState padded (offset + 64) (remaining - 1)
  else
    state

def appendBigEndianWord (output : Array UInt8) (word : UInt32) : Array UInt8 :=
  let b0 := output.push ((word >>> 24) &&& 255).toUInt8
  let b1 := b0.push ((word >>> 16) &&& 255).toUInt8
  let b2 := b1.push ((word >>> 8) &&& 255).toUInt8
  b2.push (word &&& 255).toUInt8

def serializeDigestState (state : DigestState) : Array UInt8 :=
  let s0 := appendBigEndianWord Array.empty state.word0
  let s1 := appendBigEndianWord s0 state.word1
  let s2 := appendBigEndianWord s1 state.word2
  let s3 := appendBigEndianWord s2 state.word3
  let s4 := appendBigEndianWord s3 state.word4
  let s5 := appendBigEndianWord s4 state.word5
  let s6 := appendBigEndianWord s5 state.word6
  appendBigEndianWord s6 state.word7

def sha256Bytes (message : Array UInt8) : Array UInt8 :=
  let constants := roundConstants
  let padded := padMessage message
  let blockCount := padded.size >>> 6
  let finalState := processBlocksLoop constants initialDigestState padded 0 blockCount
  serializeDigestState finalState

theorem block_step_positive (offset : Nat) : offset < offset + 64 := by
  omega

theorem choose_idempotent (x : UInt32) (y : UInt32) : chooseWord x y y = y := by
  bv_decide

theorem majority_idempotent (x : UInt32) (y : UInt32) : majorityWord x x y = x := by
  bv_decide

theorem sha256_output_length (message : Array UInt8) : (sha256Bytes message).size = 32 := by
  simp

end VerifiedSha256
