+++
area = "architecture"
becomes = "history"
date = "2026-12-25"
evidence = ["CHORE-01", "base:f905edf0a58aa93f50e6d382309a67462c5a1baa"]
id = "DEC-01"
revised_at = "2026-12-25T02:21:59.415367645Z"
scope = ["Cargo.toml", "src/"]
status = "accepted"
superseded_by = []
supersedes = []
title = "omni-ast is read-only by default; no offloading code to dodge Sightline's budget"

[author]
agent = "agent-2020125"
person = "junovhs"
+++

# DEC-01: omni-ast is read-only by default; no offloading code to dodge Sightline's budget

## Context

Sightline depends on ../omni-ast for multi-language AST extraction while keeping its own codebase strictly lean under an 800-LOC / 28-KiB cap. Pushing logic into omni-ast would silently bypass that constraint.

## Decision

Edits to ../omni-ast are denied by default. Only if completely blocked may an agent make a case to the user for a small, desperate addition to omni-ast, with at most ~2 user-authorized exceptions total.

## Why

Keeping Sightline lean is a core design goal. Offloading features into omni-ast would be a cheat that defeats the size discipline; omni-ast already provides the extraction primitives Sightline needs.

## Alternatives rejected

Allow free edits to omni-ast whenever a feature needs extra extraction (rejected: cheats the Sightline size cap and blurs crate boundaries); or fork/vendor omni-ast inside Sightline (rejected: duplicates maintenance and breaks the lean budget).

## Consequences

All new Sightline capabilities must compose existing omni-ast primitives or stay within Sightline's own 800-LOC / 28-KiB budget. If truly blocked on omni-ast, the agent must stop and present a tight justification to the user (at most ~2 exceptions ever).
