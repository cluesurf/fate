# Fate Agent Skills

Public skill pack for authoring, verifying, proving, formatting, and shipping Fate 4.0+ (`0.4.6`) code across TypeScript, Rust, Swift, Kotlin, and WebAssembly.

## Instant Agent Bootstrap

Pick whichever connection fits the active coding environment. All four expose identical compiler-grounded knowledge and schemas.

### 1. Zero-Login Hosted MCP (`https://fate.surf/call`)

Point any remote-capable MCP client at `https://fate.surf/call` with no local install or API key required to query Fate guides, syntax, `@fate/base` signatures, diagnostics, and package metadata.

```json
{
  "mcpServers": {
    "fate-remote": {
      "url": "https://fate.surf/call"
    }
  }
}
```

### 2. Local Stdio Compiler MCP (`fate serve mcp`)

Install the standalone native `fate` binary (`curl -fsSL https://fate.surf/install.sh | sh`) and wire all 17 workspace-confined compiler, proof, semantic-diff, and differential-porting MCP tools in one command:

```sh
fate serve mcp --setup          # dry-run preview of .mcp.json merge
fate serve mcp --setup --write  # merge fate serve mcp into .mcp.json
```

Pass `--bridge` (`fate serve mcp --bridge`) to route JSON-RPC 2.0 traffic directly through the stateful language-server MCP bridge.

### 3. Resident Workspace Daemon (`fate serve daemon`)

When running parallel agents or tight edit-check loops on the same workspace, keep one incremental in-memory syntax and module graph warm:

```sh
fate serve daemon --port 0 --idle-milliseconds 600000 --maximum-hot-trees 64
fate serve daemon --stdio
```

`fate serve mcp` automatically queries a live workspace daemon when present and falls back cleanly when absent.

### 4. Offline Compiler Guides

Every `fate` binary embeds version-pinned agent guides directly inside the executable:

```sh
fate teach --guide               # compact syntax and CLI quick guide (<= 2,500 bytes)
fate teach --api-reference       # compact @fate/base API quick reference (<= 5,120 bytes)
fate guide traps                 # high-frequency Fate 4.0+ pitfalls checklist
fate teach <topic> --print       # focused slice: traps, syntax, proofs, dsl, stdlib, mcp, cli
fate teach                       # write or update .claude/skills/fate/SKILL.md
```

### Connecting Any Coding Agent

| Agent | How to load this skill pack |
| --- | --- |
| Claude Code | Run `fate teach` (writes `.claude/skills/fate/SKILL.md`) or add `note/skills/` to your project skills, then run `fate serve mcp --setup --write` |
| Codex / OpenCode / Cursor / Windsurf / Antigravity | Point the agent's skill/rules path at `note/skills/fate/SKILL.md` (and sibling `note/skills/fate-*/SKILL.md` as needed) and register `fate serve mcp` or `https://fate.surf/call` |

## Skill Catalog

| Skill | Entry File | Focus |
| --- | --- | --- |
| `fate` | [fate/SKILL.md](./fate/SKILL.md) | All-in-one flagship reference: Fate 4.0+ syntax, `@fate/base` signatures, 51-deck monorepo catalog, ownership, effects, proofs, CLI, 17 MCP tools, references, and verified examples |
| `fate-dsls` | [fate-dsls/SKILL.md](./fate-dsls/SKILL.md) | Canonical syntax for every Fate 4.0+ DSL (`test`/`want`, `mine`/`mint`, `lace`, `hold`/`rule`, `tree`/`fuse`, `view`/`look`, `tool`/`command`, `hook`, `deck.fate`, `base/role.fate`) |
| `fate-grammar` | [fate-grammar/SKILL.md](./fate-grammar/SKILL.md) | Designing, authoring, and verifying declarative single-grammar multi-mode `mine`/`mint` parsers and mills |
| `fate-lace` | [fate-lace/SKILL.md](./fate-lace/SKILL.md) | Declarative streaming text (`mark layout`) and binary (`mark bytes`) serializers with zero intermediate string copies |
| `fate-proofs` | [fate-proofs/SKILL.md](./fate-proofs/SKILL.md) | Build-time contracts (`lead`, `land`, `hold`, `fall`), `rule`/`show` theorems, exact-BigInt certificate replay, and zero-axiom Lean 4 export |
| `fate-pure-code` | [fate-pure-code/SKILL.md](./fate-pure-code/SKILL.md) | Pure `.fate` authoring law, zero inline host code, and minimal audited host syscall wrappers |
| `fate-clean-codegen` | [fate-clean-codegen/SKILL.md](./fate-clean-codegen/SKILL.md) | Clean human-readable Rust, TypeScript, Swift, and Kotlin code generation rules (`G001` through `G010`) |
| `fate-sound-by-construction` | [fate-sound-by-construction/SKILL.md](./fate-sound-by-construction/SKILL.md) | Day-one soundness rigor matrix, frozen micro-kernel boundary, exhaustive AST walks, fail-closed limits, and negative-control tests |
| `fate-api-design` | [fate-api-design/SKILL.md](./fate-api-design/SKILL.md) | Minimal English kebab-case naming, parameter ordering, receiver methods, typed modes, and `mark private` encapsulation |
| `fate-release-notes` | [fate-release-notes/SKILL.md](./fate-release-notes/SKILL.md) | Structured human- and agent-readable release changelogs in `note/releases/`, queued `note/releases/next/`, and declarative `note/releases/migrations/` specs |

## Flagship Supporting Files

- [fate/references/language.md](./fate/references/language.md) covers tree layout, bindings, forms, tasks, `sift`, `draw`, `walk`, generics, ownership, and DSLs.
- [fate/references/errors.md](./fate/references/errors.md) covers `mold`, `halt`, guarded recovery, `result`/`draw`, uncatchable stops, and diagnostic repair.
- [fate/references/traps.md](./fate/references/traps.md) pairs common agent mistakes with verified Fate 4.0+ replacements.
- [fate/references/packages.md](./fate/references/packages.md) documents all 51 `@fate/*` decks, `deck.fate`, `base/role.fate`, `lock.fate`, and host wrapping.
- [fate/examples/](./fate/examples/) contains six `fate check` and `fate format --check` verified programs (`hello.fate`, `collections.fate`, `errors-and-effects.fate`, `proofs.fate`, `parser-and-lace.fate`, `cli.fate`).
