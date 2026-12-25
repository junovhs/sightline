+++
area = "cli"
becomes = "test:guardrails_and_disambiguation"
date = "2026-12-25"
evidence = ["CHORE-01", "base:f905edf0a58aa93f50e6d382309a67462c5a1baa"]
id = "DEC-04"
revised_at = "2026-12-25T02:21:59.655491674Z"
scope = ["src/outline.rs", "src/read.rs", "src/main.rs", "src/walk.rs"]
status = "accepted"
superseded_by = []
supersedes = []
title = "Explicit uncertainty, context-soup guardrails, and panic-free CLI hygiene"

[author]
agent = "agent-2020125"
person = "junovhs"
+++

# DEC-04: Explicit uncertainty, context-soup guardrails, and panic-free CLI hygiene

## Context

AI coding agents lose accuracy when fed context soup (hundreds of nested closures or 8k-line dumps) or misled by silent disambiguation guesses, and real-world repos contain messy files and piped shell commands.

## Decision

Bake explicit uncertainty and context-soup guardrails into outline, read, and CLI I/O: disambiguate colliding symbols explicitly, guard >300-line whole reads, suppress nested closures by default, auto-expand private-heavy mega-files, and never panic on BrokenPipe or messy repo inputs.

## Why

Every guardrail directly eliminates a high-friction failure mode that causes wasted agent turns or wrong edits.

## Alternatives rejected

Silently return the first matching symbol on ambiguity (rejected: caused wrong-body edits in earlier tools); or dump files whole regardless of length and emit all nested closures by default (rejected: creates context soup).

## Consequences

read lists all matching Scope::name candidates with line spans on ambiguity and blocks unguarded >300-line dumps unless --force is passed. outline suppresses functions nested inside another function's span by default and auto-expands private top-level symbols on >200-LOC files with <=3 public items. CLI handles BrokenPipe cleanly and never panics on binary files, broken symlinks, syntax errors, or non-git directories.
