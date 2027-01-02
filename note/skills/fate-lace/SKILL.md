---
name: fate-lace
description: Author declarative streaming text (mark layout) and binary (mark bytes) serializers in Fate using the lace DSL instead of hand-rolled string concatenation loops or ad-hoc byte builders. Use whenever building code emitters, document formatters, HTML/SVG/SQL/GLSL/LaTeX/PDF renderers, or binary container writers in Fate.
---

# Fate `lace` Declarative Streaming Serialization

Write every string renderer, code generator, markup formatter, and binary container writer in Fate using declarative `lace <name>` blocks (`mark bytes` for binary). Never hand-write imperative `make-text-sink()` + `write-text(sink, ...)` loops or `parts.push(...)` + `parts.join('\n')` emitters.

## The Symmetric Streaming Law

- **Parsing (`mine` + `mint`):** declare one grammar that compiles to full, chunked streaming, and selective modes.
- **Emitting (`lace`):** declare one template that compiles into BOTH:
  - A zero-copy streaming entry accepting a caller-supplied writer (`into <writer>` lowering to Rust `impl std::fmt::Write` / `std::io::Write`, TypeScript streaming writer, Swift `TextOutputStream`, Kotlin `Appendable`/`OutputStream`).
  - A materializing call (`lace render-doc(doc)` returning `text` or `bytes`) for callers that want an in-memory value.

## Declarative Surface `lace` Syntax

- **Text generator:** `lace <name>` (optional `mark layout` for Wadler-Lindig pretty printing, optional `mark raw` for verbatim raw lines, optional `mark private`).
- **Binary generator:** `lace <name>, mark bytes`.
- **Auto-emission:** bare string literals and interpolated templates (`'<{node.tag}'`, `'{entry.key}={entry.value}'`) emit directly into the active streaming sink with compile-time literal coalescing.
- **Zero-copy delegation:** call child generators with `lace child-name(args)` to write directly into the same active sink and indent state without intermediate string copies. Stream into an explicit writer with `lace child-name(args), into writer`.
- **Control flow inside `lace`:** `walk`, `case`, `fork`/`miss`, `sift`/`case`, `firm`/`flex`/`save`.
- **Layout combinators:** `line` (newline + active indent), `soft` (space or break), `indent` (increase indentation cleanly), `group` (flat-or-break group), `join`, `pad`.
- **Binary primitives (`mark bytes`):** `bytes`, `u8`, `u16-le`, `u16-be`, `u32-le`, `u32-be`, `u64-le`, `u64-be`, `varint`, `span` (nestable length-prefixed blocks with automatic length backpatching), `sink.offset` (exact byte offset for index tables such as PDF `xref` or OpenType directories).

## Canonical Text Example

```fate
load @fate/base/list
  find list

form html-attribute
  link name, like text
  link value, like text

form html-node
  link tag, like text
  link attributes, like list html-attribute
  link body, like text

lace render-html-node
  take node, like html-node

  '<{node.tag}'

  walk node.attributes
    take attribute

    ' {attribute.name}="{attribute.value}"'

  '>'
  indent line
    '{node.body}'
  line
  '</{node.tag}>'
```

## Canonical Binary Example (`mark bytes`)

```fate
load @fate/base/bytes
  find bytes

form gzip-member
  link modified-time, like number
  link compressed-data, like bytes
  link crc32, like number
  link input-size, like number

lace encode-gzip-member, mark bytes
  take member, like gzip-member

  u8 0x1f
  u8 0x8b
  u8 8
  u8 0
  u32-le member.modified-time
  u8 0
  u8 255
  bytes member.compressed-data
  u32-le member.crc32
  u32-le member.input-size
```

## Four Hard Invariants

1. **Zero imperative emitter loops:** never build text output with `parts.push(...)` + `parts.join('\n')` or manual `make-text-sink` + `write-text` boilerplate when `lace <name>` expresses it declaratively.
2. **Zero hardcoded leading indentation:** never write leading spaces inside `lace` string literals (`'  return x'`). Always use `indent` blocks and `line` so nested indentation stays composable.
3. **Zero `\n`-escaped multi-line strings:** emit line breaks with `line` inside `lace` (and compare multi-line golden strings using `role text` blocks or `want snapshot`).
4. **Always round-trip test:** every `lace` serializer paired with a `mine`/`mint` parser must have a `fate test` verifying streaming output and `parse(lace(ast)) == ast`.
