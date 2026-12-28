"""Check every Phone MCP input contract without invoking device programs."""
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parents[1]
BINARY = Path(os.environ.get("PHONE_TEST_BINARY", ROOT / "target" / "release" / ("joons-phone.exe" if os.name == "nt" else "joons-phone")))
SERIAL_TOOLS = {
    "phone.status", "phone.screenshot", "phone.tap", "phone.swipe",
    "phone.type", "phone.app_launch", "phone.app_install", "phone.file_push",
    "phone.file_pull",
}



def check_device_states(directory, rpc):
    """Run Python fixtures under adb's fixed argv and count every process."""
    root = Path(directory)
    marker = root / "calls"
    assert not marker.exists()
    for filename, argv in (("devices", ["-l"]), ("shell", ["dumpsys", "battery"])):
        (root / filename).write_text(
            "import json, sys\nfrom pathlib import Path\n"
            f"assert sys.argv[1:] == {argv!r}\n"
            "with Path('calls').open('a') as f: f.write('x')\n"
            "out,err,rc=json.loads(Path('reply').read_text())\n"
            "sys.stdout.write(out)\nsys.stderr.write(err)\nsys.exit(rc)\n",
            encoding="utf-8")
    n = 0

    def call(tool, out, err="", rc=0):
        nonlocal n
        (root / "reply").write_text(json.dumps([out, err, rc]), encoding="utf-8")
        response = rpc("tools/call", {"name": tool, "arguments": {"confirm": True}})
        n += 1
        assert marker.read_text() == "x" * n, "one invocation per approved request"
        data = response["result"]["structuredContent"]
        assert data["exit_code"] == rc
        assert data["adb_server"]["started_by_this_call"] is None
        if rc != 0 or data.get("ok") is False:
            assert response["result"]["isError"] is True
            assert data["ok"] is False
        else:
            assert response["result"].get("isError") is False
            assert data["ok"] is True
        return data

    header = "List of devices attached\n"
    pending = call("phone.list", header + "example authorizing\n",
                   "* daemon not running; starting now at tcp:5037\n* daemon started successfully\n")
    summary = pending["device_summary"]
    assert summary["authorizing"] == 1 and summary["other"] == 0
    assert summary["state"] == "authorizing" and summary["verified"] is True
    assert pending["adb_server"]["startup_report"] == "started"
    assert pending["adb_server"]["version_mismatch_reported"] is False
    assert "phone.list" in summary["next_step"]
    assert "example" not in json.dumps(summary)
    mismatch = call("phone.list", header, "adb server version (39) doesn't match this client (41); killing...\n* daemon started successfully *")
    assert mismatch["adb_server"]["version_mismatch_reported"] is True
    assert mismatch["adb_server"]["startup_report"] == "started"
    for state in ("offline", "unauthorized", "device"):
        data = call("phone.list", header + "example\t" + state + " usb:1\n")
        assert data["device_summary"]["state"] == state
        assert data["adb_server"]["startup_report"] == "not_reported"
    mixed = call("phone.list", header + "a device\nb unauthorized\nc authorizing\nd offline\n")
    info = mixed["device_summary"]
    assert info["total"] == 4 and info["state"] == "mixed"
    assert [info[k] for k in ("online", "unauthorized", "authorizing", "offline")] == [1, 1, 1, 1]
    assert call("phone.list", header + "\n")["device_summary"]["state"] == "empty"
    for raw in ("", "adb unavailable\n", header + "truncated\n", header + header):
        bad = call("phone.list", raw)
        assert bad["device_summary"]["verified"] is False
        assert bad["device_summary"]["total"] is None
        assert bad["device_summary"]["state"] == "unverified"
    for message, code in [
        ("adb: device unauthorized. Please check your device.", "unauthorized"),
        ("error: device still authorizing", "authorizing"),
        ("adb: device offline", "offline"),
        ("error: more than one device/emulator", "selection_required"),
        ("adb: no devices/emulators found", "not_found"),
        ("error: failed to start daemon", "server_start_failed"),
    ]:
        data = call("phone.status", "", message, 1)
        assert data["status"] == "error" and data["device_issue"]["state"] == code
        assert "phone.list" in data["device_issue"]["next_step"]
        if code == "server_start_failed":
            assert data["adb_server"]["startup_report"] == "failed"
        if code == "selection_required":
            assert data["device_selection_required"] is True
    assert "device_issue" not in call("phone.status", "", "error: unrelated", 1)
    assert "device_issue" not in call("phone.status", "battery fixture\n", "device offline", 0)
    print(f"Validated {n} fixture commands using {n} invocations")
