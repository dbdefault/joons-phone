# JOONS Phone: AI maintainer guide

## Scope and first diagnostic

`joons-phone list` is a local catalog and host diagnostic, not a device
query. It starts no wrapped program. Compare its `host` and tool list with the
intended execution machine; host names can themselves be sensitive. A
successful catalog does not establish that adb, a server, or a phone exists.
Read [README](README.md), [contributor instructions](AGENTS.md), and
[standard](STANDARD.md) alongside this guide.

## Layers and sources

The CLI in [`src/main.rs`](src/main.rs) exposes `list`, `run`, and `serve`;
[`src/mcp.rs`](src/mcp.rs) defines the stdio MCP server, schemas, annotations,
probe, and error mapping. [`src/tools.rs`](src/tools.rs), `PROGRAMS` and `run`,
is the executable catalog and process boundary. It launches separate
programs, with fixed arguments followed by caller arguments, not a shell or an
integrated phone agent. This module is distinct from the phone app and from a
relay client: adb targets the host's Android connection; the external
ARTEMIS bridge has its own implementation and prerequisites.
[`module.json`](module.json) and [`phone.contract.json`](phone.contract.json)
describe integration contracts; the Rust source decides actual behavior.
[`Cargo.toml`](Cargo.toml) specifies Rust edition 2024, Tokio, clap, serde,
rmcp 3.16.0 and base64. The external tools are separately provisioned; the
wrapper does not install them.

## Actual inventory

All tools accept MCP `args` as an array of strings and optional boolean
`confirm`; extra properties are forbidden. CLI arguments follow `--`.
In the table, R is the wrapper's read-only classification, not permission to
expose data. Other entries require explicit approval and `confirm: true` or
`--confirm`. The commands and fixed prefixes come from `PROGRAMS`.

| Tool | Executable and fixed prefix | Class / remaining arguments |
|---|---|---|
| `phone.list` | `adb devices -l` | R; adb arguments |
| `phone.status` | `adb shell dumpsys battery` | R; adb arguments |
| `phone.screenshot` | `adb exec-out screencap -p` | R; adb arguments |
| `phone.tap` | `adb shell input tap` | approval with string coordinates, e.g. `["100","200"]` |
| `phone.swipe` | `adb shell input swipe` | approval; x1 y1 x2 y2 and optional duration |
| `phone.type` | `adb shell input text` | approval; text |
| `phone.app_launch` | `adb shell monkey -p` | approval; package and further monkey arguments |
| `phone.app_install` | `adb install` | approval and required args containing the APK path on the selected target PC |
| `phone.file_push` | `adb push` | approval, path on the selected PC followed by Android destination |
| `phone.file_pull` | `adb pull` | approval, Android source followed by an explicit destination on the selected PC |
| `phone.scrcpy` | `scrcpy` | approval; program arguments |
| `phone.maestro` | `maestro` | approval; program arguments |
| `phone.appium` | `appium` | approval; program arguments |
| `phone.mobile_mcp` | `mobile-mcp` | approval; program arguments |
| `phone.artemis` | `artemis` | approval; program arguments |

Because fixed arguments precede caller arguments, do not assume an option that
must precede an adb subcommand can be supplied through `args`. Each executable
can be overridden by `JOONS_PHONE_ADB_CMD`, `JOONS_PHONE_SCRCPY_CMD`,
`JOONS_PHONE_MAESTRO_CMD`, `JOONS_PHONE_APPIUM_CMD`,
`JOONS_PHONE_MOBILE_MCP_CMD`, or `JOONS_PHONE_ARTEMIS_CMD`, respectively.
Overrides are executable paths, not shell command lines.

### Dependency and platform map

The module declares Windows and Linux x86_64 targets, not universal support
for every upstream tool. The following is the boundary actually exposed by
[`PROGRAMS`](src/tools.rs); upstream versions, OS support and installation
details must be checked for the particular deployment.

| Tools | External dependency and platform considerations |
|---|---|
| `phone.list`, `phone.status`, `phone.screenshot`, `phone.tap`, `phone.swipe`, `phone.type`, `phone.app_launch`, `phone.app_install`, `phone.file_push`, `phone.file_pull` | Host `adb` plus an Android connection and appropriate device authorization; USB drivers/permissions differ between Windows and Linux. Without confirmation a read only probes the local server. |
| `phone.scrcpy` | Host `scrcpy` and its own device, display and adb prerequisites; GUI availability and supported host builds depend on upstream. |
| `phone.maestro` | Host `maestro`; its runtime, mobile target and supported host versions are external requirements, not checked by this module. |
| `phone.appium` | Host `appium`; server runtime, drivers and device setup are external and platform-specific. |
| `phone.mobile_mcp` | Host `mobile-mcp`; its device bridge and OS requirements belong to that program. It is launched with stdin closed, not connected as a nested MCP transport. |
| `phone.artemis` | Host `artemis` bridge and compatible registry/app environment; actual OS support and device availability are not established by this catalog. |

## Examples and results

