# Strange Systems Sightline

**Zero-index codebase navigation for AI coding agents.**

Sightline is a ~700-LOC Rust CLI built on [`omni-ast`](https://github.com/junovhs/omni-ast). It reads live from disk in milliseconds — no background daemon, no stale `.index` cache, no mandatory wrapper ladder. It pairs directly with ordinary `rg` and whole-file reads.

## Commands

```bash
# 1. Macro topology, gravity wells (>=800 LOC), spine files (import fan-in),
#    inline INVARIANT/CRITICAL/SAFETY comments, and recent git churn
sightline map [root] [--days 7] [--top 12]

# 2. Cross-runtime seams: Tauri commands <-> invoke, events emit <-> listen,
#    C FFI exports, WGSL @compute kernels, and postMessage sites
sightline seams [root]

# 3. Batched live AST jump tables (section banners + types + functions + docs)
sightline outline <file1> [file2 ...] [--all] [--root <dir>]

# 4. Batched, disambiguated live source reads (file, file:symbol, file:Scope::symbol, file:L1-L2)
sightline read <target1> [target2 ...] [--force] [--root <dir>]

# 5. Live forward imports and reverse importers for a file
sightline deps <file> [--root <dir>]
```

## Design rules

- **Always live, never stale:** Every command reads the working tree directly.
- **No silent ambiguity:** `sightline read file:new` lists every matching `Scope::new` with line spans instead of silently returning the first match.
- **Mega-file guard:** `sightline read` refuses to dump files >300 lines whole unless you pass `--force`, nudging toward `outline` + exact spans.
- **Invariants live in code:** Tag load-bearing constraints inline with `INVARIANT:`, `CRITICAL:`, or `SAFETY:` and `sightline map` surfaces them automatically.
- **Hard lean budget (DEC-02):** `cargo test` enforces `cargo fmt --check`, `<= 800` total LOC / `<= 28 KiB` total bytes across `src/**/*.rs`, and `<= 200` LOC / `<= 7.5 KiB` per file.

## Install

```bash
cargo install --git https://github.com/junovhs/sightline
```

Or from a local checkout:

```bash
cargo install --path .
```

## License

MIT
