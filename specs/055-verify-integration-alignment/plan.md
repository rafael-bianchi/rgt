# Implementation Plan — Verify RGT integration alignment

**Branch** — `docs/verify-integration-alignment` | **Date** — 2026-12-10 | **Spec** — [spec.md](spec.md)

## Summary

Reconcile coverage guidance across the documented clients and collect narrowly scoped native evidence. Begin with OpenCode, then attempt Codex or another accessible existing host. Check one instruction-only workflow when a suitable host is accessible.

## Technical Context

- **Language and dependencies** — Existing Rust CLI and Cargo tests. Markdown support documentation and JSON evidence. Native hosts are validation dependencies.
- **Storage** — Disposable project graph for each run. Publish redacted observations using the existing compatibility ledger and record blocked checks in the verification notes.
- **Testing** — Offline compatibility, hook, installer, and doctor contracts. Run native sessions separately and record exact versions and scope.
- **Target platform** — Available native test platform, initially macOS arm64 where available. Retain the existing cross-platform behavior and avoid inferring platform coverage.
- **Project type and scope** — Compatibility documentation and verification covering 15 surfaces, up to two native automatic workflows, and one conditional manual workflow.
- **Performance and constraints** — Preserve existing fail-open hook behavior and latency bounds. Use synthetic fixtures and preserve the completed host result. Broad parser and installer changes are outside scope.

## Constitution Check

- **Before design** — Principles I, V, VI, and VIII are satisfied by reuse of the existing binary, registrations, and CLI workflow. Native checks exercise capture without changing runtime dependencies or hook architecture.
- **After design** — Principles IX and X are satisfied through deterministic evidence and compatibility assertions plus separately recorded native observations. Existing runtime, graph correctness, and latency constraints apply unchanged to any narrowly scoped behavior change.
- **Development workflow** — The feature branch was created from `develop`.

## Project Structure

- Feature artifacts — [research](research.md), [data model](data-model.md), [evidence contract](contracts/compatibility-evidence.md), and [quickstart](quickstart.md).
- Delivery surfaces — [compatibility matrix](../../docs/compatibility/support-matrix.md), [surface notes](../../docs/compatibility/surfaces/), [verification notes](../../docs/compatibility/verification.md), and [evidence ledger](../../docs/compatibility/evidence/).
- Validation — [compatibility contract tests](../../tests/contract/test_harness_compatibility.rs) and existing hook, parser, installer, and doctor contracts.

## Delivery Sequence

1. Reconcile coverage, scope, and fallback for the existing inventory. Document both Copilot hosts and the Codex shell-read candidate without promoting unsupported claims.
2. Attempt native verification in isolated projects. Capture a same-scope evidence pair where eligible. Log concrete access and capability limitations.
3. Update public evidence and claims together. Validate ledger, matrix agreement, redaction, and capture safeguards. Keep manual checks separate from automatic capture claims.

## Complexity Tracking

No constitution exceptions identified.