`joons-phone run phone.list` only probes the local adb endpoint. Obtain
permission before a real device query, including a possible server start or
restart. The approved CLI form is `joons-phone run phone.list --confirm`.
A listing can reveal device identifiers. `joons-phone serve` starts the MCP stdio server; keep
stdout reserved for the protocol. Example MCP tool call arguments for
`phone.list`: `{}`. For a safe synthetic integration check set
`JOONS_CONTRACT_PROBE=1` in the MCP server environment and call `phone.list`
with `{}`: the structured response contains `probe: true`, and no external
program is run. This probe applies only to read-only MCP tools, not CLI `run`,
and proves neither device connectivity nor actual tool availability.

Normal results contain `schema_version`, `tool`, `program`, `command`,
`fixed_args`, `args`, `host`, `status`, `exit_code`, `stdout` and `stderr`.
For `phone.type`, each response argument is replaced with `[redacted]`.
The upstream process still receives the input. Avoid sensitive text since
command lines and program output can expose it.

The wrapper closes stdin and waits up to 60 seconds, or 20 seconds for
Maestro. Appium and Mobile MCP
calls do not establish persistent server sessions. A Maestro timeout leaves
the test outcome unknown and is returned as `TIMEOUT` with `isError: true`.
Valid screenshot PNG bytes are returned as `image.data_base64` and MCP image
content, not decoded text. Screenshots and process output can contain secrets.
A nonzero child exit produces a result with `status: error`, `ok: false` and
MCP `isError: true`. The CLI prints that JSON and exits unsuccessfully when
`ok` is false. See `run` and `PhoneServer::call_tool` for exact behavior.

### Concrete synthetic inputs and response excerpts

These are source-derived illustrations, not observed output. Examples omit
environment-dependent fields and contain no real device data.

* MCP `phone.list`, arguments `{}`, with `JOONS_CONTRACT_PROBE=1`:
  `{"ok":true,"probe":true,"tool":"phone.list","host":{"hostname":"fixture-host","os":"linux","arch":"x86_64"},"note":"isolated contract probe; no live program executed"}`.
  The hostname and platform shown are synthetic. See `probe_response` in
  [`src/mcp.rs`](src/mcp.rs).
* MCP `phone.list`, arguments `{}`, no answering adb server, probe mode off:
  result excerpt `{"schema_version":1,"tool":"phone.list","ok":false,"status":"adb_server_not_running","adb_server":{"running":false,"started_by_this_call":false},"exit_code":null,"stdout":"","stderr":""}` with MCP `isError: true`.
  The actual result also includes command, fixed and caller arguments, host,
  adb address and note. This follows `run` and its
  `read_only_list_does_not_start_adb_server` unit test in
  [`src/tools.rs`](src/tools.rs).
* MCP `phone.tap`, arguments `{"args":["10","20"]}`, with no `confirm`:
  an invalid-parameters error contains `APPROVAL_REQUIRED`; there is no
  device invocation. The same args with `confirm:true` are not a synthetic
  test: they can touch a real device.
* The unit test `screenshot_png_is_base64_not_lossy_text` supplies the
  synthetic bytes `b"\x89PNG\r\n\x1a\n\x00\xff\xfe binary"` and checks
  round-trip base64. This is a PNG-signature fixture, not a valid image
  assertion or a real screenshot. Invalid signatures give no `image` field.

### Worked diagnosis → repair → verification

These are future, authorized procedures; no action is implied by this guide.

1. **Server absent, not zero devices.** Diagnosis: `phone.list` returns
   `adb_server_not_running` and `exit_code:null`; confirm the `host` and
   localhost port, and distinguish a closed port or non-adb listener from
   an empty adb device list. Repair: if device work is actually authorized,
   have the operator approve starting the correct local adb server; otherwise
   leave it stopped. Verification: repeat the query only within that
   approval and inspect `adb_server`, child exit code and output; a running
   server alone does not prove an authorized device is present. The unit
   test for a closed port is a non-device regression check.
2. **Executable missing or wrong.** Diagnosis: after the adb server precheck
   permits a launch, or for another program, a not-installed error names both
   the program and override. Inspect which host and service environment
   supplied PATH and the exact override; a missing-server result can mask
   missing adb because adb was never launched. Repair: an authorized
   maintainer corrects the executable path to an existing compatible binary;
   installation is a separate decision. Verification: check the relevant
   override and use an approved, non-mutating upstream version check in a
   synthetic environment, then the isolated MCP probe for wrapper wiring;
   neither proves phone connectivity. A device query requires separate consent.

## Diagnosis and privacy

