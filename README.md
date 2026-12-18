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
