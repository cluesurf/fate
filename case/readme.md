# Showcases

Complete reference applications, verification kernels, systems tools, and graphics engines written in pure Fate 4.0+. Each project compiles across Fate backends with zero inline host escapes.

## Core applications and services

| Showcase | Domain | Highlights |
| --- | --- | --- |
| [`effects-service`](./effects-service) | Typed HTTP, storage, and clock service | Declares narrow `need` effects and swaps `host` for `memory-fs`, `fixed-clock`, and `loopback-http` in 3 lines with zero mocks |
| [`repo-audit`](./repo-audit) | Capability-checked codebase auditor | Read-only `source-reader` capability mask, refinement bounds, `lace` Markdown and JSON reports |
| [`seek`](./seek) | Command-line file search | Declarative CLI schema (`hook`, `slot`, `take`), regular expressions, proven bounds, native Rust build |
| [`dispatch`](./dispatch) | Multi-module HTTP/1.1 and JSON service | Logistics work-order routing and pure-Fate serialization |
| [`note`](./note) | Full-stack web and native task app | Shared typed domain model, server-rendered views, `look` stylesheets, build-time safety laws |
| [`flux`](./flux) | Cellular automata simulation | Verified grid bounds, population conservation laws, terminal and web UI |
| [`code`](./code) | Embedded grammar and notation notebook | `math()`, `note`, `glob()`, `pattern()`, `schedule()`, `query()`, and `tree`/`fuse` generation |
| [`play`](./play) | Offline interactive playground | Single-file zero-network HTML playground for Fate 4.0+ syntax, effects, refinements, and `lace` |

## Verification, systems, and kernels

| Showcase | Domain | Highlights |
| --- | --- | --- |
| [`micro-kernel`](./micro-kernel) | Dependent proof kernel | Zero-axiom `W`-type eliminator, function extensionality, length-indexed vectors via fording |
| [`verified-eval`](./verified-eval) | Spec-and-proof ownership split | Separates human-owned specs and laws from agent-editable proofs under `fate prove` |
| [`coreutils`](./coreutils) | POSIX streaming utilities | Streaming `wc`, adaptive MSD radix sort, and `grep`-style scanning with zero per-line allocations |
| [`arena`](./arena) | Bump allocator and arithmetic kernel | Fixed-capacity arena collections and exact checked/saturating fixed-width integer math |

## Graphics and simulation engines

| Showcase | Domain | Highlights |
| --- | --- | --- |
| [`shasta`](./shasta) | Multiscale voxel terrain | Zero-triangle multiscale Mount Shasta voxel world on `@fate/graphics/3d/voxel` |
| [`ocean`](./ocean) | Physical ocean simulator | 2-cascade JONSWAP 2D IFFT raymarcher with volumetric clouds and lossless PNG output |
| [`ocean-machine`](./ocean-machine) | Direct machine and GPU renderer | Native ARM64 Mach-O, x86-64 ELF64, SIMD, and 4-target GPU shaders via `@fate/machine` |
| [`render3d`](./render3d) | Physically based path tracer | Multi-bounce Monte Carlo 3D path tracer with pure-Fate PNG output |
| [`oak-study`](./oak-study) | Macro-to-micrometer botanical study | Zero-triangle Coast Live Oak multiscale geometry study |
| [`oak-woodland`](./oak-woodland) | Foothill woodland scene | Region-agnostic zero-triangle voxel woodland scene |
| [`woodland-study`](./woodland-study) | Multi-bounce woodland path tracer | Real-data multi-bounce path-traced zero-triangle oak woodland study |

## Benchmarks

| Showcase | Domain | Highlights |
| --- | --- | --- |
| [`agent-bench`](./agent-bench) | Cold-prompt LLM reliability suite | Measures writing, repairing, and proving Fate code against controlled baselines |
| [`token-bench`](./token-bench) | BPE token efficiency suite | Compares exact token counts across programming languages on 15 tasks |

## Idioms demonstrated

- Narrow capability masks (`need`, `wear`, `narrow-capabilities`) with deterministic `memory-fs`, `fixed-clock`, and `loopback-http` host swapping (`effects-service`, `repo-audit`)
- Declarative CLI schemas with `hook`, `slot`, and `take` (`seek`, `flux`, `code`, `repo-audit`)
- Build-time `lead`, `land`, `fall`, `hold`, and `rule` verification checked by `fate prove` (`micro-kernel`, `verified-eval`, `note`, `flux`, `repo-audit`)
- Declarative `lace` text and binary emitters with zero hand-rolled string concatenation (`repo-audit`, `ocean`, `render3d`)
- Compile-time templates (`tree`, `fuse`) and embedded grammar literals (`code`, `note`, `seek`)

## Common commands

From inside any showcase directory (for example `case/effects-service`, `case/repo-audit`, or `case/seek`):

```sh
fate check code/<entry>.fate
fate format --check
fate test
fate prove
fate run
fate build --emit rust --compile
```
