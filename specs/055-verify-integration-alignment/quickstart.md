# Quickstart — Validate integration alignment

## Deterministic checks

From the repository root with the Rust dependencies cached:

```sh
rtk proxy cargo build --offline --locked --bin rgt
rtk proxy cargo test --offline --locked --test test_harness_compatibility --test test_doctor_contract --test test_hooks_contract --test test_hook_installer_contract
rtk proxy cargo fmt --all -- --check
rtk proxy cargo clippy --all-targets --offline --locked
rtk proxy git diff --check
```

Review each documented surface for scope, status, and fallback. Check that OpenCode's newline exclusion and the separate Codex and Copilot paths are visible.

## Native OpenCode check

Run the following from the repository root on a Unix validation host. A working OpenCode session and suitable model are prerequisites. Use a disposable project and the approved local or account model for that session.

```sh
rgt_test_bin="$PWD/target/debug/rgt"
rgt_test_project="$(mktemp -d)"
cd "$rgt_test_project"
printf 'Count 42
Date 2026-12-10' > sample.txt
printf 'Count 43
Date 2026-12-11
' > newline.txt
printf 'Count 44
Date 2026-12-12' > partial.txt
printf 'No values here' > empty.txt
rtk proxy "$rgt_test_bin" --version
rtk proxy opencode --version
rtk proxy "$rgt_test_bin" init --agent opencode
rtk proxy "$rgt_test_bin" doctor
rtk proxy "$rgt_test_bin" status --json
```

Set `rgt_test_model` to the available model identifier. Run these sequentially, inspecting the graph after each session. Use the same installed project plugin for all cases and leave plugin loading enabled.

```sh
rtk proxy opencode run --model "$rgt_test_model" --format json 'Use the read tool to read all of sample.txt. Then say DONE.'
rtk proxy "$rgt_test_bin" status --json
rtk proxy "$rgt_test_bin" graph --format ttl
rtk proxy opencode run --model "$rgt_test_model" --format json 'Use the read tool to read all of empty.txt. Then say DONE.'
rtk proxy "$rgt_test_bin" status --json
rtk proxy opencode run --model "$rgt_test_model" --format json 'Use the read tool to read all of newline.txt. Then say DONE.'
rtk proxy "$rgt_test_bin" status --json
rtk proxy opencode run --model "$rgt_test_model" --format json 'Use the read tool to read only the first line of partial.txt. Then say DONE.'
rtk proxy "$rgt_test_bin" status --json
```

Expect two roots after the complete matching read and no increase after the empty or partial read. For the newline case, record whether the display omits the final newline and whether capture succeeds. The historical native run skipped it, and the current fixture records it when the comparison reconciles the omission. Confirm actual tool selection and result bounds in each session. Establish result preservation and neutral response acceptance before publishing any automatic claim under the [evidence contract](contracts/compatibility-evidence.md).

## Second host and manual check

For an accessible Codex session, use a separate disposable project, run `"$rgt_test_bin" init --agent codex` and check registration and client trust. Ask for one recognized shell read of a complete synthetic source and one of a no-value source. Record actual tool and result shape and compare graph counts and lineage. If another host is selected, use its documented project setup and equivalent completed-read cases.

For an accessible instruction-only host, use its documented setup in a fresh project and observe guidance loading in the client. Ask the agent to read a synthetic file and follow the manual recording guidance. Check the expected value and source lineage with `"$rgt_test_bin" status --json` and `"$rgt_test_bin" graph --format ttl`. Record specific access or capability limits for any selected workflow that cannot be exercised.
