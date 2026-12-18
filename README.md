# JOONS Phone

JOONS 3.0 phone module. Pure open-source programs exposed as separate tools: adb, scrcpy, Maestro, Appium, Mobile MCP, ARTEMIS. No merging, no custom judgment. State-changing tools require confirm=true (user approval). Missing programs error by name; set JOONS_PHONE_<NAME>_CMD to override paths.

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
