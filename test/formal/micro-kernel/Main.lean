import MicroKernel.BeamWire

open MicroKernel.BeamWire

private def splitChar (s : String) (sep : Char) : List String :=
  s.splitOn (String.singleton sep)

private def parseBatchSeals (sealsStr : String) : List (String × String) :=
  let clean := sealsStr.trimAscii.toString
  if clean.isEmpty then []
  else (splitChar clean ',').filterMap fun entry =>
    match splitChar entry.trimAscii.toString '=' with
    | [modPath, dig] =>
        let mp := modPath.trimAscii.toString
        let dg := dig.trimAscii.toString.toLower
        if mp.isEmpty then none else some (mp, dg)
    | _ => none

private def runBatchLine (basePolicy : WirePolicy) (line : String) : String :=
  let trimmed := line.trimAscii.toString
  let parts := splitChar trimmed '|'
  let (casePolicy, hexPayload) :=
    match parts with
    | [stepStr, pureStr, allowedStr, lockStr, hexStr] =>
        let stepLimit := match stepStr.trimAscii.toString.toNat? with
          | some n => n
          | none => basePolicy.stepLimit
        let enforcePure := pureStr.trimAscii.toString != "0"
        let allowed :=
          if allowedStr.trimAscii.toString.isEmpty then []
          else (splitChar allowedStr ',').filterMap fun s =>
            let clean := s.trimAscii.toString
            if clean.isEmpty then none else some clean
        let lockClean := lockStr.trimAscii.toString.toLower
        let lockDig := if lockClean.isEmpty then basePolicy.expectedLockDigest else lockClean
        ({ basePolicy with
            stepLimit := stepLimit
            enforcePureConstructive := enforcePure
            allowedAxioms := allowed
            expectedLockDigest := lockDig }, hexStr.trimAscii.toString)
    | [stepStr, pureStr, allowedStr, lockStr, sealsStr, hexStr] =>
        let stepLimit := match stepStr.trimAscii.toString.toNat? with
          | some n => n
          | none => basePolicy.stepLimit
        let enforcePure := pureStr.trimAscii.toString != "0"
        let allowed :=
          if allowedStr.trimAscii.toString.isEmpty then []
          else (splitChar allowedStr ',').filterMap fun s =>
            let clean := s.trimAscii.toString
            if clean.isEmpty then none else some clean
        let lockClean := lockStr.trimAscii.toString.toLower
        let lockDig := if lockClean.isEmpty then basePolicy.expectedLockDigest else lockClean
        ({ basePolicy with
            stepLimit := stepLimit
            enforcePureConstructive := enforcePure
            allowedAxioms := allowed
            expectedLockDigest := lockDig
            expectedImportSeals := parseBatchSeals sealsStr }, hexStr.trimAscii.toString)
    | _ => (basePolicy, trimmed)
  match fromHex hexPayload with
  | .ok bytes => (verifyProofBeam bytes casePolicy).toJson
  | .error code =>
      "{\"ok\":false,\"axioms\":[],\"open_claims\":[],\"oracles\":[],\"import_seals\":[],\"verified_count\":0,\"error_code\":\"" ++
      code ++ "\",\"error_message\":\"Invalid hex input\"}"

private def readAllStdin : IO ByteArray := do
  let stdin ← IO.getStdin
  let mut out := ByteArray.empty
  repeat do
    let chunk ← stdin.read 65536
    if chunk.isEmpty then break
    out := out ++ chunk
  pure out

