# JOONS Phone

Maintainers: start with the [standalone maintenance guide](MAINTENANCE.md).
First diagnostic: `joons-phone list` lists the local wrapper's catalog and
host without invoking adb or touching a device.

JOONS 3.0 phone module. Pure open-source programs exposed as separate tools: adb, scrcpy, Maestro, Appium, Mobile MCP, ARTEMIS. No merging, no custom judgment. State-changing tools require confirm=true (user approval). Missing programs error by name; set JOONS_PHONE_<NAME>_CMD to override paths.

Every result names the executing host (`host.hostname`, from `JOONS_HOSTNAME` if set, else the OS hostname), so an empty device list is always tied to a specific PC. Read-only adb tools (`phone.list`, `phone.status`, `phone.screenshot`) never start the adb server daemon as a side effect: `adb devices` has no `--no-daemon` client flag and would silently start it, so when no adb server is already answering on 127.0.0.1:5037 (or `$ANDROID_ADB_SERVER_PORT` / `$ADB_SERVER_SOCKET`) they return `status: "adb_server_not_running"` without invoking adb. Pass `confirm=true` after user approval to let adb start its server. `phone.screenshot` returns the PNG as MCP image content. Pass `include_base64_in_json=true` to also receive `image.data_base64` in the structured result. Device-specific ADB tools accept an optional `serial` from `phone.list`.

Tools: phone.list, phone.status, phone.screenshot, phone.tap, phone.swipe, phone.type, phone.app_launch, phone.app_install, phone.file_push, phone.file_pull, phone.scrcpy, phone.maestro, phone.appium, phone.mobile_mcp, phone.artemis.

## Usage

```
joons-phone list
joons-phone run phone.list
joons-phone run phone.tap --confirm -- 500 1000
joons-phone serve
```

## Mixed tool contracts

State-changing tools are declared `metadata_only` in `module.json` with their
exact `input_schema`; live annotations set readOnlyHint false and
destructiveHint true, and probes never invoke them. Read-only tools answer
`JOONS_CONTRACT_PROBE=1` with an isolated probe response and execute no live
program. Run `joons-developer check --server target/release/joons-phone --contract phone.contract.json --module module.json` (append `.exe` on Windows).
