"""Check every Phone MCP input contract without invoking device programs."""
import json
import os
from pathlib import Path
import subprocess


ROOT = Path(__file__).resolve().parents[1]
BINARY = Path(os.environ.get("PHONE_TEST_BINARY", ROOT / "target" / "release" / ("joons-phone.exe" if os.name == "nt" else "joons-phone")))
SERIAL_TOOLS = {
    "phone.status", "phone.screenshot", "phone.tap", "phone.swipe",
    "phone.type", "phone.app_launch", "phone.app_install", "phone.file_push",
    "phone.file_pull",
}


def main():
    env = dict(os.environ, JOONS_CONTRACT_PROBE="1")
    with subprocess.Popen([BINARY, "serve"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          encoding="utf-8", env=env) as proc:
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
    print("15 tool schemas and valid/invalid MCP calls passed")


if __name__ == "__main__":
    main()
