# `@fate/state`

Universal, UI-independent reversible state management in 100% pure Fate 4.0+.

Built around a single mathematical abstraction — **`change`** (`apply`, `invert`, `compose`) — so text editors (`@fate/text`), CAD/geometry (`@fate/geometry`), raster/vector studios (`@fate/image`, `@fate/illustration`), audio/video timelines (`@fate/audio`, `@fate/video`), spreadsheets, database clients, and autonomous agents all share one headless foundation:

- `code/change.fate`: Generic `change-algebra<s, c>` (`apply`, `invert`, `compose`) + reversible `change-record<c>`.
- `code/history.fate`: Branching revision tree (`history-tree<s, c>`) with `undo`, `redo`, `branch`, `jump` (time travel to any revision ID), `rewind`, `reset`, named `bookmark`s, and exact saved-revision `is-dirty`.
- `code/transaction.fate`: Atomic Unit-of-Work `transaction-scope<s, c>` with `begin`, `stage`, `preview`, `savepoint`, `rollback-to-savepoint`, `commit` (1 atomic history revision), and full `rollback`.
- `code/journal.fate`: Append-only chronological audit journal (`actor`, `timestamp-ms`, `label`, `change`) + deterministic `replay-journal`.
- `code/command.fate`: Macro recorder & playback (`record-start`, `record-step`, `record-stop`, `replay-macro`, `repeat-last`).
- `code/watch.fate`: Headless `state-container<s, c>` combining live state, branching history, journal, and observer notifications.
- `code/base.fate`: Public barrel.
