---
name: fate-release-notes
description: Author, maintain, promote, and verify structured Fate release notes under note/releases/ with machine-readable YAML frontmatter, queued note/releases/next/ changelogs, and declarative note/releases/migrations/ specs.
---

# Fate Release Notes

Every Fate release is documented in `note/releases/` so both human developers and coding agents can read what changed, verify upgrade requirements, and inspect breaking behavior without guessing from raw commit logs.

## Directory Layout Contract

```text
note/releases/
  readme.md                    # Release index table + frontmatter schema + workflow guide
  v0.4.2.md                    # Immutable shipped release note (status: released)
  v0.4.4.md                    # Immutable shipped release note (status: released)
  v0.4.6.md                    # Immutable shipped release note (status: released)
  next/
    v0.4.8.md                  # Queued unreleased changelog (status: next)
    v0.4.8.upgrade.md          # Optional symbol-by-symbol migration sheet for large breaks
  migrations/
    to-0.4.8.fate              # Optional declarative codebase migration spec
```

- **Shipped releases (`note/releases/v<X.Y.Z>.md`)**: immutable records once tagged, carrying `status: released` and an exact `YYYY-MM-DD` date. Fate publishes packages at even patch numbers (`0.4.2`, `0.4.4`, `0.4.6`, `0.4.8`).
- **Queued releases (`note/releases/next/v<X.Y.Z>.md`)**: living changelog accumulated on active branches before tagging, carrying `status: next`. Move and promote into `note/releases/v<X.Y.Z>.md` when cutting the release.
- **Large upgrade sheets (`*.upgrade.md`)**: optional companion file listing full symbol renames, signature changes, and manual pre-edit steps when a release has extensive API changes.
- **Declarative migrations (`note/releases/migrations/to-<X.Y.Z>.fate`)**: pure `.fate` migration specs describing renames, typed replacements, manifest edits, and automated rewrite passes.

## Required YAML Frontmatter

```yaml
---
version: "0.4.8"
status: next
date: unreleased
previous: "0.4.6"
breaking: true
targets: [rust, typescript, swift, kotlin, wasm]
migration_required: false
upgrade_command: "fate upgrade"
highlights:
  - "Trait overlap and RFC 2451 orphan coherence enforcement"
  - "Fail-closed IR pass certification and second-kernel proof replay"
  - "Zero-prefix idiomatic Rust, Swift, Kotlin, and TypeScript codegen"
  - "Declarative stage views, automatic signals, and typed color constructors"
---
```

| Key | Type | Contract |
| --- | --- | --- |
| `version` | string | SemVer without leading `v`, quoted (`"0.4.8"`), matching filename `v<version>.md` |
| `status` | enum | `released` inside `note/releases/`, `next` inside `note/releases/next/` |
| `date` | string | Exact `YYYY-MM-DD` for `released`, or `unreleased` / target `YYYY-MM-DD` for `next` |
| `previous` | string | Prior shipped SemVer without leading `v` (or `"none"` for an initial release) |
| `breaking` | boolean | `true` when syntax, types, defaults, CLI flags, ABI, or manifest checks tighten or change |
| `targets` | list | Non-empty list of covered compilation targets (`rust`, `typescript`, `swift`, `kotlin`, `wasm`) |
| `migration_required` | boolean | `true` when existing codebases require edits or a `migrations/to-<X.Y.Z>.fate` pass |
| `upgrade_command` | string | Exact copy-paste CLI command (`"fate upgrade"` or `"fate install <version>"`) |
| `highlights` | list | 3 to 6 concise, factual bullet strings summarizing the highest-impact changes |

## Required Human Section Order

Author sections in this exact order (omit an optional middle section only if empty, never reorder):

1. `# Fate <version>` followed immediately by one concise summary paragraph stating what shipped and why it matters.
2. `## Highlights` (required): grouped thematic `###` subsections with small compiling `.fate` snippets wherever syntax or public APIs changed.
3. `## Performance`: compiler, daemon, cache, build-graph, codegen, and runtime improvements.
4. `## Soundness and Security`: type-checker, ownership, proof-kernel, cryptography, TLS, sandbox, and fail-closed verification improvements.
5. `## Improvements and Fixes`: grouped into `### Language and Compiler`, `### Standard Library and Packages`, and `### CLI and Tooling`.
6. `## Upgrading and Breaking Changes` (required): copy-paste upgrade commands in a fenced `sh` block, concrete behavior/ABI/manifest watch-outs, reference to `note/releases/migrations/to-<X.Y.Z>.fate` when present, and a collapsible `<details>` breaking-change summary whenever `breaking: true`.

## Writing Rules and Release Promotion

- Ground every entry in real commits, diffs, and `deck.fate` versions. Never fabricate issue numbers, PR numbers, or unshipped flags.
- Plain American English, zero hype, zero em-dashes, zero semicolons in prose, and zero local paths or machine names.
- On release day: move `note/releases/next/v<X.Y.Z>.md` to `note/releases/v<X.Y.Z>.md`, update frontmatter to `status: released` and the release `YYYY-MM-DD`, update `note/releases/readme.md`, and sync any user-facing syntax, CLI, or stdlib additions into `note/skills/fate/SKILL.md`.
