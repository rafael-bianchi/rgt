# Pi

**RGT canonical agent**: `pi`. RGT writes a default-export TypeScript extension (`export default function (pi)`) subscribing to `pi.on("tool_result", ...)` in `.pi/extensions/rgt.ts` (`~/.pi/agent/extensions/rgt.ts` with `-g`), plus recording guidance in `.pi/APPEND_SYSTEM.md` or `~/.pi/agent/AGENTS.md` (or `AGENTS.override.md`). Legacy `export const extension =` / `onToolCall` files are backed up (`.rgt.bak`) and upgraded in place.

## Candidate read paths

`pi-read-tool-result` (`read`) and `pi-bash-tool-result` (`bash`) normalize `tool_result` events carrying `input.{path, file_path, command}` and `content` (plain string or `[{type: "text", text}]`) when `isError != true` and bytes match the current file snapshot. Live extension loading, version/platform, and graph capture remain **unverified**.

**Vendor source**: [Pi configuration documentation](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/configuration.md). **Comparative source**: [`evidence.md`](../../../specs/044-verify-harness-compatibility/evidence.md#pi).
