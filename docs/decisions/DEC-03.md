+++
area = "cli"
becomes = "test:read_only_and_stateless"
date = "2026-12-25"
evidence = ["CHORE-01", "base:f905edf0a58aa93f50e6d382309a67462c5a1baa"]
id = "DEC-03"
revised_at = "2026-12-25T02:21:59.58021341Z"
scope = ["src/walk.rs", "src/map.rs", "src/seams.rs", "src/outline.rs", "src/read.rs"]
status = "accepted"
superseded_by = []
supersedes = []
title = "Zero-index stateless CLI — never pollute target repos or require a daemon"

[author]
agent = "agent-2020125"
person = "junovhs"
+++

# DEC-03: Zero-index stateless CLI — never pollute target repos or require a daemon

## Context

Prior experience with indexed navigation tools showed that index staleness across worktrees and dirty edits destroys agent trust, while background servers add serialization contention.

## Decision

Sightline is a strictly stateless, zero-index CLI. It must never write index/cache/config files into target repositories, never mutate target working trees, never require a background daemon, and never mandate a wrapper ladder over ordinary grep or read_file.

## Why

Parsing ~60k LOC live takes <200ms in Rust; eliminating the index removes an entire class of staleness and trust bugs while keeping Sightline composable with standard tools.

## Alternatives rejected

Maintain a .sightline/ disk index for faster queries (rejected: creates worktree freshness bugs, repo pollution, and stale reads); or run Sightline as a persistent MCP daemon (rejected: adds contention and startup/lifecycle failure modes).

## Consequences

Every command parses live from disk, keeping output 100% consistent with uncommitted edits. Parallel agents can invoke Sightline concurrently with zero lock contention or target-repo side effects.