def check(directory, port=None):
    # Replace adb with the interpreter. Only a local script named "shell"
    # receives the "input text" fixture, and no device is connected.
    env = dict(os.environ, JOONS_CONTRACT_PROBE="1", JOONS_PHONE_ADB_CMD=sys.executable)
    if port is not None:
        env.pop("ADB_SERVER_SOCKET", None)
        env.update(JOONS_CONTRACT_PROBE="0", ANDROID_ADB_SERVER_ADDRESS="other.invalid",
                   ANDROID_ADB_SERVER_PORT=str(port))
    (Path(directory) / "shell").write_text(
        "import sys\nassert sys.argv[1:] == ['input', 'text', 'synthetic-text']\nprint('received')\n",
        encoding="utf-8")
    with subprocess.Popen([BINARY, "serve"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          encoding="utf-8", env=env, cwd=directory) as proc:
        request_id = 0

        def rpc(method, params, notification=False):
            nonlocal request_id
            message = {"jsonrpc": "2.0", "method": method, "params": params}
            if not notification:
                request_id += 1
                message["id"] = request_id
            proc.stdin.write(json.dumps(message) + "\n")
            proc.stdin.flush()
            if not notification:
                response = json.loads(proc.stdout.readline())
                assert response["id"] == request_id, response
                return response

        try:
            rpc("initialize", {"protocolVersion": "2025-03-26", "capabilities": {},
                               "clientInfo": {"name": "phone-contracts", "version": "1"}})
            rpc("notifications/initialized", {}, notification=True)
            if port is not None:
                for name in ("phone.list", "phone.status", "phone.screenshot"):
                    response = rpc("tools/call", {"name": name, "arguments": {}})
                    payload = response["result"]["structuredContent"]
                    assert payload["status"] == "adb_server_unknown", payload["status"]
                    assert payload["ok"] is False
                    assert response["result"]["isError"] is True
                    assert "Device state is unknown" in payload["error"]
                    assert payload["adb_server"]["probe_state"] == "unsupported_socket", payload["adb_server"]["probe_state"]
                    assert payload["adb_server"]["address"] is None
                    assert "other.invalid" not in json.dumps(response)
                check_device_states(directory, rpc)
                return
            catalog = rpc("tools/list", {})["result"]["tools"]
            manifest = {t["id"]: t for t in json.loads((ROOT / "module.json").read_text())["tools"]}
            contracts = {t["tool"]: t for t in json.loads((ROOT / "phone.contract.json").read_text())["contracts"]}
            assert len(catalog) == len(manifest) == len(contracts) == 15
            for tool in catalog:
                name = tool["name"]
                props = {"args", "confirm"}
                if name in SERIAL_TOOLS:
                    props.add("serial")
                if name == "phone.screenshot":
                    props.add("include_base64_in_json")
                schema = tool["inputSchema"]
                assert set(schema["properties"]) == props, name
                if "input_schema" in manifest[name]:
                    assert schema == manifest[name]["input_schema"], name
                assert schema == contracts[name]["schema"], name

                def call(arguments):
                    return rpc("tools/call", {"name": name, "arguments": arguments})

                for key, value in [("serial", "TEST-1"), ("include_base64_in_json", False),
                                   ("extra", True), ("confirm", "true"), ("args", None),
                                   ("serial", None), ("include_base64_in_json", "yes")]:
                    if (key, value) in [("serial", "TEST-1"), ("include_base64_in_json", False)] and key in props:
                        continue
                    error = call({key: value})["error"]
                    assert error["code"] == -32602 and key in error["message"], (name, key, error)
                if name == "phone.type":
                    response = call({"args": ["synthetic-text"], "confirm": True})
                    payload = response["result"]["structuredContent"]
                    assert payload["exit_code"] == 0 and payload["stdout"].strip() == "received"
                    assert payload["ok"] is True and response["result"].get("isError") is False
                    assert payload["args"] == ["[redacted]"]
                    assert "synthetic-text" not in json.dumps(response)
                if name == "phone.artemis":
                    missing_env = dict(os.environ, JOONS_CONTRACT_PROBE="0",
                                       JOONS_PHONE_ARTEMIS_CMD="joons-phone-no-such-artemis")
                    with subprocess.Popen([BINARY, "serve"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                          encoding="utf-8", env=missing_env, cwd=directory) as missing_proc:
                        missing_id = 0

                        def missing_rpc(method, params, notification=False):
                            nonlocal missing_id
                            message = {"jsonrpc": "2.0", "method": method, "params": params}
                            if not notification:
                                missing_id += 1
                                message["id"] = missing_id
                            missing_proc.stdin.write(json.dumps(message) + "\n")
                            missing_proc.stdin.flush()
                            if not notification:
                                reply = json.loads(missing_proc.stdout.readline())
                                assert reply["id"] == missing_id, reply
                                return reply

                        missing_rpc("initialize", {"protocolVersion": "2025-03-26", "capabilities": {},
                                                   "clientInfo": {"name": "phone-contracts", "version": "1"}})
                        missing_rpc("notifications/initialized", {}, notification=True)
                        missing = missing_rpc("tools/call", {"name": "phone.artemis",
                                                             "arguments": {"args": ["--help"], "confirm": True}})
                        missing_proc.stdin.close()
                        missing_proc.wait(timeout=10)
                    assert "error" not in missing, missing
                    payload = missing["result"]["structuredContent"]
                    assert missing["result"]["isError"] is True
                    assert payload["ok"] is False
                    assert payload["configured"] is False
                    assert payload["error_code"] == "NOT_CONFIGURED"
                    assert "not installed or not on PATH" in payload["error"]
                    assert "JOONS_PHONE_ARTEMIS_CMD" in payload["error"]
                if name == "phone.app_install":
                    assert schema.get("required") == ["args"]
                    assert schema["properties"]["args"]["minItems"] == 1
                    for inputs in ({}, {"args": []}, {"args": [" "]}):
                        result = call({**inputs, "confirm": True})
                        assert result["error"]["code"] == -32602
                arguments = {"serial": "TEST-1"} if "serial" in props else {}
                if name == "phone.screenshot":
                    arguments["include_base64_in_json"] = True
                response = call(arguments)
                if manifest[name].get("metadata_only"):
                    assert "APPROVAL_REQUIRED" in response["error"]["message"], name
                else:
                    assert response["result"]["structuredContent"]["probe"] is True, name
        finally:
            proc.stdin.close()
            proc.wait(timeout=10)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp, socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen()
        check(tmp)
        check(tmp, listener.getsockname()[1])
        listener.settimeout(0.1)
        try:
            conn, _ = listener.accept()
        except socket.timeout:
            pass
        else:
            conn.close()
            raise AssertionError("a remote adb address must not probe a local port")
    print("15 tool schemas and valid/invalid MCP calls passed")
