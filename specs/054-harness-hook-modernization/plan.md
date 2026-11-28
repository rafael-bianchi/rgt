# Implementation Plan: Harness & Hook Modernization

**Branch**: `feat/harness-hook-modernization` | **Date**: 2026-11-27 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/054-harness-hook-modernization/spec.md`

## Summary

Modernize 9 of RGT's 13 AI coding tool integrations to match current 2026 client hook/plugin contracts, eliminate no-op pre-tool and edit hook spawns, upgrade clearly RGT-owned legacy artifacts safely with `.rgt.bak` backups, preserve dual-shape payload compatibility during rolling upgrades, update `rgt doctor` local diagnostics, and reconcile `README.md`, `AGENTS.md`, and `docs/compatibility/` documentation.

## Technical Context

**Language/Version**: Rust (Edition 2021; `rgt` v0.8.1)

**Primary Dependencies**: `serde`, `serde_json`, `jsonc-parser` (CST span splicer), `toml_edit`, `regex`, `dirs`, `base64`, `pdf-extract`, `clap`, `rusqlite`, `petgraph`, `blake3` — **zero new external crates** (format-preserving YAML sequence editor implemented in pure Rust inside `src/hooks/editor.rs`)

**Storage**: Existing SQLite provenance store (`.rgt/store.db`, `SCHEMA_VERSION = 3` — no DB migration required) plus host JSON/JSONC/TOML/YAML/script/module config files

**Testing**: `cargo test` across `tests/unit/`, `tests/contract/`, and `tests/integration/` (100% deterministic, offline, local, zero paid model calls or GitHub Actions required)

**Target Platform**: macOS (`x86_64`, `aarch64`), Linux (`x86_64`, `aarch64`), Windows (`x86_64`)

**Project Type**: Single Rust CLI binary + embedded stdio MCP server + thin agent-side glue artifacts

**Performance Goals**: Hook invocations complete under 1 second end-to-end (800 ms child process deadline, 250 ms stdin read timeout, 8 MiB stdin cap)

**Constraints**: Pure-Rust single binary with zero runtime dependencies; byte-for-byte format/comment preservation on user-shared config files; `.rgt.bak` backups before any edit or deletion; fail-open neutral hook execution; truthful support claims (no live verification inferred from local artifacts)

**Scale/Scope**: 9 modernized agents across 10 host surfaces (`gemini`, `copilot-chat`, `copilot-cli`, `vibe`, `pi`, `hermes`, `cursor`, `claude-code`, `cline`, `antigravity`), 10 Rust source files under `src/`, comprehensive unit/contract/integration tests, and ~13 documentation files reconciled

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Pre-Design Status | Post-Design Status | Verification Notes |
|---|---|---|---|
| **I. Rust-Only Single Binary (Zero Runtime Dependencies)** | PASS | PASS | Zero new runtime or external crate dependencies. Thin TypeScript/Python/shell/PowerShell glue written at `rgt init` time falls under the Agent-Side Glue Exemption and invokes only the `rgt` binary. |
| **II. Speed-First Two-Tier Detection & BLAKE3** | PASS | PASS | Unchanged snapshot verification (`matching_file_snapshot` with `mtime+size` + `BLAKE3`) remains enforced on every read path. |
| **III. Graph Correctness & Minimal Subgraph Invalidation** | PASS | PASS | Graph engine and `petgraph` invalidation are untouched. |
| **IV. First-Class Rich Value Types & Temporal Derivations** | PASS | PASS | Existing `Number`, `Date`, `Duration` extraction and verification unchanged. |
| **V. Multi-Channel Distribution & Frictionless UX** | PASS | PASS | `rgt init` and `rgt init -g` upgrade legacy registrations seamlessly with zero breaking CLI changes. |
| **VI. Dual Passive/Active Integration Surface** | PASS | PASS | Modernizes passive hook contracts while keeping CLI/MCP active surfaces aligned (and documenting `export_graph` accurately). |
| **VII. Permissive Open-Source Governance** | PASS | PASS | No new dependencies added; Apache-2.0 license preserved. |
| **VIII. CLI-First Hook Architecture (RTK Pattern)** | PASS | PASS | All glue scripts/plugins/hooks remain thin JSON/stdin delegates to `rgt hook post --agent <name> --rgt-managed`; all parsing/verification stays in Rust. |
| **IX. Test-Driven Verification** | PASS | PASS | Deterministic unit, contract, and integration tests specified for every modernized schema, legacy migration, conflict path, parser shape, and `rgt doctor` diagnostic. |
| **X. Documentation Matches Behavior** | PASS | PASS | Explicit FR-013 reconciles `README.md`, `AGENTS.md`, `docs/compatibility/support-matrix.md`, and `docs/compatibility/surfaces/*.md` in the same changeset. |
| **XI. Code Quality & Idiomatic Rust** | PASS | PASS | `cargo fmt` + `cargo clippy --all-targets`, clean `Result<T, ConfigEditError>` error messages, zero panics on malformed YAML/JSON/TOML/stdin. |

## Project Structure

### Documentation (this feature)

```text
specs/054-harness-hook-modernization/
├── plan.md                        # This file (/speckit-plan command output)
├── research.md                    # Phase 0 output (decisions & rationale)
├── data-model.md                  # Phase 1 output (surfaces, artifacts, migration & event models)
├── quickstart.md                  # Phase 1 output (local validation runbook)
├── contracts/
│   ├── hook-schemas.md            # Per-agent on-disk schemas, paths, stdin/stdout contracts
│   └── doctor-and-docs.md         # rgt doctor inspection rules & documentation parity checklist
└── tasks.md                       # Phase 2 output (/speckit-tasks command - NOT created by /speckit-plan)
```

### Source Code (repository root)

```text
src/
├── cli/
│   ├── doctor.rs                  # Updated surface/hermes YAML & script diagnostics
│   └── init.rs                    # Updated client notices & modernized init flow
├── hooks/
│   ├── mod.rs                     # Antigravity `{}` neutral stdout framing in handle_passive_hook_event
│   ├── paths.rs                   # Updated Copilot, Cline (POSIX/Win), and Antigravity (~/.gemini/config) paths
│   ├── glue/mod.rs                # Updated Pi default export, Hermes __init__.py/plugin.yaml, Cline POSIX/PS1 scripts
│   ├── editor.rs                  # JSONC obsolete-entry stripping, Antigravity named-hook merge/inspect, YAML list editor
│   ├── installer.rs               # Modernized writers, safe .rgt.bak legacy cleanup/migration, updated detection triggers
│   ├── registration.rs            # Updated 15-surface table, ReadPath descriptors, and inspect_* local health checks
│   └── parser.rs                  # Dual-shape payload dialects (Gemini, Copilot, Vibe, Pi, Hermes, Cursor, Claude, Cline, Antigravity)
└── main.rs                        # Updated Init/Hook doc comments if needed

tests/
├── unit/
│   ├── hook_editors.rs            # JSONC removal, Antigravity hooks.json, YAML editor unit tests
│   ├── hook_parsers.rs            # Modern + legacy fallback payload tests + Antigravity gating
│   ├── hook_surfaces.rs           # Surface registry, doctor inspection, Cline dir/file edge cases
│   └── paths.rs                   # Cross-platform path tests for Copilot, Cline, Antigravity
├── contract/
│   ├── hook_installer.rs          # Installer contract & ownership conflict tests
│   ├── test_hooks_contract.rs     # Stdin/stdout hook framing & budget tests
│   ├── test_doctor_contract.rs    # Doctor exit code & diagnostic parity tests
│   └── test_harness_compatibility.rs # Matrix/surface doc consistency assertions
└── integration/
    └── test_hooks_installer.rs    # End-to-end fresh install, legacy migration, backup, and idempotency flows

docs/compatibility/
├── support-matrix.md              # Reconciled 15-surface compatibility matrix (unverified labels preserved)
└── surfaces/                      # Reconciled per-surface docs (claude-code, cursor, copilot-chat, copilot-cli, gemini, vibe, pi, hermes, cline, antigravity)
README.md                          # Reconciled command table (ttl), MCP tools (export_graph), and 13-agent table
AGENTS.md                          # Reconciled agent integration summary
```

**Structure Decision**: Single-project Rust workspace matching existing `src/hooks/`, `src/cli/`, `tests/`, and `docs/compatibility/` boundaries. Every agent-specific change is cleanly encapsulated inside `src/hooks/` (`paths.rs`, `glue/mod.rs`, `editor.rs`, `installer.rs`, `registration.rs`, `parser.rs`, `mod.rs`) and surfaced in `src/cli/doctor.rs` and `src/cli/init.rs`.

## Complexity Tracking

No Constitution Check violations exist; all work uses existing crates and established module boundaries.
