# JOONS Phone

Maintainers: start with the [standalone maintenance guide](MAINTENANCE.md).
First diagnostic: `joons-phone list` lists the local wrapper's catalog and
host without invoking adb or touching a device.

JOONS 3.0 phone module. Pure open-source programs exposed as separate tools: adb, scrcpy, Maestro, Appium, Mobile MCP, ARTEMIS. No merging, no custom judgment. State-changing tools require confirm=true (user approval). Missing programs return structured `NOT_CONFIGURED` with the original error and the `JOONS_PHONE_<NAME>_CMD` override name. Unconfirmed adb probes and nonzero exits return `ok: false` and MCP `isError: true`. Maestro waits are bounded to 20 seconds.

Every result names the executing host (`host.hostname`, from `JOONS_HOSTNAME` if set, else the OS hostname), so an empty device list is always tied to a specific PC. For `phone.list`, `phone.status` and `phone.screenshot`, the default is a local server probe only. A responding server can still be restarted by an incompatible client. Inspect `adb_server.probe_state` when no query ran. Only an approved listing with `ok=true`, `status=ok` and `device_summary.total=0` indicates zero devices. Use `confirm=true` (CLI `--confirm`) only after obtaining approval for the requested action and a possible server start or restart.

For a default probe, `adb_server.protocol_version` is the numeric version observed in a valid local reply. It cannot establish uptime. An approved command may report daemon startup or a client version mismatch on stderr. See `adb_server.startup_report` and `version_mismatch_reported`. An absent message leaves the cause of a restart open.

After an approved list call, check `device_summary.verified` and `state`. A missing or malformed listing has a null count. `authorizing` means an authorization exchange is in progress. For `unauthorized`, check the prompt on the intended device. Request an approved `phone.list` on the same host after the exchange finishes. If several devices are listed, select an online serial explicitly. On command failure, `device_issue` may suggest the next check. The wrapper neither grants approval nor repeats a command.

`phone.screenshot` returns the PNG as MCP image content. Pass `include_base64_in_json=true` to also receive `image.data_base64` in the structured result. Device-specific ADB tools accept an optional `serial` from `phone.list`.

Tools: phone.list, phone.status, phone.screenshot, phone.tap, phone.swipe, phone.type, phone.app_launch, phone.app_install, phone.file_push, phone.file_pull, phone.scrcpy, phone.maestro, phone.appium, phone.mobile_mcp, phone.artemis.

## Usage

```
joons-phone list
joons-phone run phone.list
joons-phone run phone.tap --confirm -- 500 1000
joons-phone serve
```

For [ADB file transfers](https://developer.android.com/tools/adb#copyfiles), obtain
approval first. With `phone.file_push`, the first path must already exist on the
selected PC. For example, `args: ["report.txt","/sdcard/Download/report.txt"]`
reads `report.txt` from the process working directory. A chat attachment alone
does not provide a PC path. Use an absolute path when the working directory
is uncertain. For `phone.file_pull`, put the Android path first and the PC
destination second.

## Mixed tool contracts

State-changing tools are declared `metadata_only` in `module.json` with their
exact `input_schema`; live annotations set readOnlyHint false and
destructiveHint true, and probes never invoke them. Read-only tools answer
`JOONS_CONTRACT_PROBE=1` with an isolated probe response and execute no live
program. Run `joons-developer check --server target/release/joons-phone --contract phone.contract.json --module module.json` (append `.exe` on Windows).
