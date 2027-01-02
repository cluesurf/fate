# First-Party Applications (`tool/`)

First-party command-line tools, developer utilities, and showcase applications written in pure Fate 4.0+ and maintained inside the compiler repository.

Every application in `tool/` serves two purposes at once:

1. **Continuous compiler dogfooding:** Every release and soundness gate checks these real-world programs across parsing, formatting, type checking, proof verification, and multi-target native code generation.
2. **Everyday drop-in utilities:** Standalone native binaries built directly from readable, proof-checked `.fate` source with declarative `hook`/`slot`/`take` CLIs, `mine`/`mint` parsers, `lace` renderers, and explicit capability masks.

## Directory Convention

Each application lives in its own kebab-case folder under `tool/` with only `deck.fate` and `readme.md` at its root, source under `code/`, and tests under `test/`:

```text
tool/
├── readme.md
└── <app>/
    ├── deck.fate
    ├── readme.md
    ├── code/
    │   └── main.fate
    └── test/
        └── base.fate
```

Build or run any application from the repository root:

```sh
fate run tool/<app>/code/main.fate -- --help
fate test tool/<app>/test
fate build tool/<app>/code/main.fate --target rust --output tmp/<app>
```

## What Belongs in `tool/` vs `deck/`

- **Reusable functionality stays in `deck/`:** Parsers, codecs, hashing, diffing, SQL drivers, JSON/TOML/CSV handling, and filesystem utilities belong as clean `@fate/*` library decks (`@fate/base`, `@fate/grammar`, `@fate/security`, `@fate/database`), not standalone clones of POSIX coreutils (`wc`, `sort`, `sed`, `cat`).
- **Real flagship applications live in `tool/`:** Standalone end-user and developer applications written in pure Fate that exercise `@fate/display`, `@fate/graphics`, `@fate/sound`, `@fate/network`, and formal verification together as real products (for example an interactive terminal, a proof and diagnostic workbench, a local agent dashboard, or a native desktop studio).

| Example Flagship Direction | What It Exercises in Fate |
| --- | --- |
| `tool/make` | Unified local-first creation hub and developer helm (alternate name `work`) modeled on `@base/base`'s Cask shell: Terminal, Editor, Browser, Inspector, Music, and Agents |
| `tool/terminal` | `@fate/display` declarative `view` + `host stage`, VT parsing via `mine`/`mint`, GPU text rendering, low-latency PTY I/O |
| `tool/workbench` | Local GUI/TUI inspector for `fate prove`, Lean 4 proof trees, live capability audits, and `fate serve daemon` graphs |
| `tool/studio` | Native macOS/Linux/Web canvas and 3D scene host exercising `@fate/graphics` + `@fate/display` `flow` timelines |

Applications are added here only when they stand on their own as genuine, useful software rather than thin wrappers around a library function.

## Quality Bar for Every `tool/` Application

- **100% pure Fate:** Zero inline host language code (`check-no-inline-host.mjs` clean).
- **Explicit capabilities:** Every filesystem, network, process, or clock effect declared via `need <mask>` and tested deterministically with `@fate/base/capability/*`.
- **Clean multi-target builds:** Passes `fate format --check`, `fate lint --strict`, `fate check`, `fate prove`, and `fate test` before merging.
- **No silent fallbacks:** Every error modeled with typed `mold` forms and documented in `tool/<app>/readme.md`.
