+++
area = "architecture"
becomes = "test:source_budget_enforced"
date = "2026-12-25"
evidence = ["CHORE-01", "base:f905edf0a58aa93f50e6d382309a67462c5a1baa"]
id = "DEC-02"
revised_at = "2026-12-25T02:21:59.503076771Z"
scope = ["src/", "tests/cli.rs", "Cargo.toml"]
status = "accepted"
superseded_by = []
supersedes = []
title = "Hard formatted LOC and byte budget enforced in cargo test"

[author]
agent = "agent-2020125"
person = "junovhs"
+++

# DEC-02: Hard formatted LOC and byte budget enforced in cargo test

## Context

Sightline was built as a lean, high-signal alternative to 30k-LOC navigation tools. Both bloat and code-golfed dense walls of text violate the spirit of the tool.

## Decision

Enforce a hard formatted source budget in cargo test: src/**/*.rs must pass cargo fmt --check, stay <= 800 total LOC and <= 28,672 total bytes (28 KiB), and keep every individual file <= 200 LOC and <= 7,500 bytes. Also deny clippy::unwrap_used and clippy::expect_used in src/.

## Why

Pairing a hard byte+LOC ceiling with rustfmt prevents both feature creep and unreadable code-golf compression, forcing clean decomposition into small modules.

## Alternatives rejected

LOC-only cap without formatting or byte checks (rejected: can be gamed with dense whitespace-stripped one-liners); or a soft convention in README only (rejected: drifts silently as features are added).

## Consequences

Every new feature must earn its lines and bytes or simplify existing code. Running cargo test fails immediately if total src/**/*.rs exceeds 800 LOC or 28,672 bytes, if any single file exceeds 200 LOC or 7,500 bytes, or if cargo fmt --check fails.
