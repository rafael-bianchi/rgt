# Quickstart Validation Guide: Harness & Hook Modernization

**Feature**: `054-harness-hook-modernization` | **Date**: 2026-11-27

Use this local, offline validation guide to verify all modernized integrations, legacy migrations, payload parsers, `rgt doctor` diagnostics, and documentation parity without paid model calls or hosted CI runs.

## Prerequisites

- Rust toolchain (`cargo`, `rustfmt`, `clippy`)
- Build RGT locally: `cargo build`

## 1. Automated Verification Suite

Run the full quality and test gate from the repository root:

```bash
cargo fmt --all -- --check && cargo clippy --all-targets && cargo test
```

Key test targets covering this feature:
- `tests/unit/hook_editors.rs` — YAML preservation (`config.yaml`), JSONC obsolete-entry stripping & Antigravity named-hook merges, TOML `[[hooks]]` migration
- `tests/unit/hook_surfaces.rs` — updated 15-surface registry, `rgt doctor` inspection across modern/obsolete/conflict states, Cline `.clinerules/` vs file collision
- `tests/unit/hook_parsers.rs` — Gemini `llmContent`, Copilot `toolArgs`/`textResultForLlm`, Cursor `tool_output`, Claude string `tool_response`, Pi `tool_result`, Hermes `post_tool_call`, Cline `PostToolUse`, Antigravity `{}` gating, and legacy fallbacks
- `tests/unit/paths.rs` — cross-platform path resolution (Copilot `.github/hooks/rgt.json` & `~/.copilot/hooks/rgt.json`, Cline POSIX/PS1, Antigravity `~/.gemini/config/`)
- `tests/contract/hook_installer.rs` & `tests/integration/test_hooks_installer.rs` — fresh install, legacy `.rgt.bak` migration + deletion, user-conflict preservation, idempotency
- `tests/contract/test_doctor_contract.rs` & `tests/contract/test_harness_compatibility.rs` — `rgt doctor` exit codes and compatibility matrix consistency

## 2. Manual Smoke Checks (Isolated Temp Workspace)

1. **Fresh initialization & idempotency**:
   - In a fresh temp repo with `.rgt` initialized, run `rgt init --agent <agent>` (and `HOME=/tmp/... rgt init -g --agent <agent>`) for `gemini`, `copilot`, `vibe`, `pi`, `hermes`, `cursor`, `claude-code`, `cline`, and `antigravity`.
   - Inspect each generated artifact against [contracts/hook-schemas.md](contracts/hook-schemas.md).
   - Re-run the exact same command and verify every agent reports `already current` with zero extra `.rgt.bak` files.

2. **Legacy upgrade & user preservation**:
   - Seed an isolated project/home containing legacy RGT entries alongside unrelated user keys/comments (e.g., `.gemini/hooks.toml` + custom `.gemini/settings.json` keys; VS Code `github.copilot.chat.hooks` + editor settings; Vibe `[[pre_tool]]` in `config.toml`; Hermes `plugin.py` + `config.toml`; Antigravity `~/.agents/rules/antigravity-rgt-rules.md`).
   - Run `rgt init` / `rgt init -g` and confirm `.rgt.bak` backups are created, obsolete RGT-only files are deleted, shared configs retain all unrelated user entries/comments, and `rgt doctor` exits `0`.

3. **Hook stdin/stdout smoke test**:
   - Feed representative completed-read JSON payloads for each modernized agent to `target/debug/rgt hook post --agent <name>` and confirm expected root nodes via `rgt status`.
   - Feed an Antigravity `PostToolUse` payload and verify stdout is `{}` and `rgt status` reports `0` new value nodes.
   - Feed malformed, failed, truncated, and `PreToolUse` payloads and confirm exit `0` and `0` new value nodes.

4. **Documentation parity check**:
   - Confirm `README.md`, `AGENTS.md`, `docs/compatibility/support-matrix.md`, and `docs/compatibility/surfaces/*.md` satisfy every item in [contracts/doctor-and-docs.md](contracts/doctor-and-docs.md).
