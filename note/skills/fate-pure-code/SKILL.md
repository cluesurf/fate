---
name: fate-pure-code
description: Write 100% pure Fate across application, library, and compiler modules while enforcing the Minimal Host Wrapper Law on native shims. Bans inline host language blocks in .fate files, bans platform-agnostic algorithms inside native runtime shims, and bans hand-rolled cryptography. Use whenever writing, reviewing, or refactoring .fate code or host bindings.
---

# Pure Fate and Minimal Host Wrappers

Write 100% pure `.fate` code across applications, libraries, build tasks, parsers, serializers, and standard library algorithms. Never embed inline host language code (`role typescript`, `role javascript`, `role rust`, `role swift`, `role kotlin`, or `case node` / `case rust` / `case swift` / `case kotlin`) inside application or library modules, never push portable algorithms into native runtime shims, and never hand-roll cryptographic primitives.

## The Hard Boundary

Host code belongs in strictly two places and nowhere else:

1. **Single-expression compiler intrinsics** where no lower Fate primitive exists (strictly one expression, zero loops, zero IIFEs, zero multi-statement logic).
2. **Minimal 1-to-1 platform syscall and audited library wrappers** (`bind <alias>, name '<spec>'` backed by thin target shims) that delegate directly to irreducible OS/runtime syscalls or audited cryptography/TLS libraries with zero portable algorithms inside.

## The Three-Question Litmus Test for Host Wrappers

Before placing a single line in any native target wrapper (`runtime/*.{ts,rs,swift,kt}`):

1. **Can this be written once in pure `.fate` over existing `@fate/base` primitives?**
   If yes, it is forbidden in host shims. Never duplicate portable logic across `node`, `browser`, `cloudflare`, `rust`, `swift`, and `kotlin`. Keep these strictly in pure `.fate`:
   - Hex, base64, color conversions, byte builders (`@fate/base/bytes`, `@fate/base/byte-builder`, `@fate/base/wire`)
   - Exact decimal formatting, integer math (`gcd`/`lcm`/`power`), scalar SIMD and math kernels over thin typed-array reads/writes
   - Log formatting, error cause-chain traversal, UTF-8/Unicode rune counting (`@fate/base/text/unicode`)
   - Parsers and serializers (JSON, HTTP, TOML, CSV, URLs, globs, binary containers via `mine`/`mint` and `lace`)
   - Retry loops, redirect loops, work queues, debounce loops, directory tree walks, and in-memory registries

2. **Is this cryptographic or security-sensitive code?**
   Never hand-roll cryptographic math or certificate verification in any host language (no custom MD5, SHA, HMAC, PBKDF2, HKDF, Scrypt, AES, ChaCha, variable-time elliptic-curve math, or DN-string-only X.509 checks). Wrap audited platform libraries exclusively:
   - **Node and Cloudflare:** `node:crypto` or Web Crypto `crypto.subtle`
   - **Browser:** Web Crypto `crypto.subtle` (fail closed explicitly when a synchronous primitive is unsupported)
   - **Rust:** audited `ring` or RustCrypto crates (`aes-gcm`, `chacha20poly1305`, `sha2`, `hmac`, `hkdf`, `pbkdf2`, `ed25519-dalek`, `x25519-dalek`, `subtle`, `zeroize`)
   - **Swift:** Apple `CryptoKit`, `CommonCrypto`, `Security`, `Darwin.timingsafe_bcmp`
   - **Kotlin / JVM:** `javax.crypto` (`Cipher`, `Mac`, `SecretKeyFactory`, `KeyAgreement`) and `java.security` (`MessageDigest.isEqual`, `Signature`, `CertificateFactory`)

3. **Is this shim duplicated across JS environments?**
   Never copy identical `.ts` wrappers across `browser`, `node`, and `cloudflare`. Move portable logic to `.fate` or share one thin wrapper through `{platform}` fallback chains.

## Common Pure-Fate Replacements

| Avoid in host code | Write in pure Fate instead |
| --- | --- |
| Manual sorting, median, scheduling loops | Pure `.fate` `task` over `@fate/base/list` |
| Hex, base64, byte concatenation, wire framing | `@fate/base/bytes`, `@fate/base/byte-builder`, `@fate/base/wire` |
| Custom JSON, CSV, TOML, HTTP, or binary parsers | Declarative `mine`/`mint` grammar + `lace` writer |
| Recursive filesystem walks or glob matching | Thin `@fate/base/file` + pure `.fate` traversal and `glob(...)` |
| Hand-rolled crypto or constant-time compare | `@fate/base/cryptography/*` (`digest`, `hmac`, `derive`, `cipher`, `signature`, `random`) |

## Verification Commands

```sh
fate lint --fix <files>                    # catches L068 (algorithmic bind) and L069 (manual parser)
fate audit --capabilities --unsafe --json  # audits all native capability and unsafe boundaries
fate check --sandbox pure <file>           # verifies a pure module uses zero ambient host bindings
```
