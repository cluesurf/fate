# Fate Release Notes

This directory holds the canonical changelog for Fate releases in a format designed for both human readers and automated coding agents.

## Next Release

| Version | Status | Breaking | Migration | Notes |
| --- | --- | --- | --- | --- |
| `0.4.8` | `next` | yes | no | [next/v0.4.8.md](./next/v0.4.8.md) |

## Shipped Releases

| Version | Date | Breaking | Migration | Notes |
| --- | --- | --- | --- | --- |
| `0.4.6` | `2027-01-01` | no | no | [v0.4.6.md](./v0.4.6.md) |
| `0.4.4` | `2026-12-26` | yes | yes | [v0.4.4.md](./v0.4.4.md) |
| `0.4.2` | `2026-12-25` | no | no | [v0.4.2.md](./v0.4.2.md) |

## Directory Structure

```text
note/releases/
  readme.md                    # Release index and machine-readable schema
  v<X.Y.Z>.md                  # Immutable shipped release note (status: released)
  v<X.Y.Z>.upgrade.md          # Optional full symbol migration sheet for shipped release
  next/
    v<X.Y.Z>.md                # Queued unreleased changelog (status: next)
    v<X.Y.Z>.upgrade.md        # Optional full symbol migration sheet for next release
  migrations/
    to-<X.Y.Z>.fate            # Declarative codebase migration spec for fate refactor
```

- Shipped releases live at the top level as `v<X.Y.Z>.md` and are immutable once tagged.
- Queued changes accumulate inside `note/releases/next/v<X.Y.Z>.md` until release day, when the file moves up to `note/releases/v<X.Y.Z>.md` with `status: released` and the final ISO date.
- Releases with large symbol renames or signature changes may include a companion `v<X.Y.Z>.upgrade.md` migration sheet alongside the release note.
- Declarative `.fate` codebase migration specifications live in `note/releases/migrations/to-<X.Y.Z>.fate` for automated rewrites via `fate refactor`.

## Frontmatter Schema for Agents and Tooling

Every release note file begins with strict YAML frontmatter so parsers, CLI tools, and coding agents can inspect version metadata without scraping prose:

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
  - "Concise highlight phrase one"
  - "Concise highlight phrase two"
  - "Concise highlight phrase three"
---
```

| Key | Type | Meaning |
| --- | --- | --- |
| `version` | string | SemVer version without leading `v`, matching filename `v<version>.md` |
| `status` | enum | `released` in `note/releases/` or `next` in `note/releases/next/` |
| `date` | string | `YYYY-MM-DD` for shipped releases, or `unreleased` / target `YYYY-MM-DD` for queued releases |
| `previous` | string | Preceding shipped SemVer version (or `"none"` for an initial release) |
| `breaking` | boolean | `true` if syntax, type rules, defaults, ABI, or CLI flags tighten or change |
| `targets` | list | Compilation targets covered by the release (`rust`, `typescript`, `swift`, `kotlin`, `wasm`) |
| `migration_required` | boolean | `true` when existing projects need source edits or a `migrations/to-<X.Y.Z>.fate` pass |
| `upgrade_command` | string | Copy-paste CLI command to move to this version |
| `highlights` | list | 3 to 6 short factual phrases summarizing the primary changes |

## Standard Section Order

Every release note follows the same top-level section order:

1. `# Fate <version>` with a single summary paragraph
2. `## Highlights`
3. `## Performance`
4. `## Soundness and Security`
5. `## Improvements and Fixes` (`### Language and Compiler`, `### Standard Library and Packages`, `### CLI and Tooling`)
6. `## Upgrading and Breaking Changes`
