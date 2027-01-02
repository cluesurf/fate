# Make (`tool/make`)

Unified local-first creation hub and developer helm written in pure Fate 4.0+ (alternate recorded name: `work`), modeled directly after the single-binary Cask desktop architecture of `deck/base`.

`make` brings every core creation surface into one calm, local-first native shell that can launch directly onto any single module or run as a unified workspace:

| Module | Route | Purpose |
| --- | --- | --- |
| **Terminal** | `/terminal` | Command blocks (OSC 133), per-leaf history, local and remote host sessions, and sanitized error replays |
| **Editor** | `/editor` | Workspace buffers, incremental CST, live proof-state gutter, and multi-target Rust/TS/Swift/Kotlin emit preview |
| **Browser** | `/browser` | Integrated dev preview with 1296px / 804px / 390px responsive viewports, light/dark toggle, and live Inspector bridge |
| **Inspector** | `/inspector` | Compile-time App Manifest graph, `@fate/*` library-contributed inspectors, OTLP trace waterfalls, and host telemetry |
| **Music** | `/music` | Planned `@fate/sound` composition, rhythm, and MIDI studio surface |
| **Agents** | `/agents` | Planned autonomous worker helm, policy-gated MCP contracts, and live verification pipelines |

## Layout

```text
tool/make/
├── deck.fate          # Package manifest (`@fate/make`, boot `./code/cask`)
├── readme.md          # Documentation and commands
├── code/
│   ├── cask.fate      # Single-binary native desktop Cask entry point
│   ├── main.fate      # CLI and headless verification entry point
│   ├── render.fate    # Declarative `lace` HTML/SVG/JSON route renderer
│   ├── scope.fate     # Fail-closed capability allowlist
│   ├── state.fate     # Pure-Fate workspace, terminal, editor, browser, inspector state
│   ├── style.fate     # ClueSurf 2-column zinc + violet light/dark stylesheet
│   └── util.fate      # HTML escaping, URL parsing, and Cask 3-part reply helpers
└── test/
    └── base.fate      # End-to-end pure-Fate route and interaction tests
```

## Commands

Run from `/Users/lancepollard/base/crew/cluesurf/deck/fate/deck/fate`:

```sh
fate check tool/make/code/main.fate
fate check tool/make/code/cask.fate
fate test tool/make/test
fate run tool/make/code/main.fate -- --module inspector --json
fate run tool/make/code/main.fate -- --module terminal
```

## Capabilities (`code/scope.fate`)

- Read access strictly scoped to `$bundle/**`, `$data/**`, and `$workspace/**`.
- Write access strictly scoped to `$data/**` and `$workspace/**`.
- Remote production connections default to read-only until explicit capability grants are enabled.