For `phone.list`, `phone.status` and `phone.screenshot`, omitting confirmation
or passing false performs only the existing local `host:version` probe. A
configured `ADB_SERVER_SOCKET` takes precedence over `ANDROID_ADB_SERVER_ADDRESS`
and `ANDROID_ADB_SERVER_PORT`, following the [adb client](https://android.googlesource.com/platform/packages/modules/adb/+/refs/heads/main/client/commandline.cpp#1671).
Without a socket, the address must be unset, `localhost` or `127.0.0.1`.
An unset or empty port defaults to 5037.
The probe supports tcp:PORT, tcp:localhost:PORT and
tcp:127.0.0.1:PORT. Remote sockets, other transports, IPv6 and invalid ports
return adb_server_unknown with probe_state=unsupported_socket and a null
address. No connection is attempted for these endpoints. A refused connection reports
`adb_server_not_running`. A timeout (2.5 seconds), malformed reply or a valid
reply with unverified client compatibility reports `adb_server_unknown`.
Check `adb_server.probe_state`. Even when `running` is true, the server can
exit or an incompatible client can restart it. No client is invoked in these
cases. Device state remains unknown.

With explicit approval, `confirm=true` allows the real command, including
possible server startup or restart. The result leaves `started_by_this_call`
null because the wrapper does not observe daemon changes. Only a completed
listing with `status=ok`, `device_summary.verified=true` and
`device_summary.total=0` reports an empty list. A default probe can report
`protocol_version` from a complete `host:version` response. An approved
command reports any recognized daemon startup and version mismatch messages.
These observations cannot establish that the same daemon is still running.
For a device in `authorizing`, wait for the exchange to finish. For
`unauthorized`, check the prompt on the intended device. With approval,
recheck `phone.list` on the same host and choose the intended serial.
The wrapper does not restart or retry any command to resolve these states.
Host identity prefers `JOONS_HOSTNAME`, then OS variables and `/etc/hostname`.
A hostname is only a label.

`APPROVAL_REQUIRED` means stop and obtain consent, not retry blindly. Missing
executable errors identify the relevant override and return structured
`NOT_CONFIGURED` with the original message; other spawn failures are
I/O errors. MCP maps approval and unknown tool to invalid parameters.
Unconfirmed adb probes, nonzero exits and timeouts return MCP `isError: true`
with the original error text kept. Diagnose child failures from the
exit code and redacted stderr. Neither classification nor `confirm` limits
what arbitrary arguments to an external program can do: review arguments,
target, file destinations and user consent, even for a read-only entry.
Never put credentials or personal text in arguments or shared logs.

Windows and Linux x86_64 are the stated targets; executable names, PATH,
USB permissions and adb setup are host-specific. Windows binaries generally
use `.exe`; Linux device permissions must be configured by an authorized
operator. A successful build on one OS does not validate the other.

## Change, verification, upgrade and rollback

Preserve schema and fixtures; review incompatible wire changes under a new
`schema_version`. On an authorized isolated branch, first identify the failing
case and add a focused test, including missing-program and approval boundaries.
The contributor guide requests `cargo fmt --all --check`, `cargo clippy
--all-targets -- -D warnings`, `cargo test --locked`, `cargo build --release
--locked`, and `python3 tests/contracts.py`. The contract test uses a temporary
directory and the Python interpreter in place of adb. It checks schema,
authorization states, error messages and invocation counts without a device.
The README also documents
`joons-developer check` with the contract and module. These are future
maintenance checks, not claims that they have run here. Contract probe coverage
does not validate live adb, PNG transport or third-party tools. A real MCP
check on an authorized target requires separate consent.

Before an authorized upgrade, record the exact binary revision, target OS,
dependency versions, overrides and contract compatibility without recording
secrets. Retain a known-good binary and configuration securely. Compare the
catalog and isolated contract results before any approved live exercise.
If regression occurs, stop calls, restore the previously verified binary and
matching configuration through the approved deployment process, then
recheck the local catalog and contract; do not assume this undoes phone
actions or data transfers. Report revision, platform, results and unverified
live behavior separately. Only maintainers publish releases.

## GitHub-only handoff

For an authorized future change, use the repository's GitHub source browser:

1. Locate the failing symbol in [`src/tools.rs`](src/tools.rs) (`PROGRAMS`,
   `run` or `adb_server_running`) or [`src/mcp.rs`](src/mcp.rs)
   (`PhoneServer::call_tool`); compare the relevant
   [`phone.contract.json`](phone.contract.json) entry and existing unit tests.
2. Edit on a new branch or fork and open a pull request only when publication
   is authorized. Review the complete PR diff, approval and schema boundaries,
   and whatever checks GitHub actually shows; missing or unrun checks are not
   passes. Do not add workflows contrary to [AGENTS](AGENTS.md).
3. Attach an approved, sanitized reproduction with synthetic arguments, expected
   and actual results, revision and platform; remove host names, device IDs,
   screenshots, paths and secrets. Include the contract test result.
4. Hand native Windows/Linux checks, actual adb/device verification, release
   and deployment to an authorized maintainer: a browser-only review cannot
   establish them. Record results and unverified scopes separately.
5. If a merged change must be reverted, obtain approval and use a reviewed
   revert PR for the specific change; verify its diff and available checks,
   then ask the maintainer to verify the restored native binary and approved
   device behavior. Reverting source does not undo prior device actions.