def main (args : List String) : IO UInt32 := do
  let mut policy : WirePolicy := {}
  let mut format := "json"
  let mut useStdin := false
  let mut useStdinHex := false
  let mut useBatchCases := false
  let mut batchFilePath : Option String := none
  let mut inputPath : Option String := none

  let mut rest := args
  while !rest.isEmpty do
    match rest with
    | "--stdin" :: tl =>
        useStdin := true; rest := tl
    | "--stdin-hex" :: tl =>
        useStdinHex := true; rest := tl
    | "--batch-cases" :: tl =>
        useBatchCases := true; rest := tl
    | "--batch-file" :: path :: tl =>
        batchFilePath := some path; rest := tl
    | "--allow-all-axioms" :: tl =>
        policy := { policy with enforcePureConstructive := false }; rest := tl
    | "--expected-lock-hash" :: v :: tl =>
        let normalized := v.trimAscii.toString.toLower
        if normalized.length != 64 then
          IO.eprintln "invalid value for --expected-lock-hash"
          return 2
        match fromHex normalized with
        | .error _ =>
            IO.eprintln "invalid value for --expected-lock-hash"
            return 2
        | .ok _ =>
            policy := { policy with expectedLockDigest := normalized }; rest := tl
    | "--lock-file" :: path :: tl =>
        let bytes ← IO.FS.readBinFile path
        policy := { policy with expectedLockDigest := toHex (sha256 bytes) }; rest := tl
    | "--expected-import-seal" :: entry :: tl =>
        match splitChar entry '=' with
        | [modPath, dig] =>
            let norm := dig.trimAscii.toString.toLower
            if modPath.isEmpty || norm.length != 64 then
              IO.eprintln "invalid value for --expected-import-seal"
              return 2
            policy := { policy with expectedImportSeals := policy.expectedImportSeals ++ [(modPath, norm)] }
            rest := tl
        | _ =>
            IO.eprintln "invalid value for --expected-import-seal"
            return 2
    | "--allow-axiom" :: ax :: tl =>
        policy := { policy with allowedAxioms := policy.allowedAxioms ++ [ax] }; rest := tl
    | "--step-limit" :: v :: tl =>
        match v.toNat? with
        | some n => policy := { policy with stepLimit := n }; rest := tl
        | none =>
            IO.eprintln "invalid value for --step-limit"
            return 2
    | "--format" :: v :: tl =>
        format := v; rest := tl
    | other :: tl =>
        if !other.startsWith "--" && inputPath.isNone then
          inputPath := some other; rest := tl
        else
          IO.eprintln s!"unknown argument: {other}"
          return 2
    | [] => break

  if let some batchPath := batchFilePath then
    let content ← IO.FS.readFile batchPath
    for line in content.splitOn "\n" do
      let trimmed := line.trimAscii.toString
      if !trimmed.isEmpty then
        IO.println (runBatchLine policy trimmed)
    return 0

  if useBatchCases then
    let stdin ← IO.getStdin
    repeat do
      let line ← stdin.getLine
      if line.isEmpty then break
      let trimmed := line.trimAscii.toString
      if !trimmed.isEmpty then
        IO.println (runBatchLine policy trimmed)
    return 0

  let rawBytes : ByteArray ←
    if useStdinHex then
      let raw ← readAllStdin
      match String.fromUTF8? raw with
      | none =>
          IO.println "{\"ok\":false,\"axioms\":[],\"open_claims\":[],\"oracles\":[],\"import_seals\":[],\"verified_count\":0,\"error_code\":\"invalid-utf8\",\"error_message\":\"Invalid hex input\"}"
          return 1
      | some hexText =>
          match fromHex hexText with
          | .ok b => pure b
          | .error code =>
              IO.println ("{\"ok\":false,\"axioms\":[],\"open_claims\":[],\"oracles\":[],\"import_seals\":[],\"verified_count\":0,\"error_code\":\"" ++ code ++ "\",\"error_message\":\"Invalid hex input\"}")
              return 1
    else if useStdin then
      readAllStdin
    else if let some path := inputPath then
      IO.FS.readBinFile path
    else
      IO.eprintln "usage: fate-verify-lean [--stdin | --stdin-hex | --batch-cases | <file>] [--expected-lock-hash <hex>] [--lock-file <path>] [--expected-import-seal <module=hex>] [--allow-axiom <name>] [--allow-all-axioms] [--step-limit <n>] [--format json|text]"
      return 2

  let manifest := verifyProofBeam rawBytes policy
  if format == "text" then
    IO.print manifest.toText
  else
    IO.println manifest.toJson
  return (if manifest.ok then 0 else 1)
