"""Windows smoke test for the native Validator through MCP or local API widget clicks.

Run python scripts/validator_gui.py BIN_DIR [MODEL.ifc] [--output NEW_FOLDER] [--api].
The directory must contain the suite and its MCP executable. Each run has a
private profile and a new output directory. Only the test window is closed.
"""
import argparse
import csv
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time
import zipfile

ROOT = Path(__file__).resolve().parents[1]


def wait_for(check, seconds=120):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        value = check()
        if value:
            return value
        time.sleep(0.15)
    raise TimeoutError("Validator did not reach the expected state")


def mcp_client(server):
    seq = 0

    def request(method, **params):
        nonlocal seq
        seq += 1
        body = dict(jsonrpc="2.0", id=seq, method=method, params=params)
        server.stdin.write(json.dumps(body) + "\n")
        server.stdin.flush()
        reply = json.loads(server.stdout.readline())
        if "error" in reply:
            raise RuntimeError(reply["error"])
        return reply["result"]

    def tool(name, args):
        result = request("tools/call", name=name, arguments=args)
        if result.get("isError"):
            raise RuntimeError(result["content"])
        return json.loads(result["content"][-1]["text"])

    request("initialize", protocolVersion="2024-11-05", capabilities={},
            clientInfo={"name": "validator-gui", "version": "1"})
    return tool


def api_client(announcement):
    def tool(name, args):
        body = dict(token=announcement["token"], cmd=name, args=args)
        with socket.create_connection(("127.0.0.1", announcement["port"]), timeout=30) as conn:
            conn.sendall((json.dumps(body) + "\n").encode())
            with conn.makefile("rb") as stream:
                reply = json.loads(stream.readline())
        if not reply["ok"]:
            raise RuntimeError(reply["error"])
        return reply["result"]
    return tool


def exercise(tool, model, output):
    def status():
        return tool("ui_controls", {"filter": "Stop"})["validator"]

    def click(name, path=None, role="Button"):
        args = {"name": name, "role": role}
        if path:
            args["file_path"] = str(path)
        result = tool("ui_press", args)
        assert result["answered"], result
        wait_for(lambda: not status()["running"])
        return status()

    assert status()["models"] == 0
    buttons = {c["name"] for c in tool("ui_controls", {})["controls"] if c["role"] == "Button"}
    assert {"Minimize", "Close", "Open model"} <= buttons and {"Maximize", "Restore"} & buttons
    click("Open model", model)
    wait_for(lambda: status()["models"] == 1)
    for suffix in ("ifc", "ifczip"):
        target = output / ("compact." + suffix)
        click("Optimize IFC", target)
        notice = wait_for(lambda: (n := status()["notice"]) and n["tone"] != "Info" and n)
        assert notice["tone"] == "Success", notice
        assert target.stat().st_size <= model.stat().st_size or suffix == "ifczip"
    with zipfile.ZipFile(output / "compact.ifczip") as archive:
        assert archive.read(model.name) == model.read_bytes()
    ids = ROOT / "assets" / "ids"
    for name in ("NL_BIM_Basis_ILS_v2.ids", "RVB_BIM_Norm_v1.1.ids"):
        assert name in click("Load IDS", ids / name)["ids"]
    assert len(click("Load IDS", ids / name)["ids"]) == 2
    assert click("Check model")["checked_models"] == 1
    broken = output / "invalid.ids"
    broken.write_text("<ids>", encoding="utf-8")
    result = click("Load IDS", broken)
    assert result["notice"]["tone"] == "Error" and result["checked_models"] == 1
    for button, suffix in (("PDF", "pdf"), ("Excel", "xlsx"), ("HTML", "html"),
                           ("CSV", "csv"), ("JSON", "json")):
        path = output / ("checks." + suffix)
        result = click(button, path)
        assert result["notice"]["tone"] == "Success", result
        assert path.stat().st_size > 0
    reports = json.loads((output / "checks.json").read_text(encoding="utf-8"))
    specs = reports[0]["report"]["specifications"]
    assert sum(s["source"] == "ids" for s in specs) == 38
    with (output / "checks.csv").open(encoding="utf-8", newline="") as stream:
        rows = csv.DictReader(stream)
        assert "expected" in rows.fieldnames and "actual" in rows.fieldnames
        assert sum(1 for _ in rows) == sum(max(1, len(s["findings"])) for s in specs)
    with zipfile.ZipFile(output / "checks.xlsx") as xlsx:
        assert xlsx.testzip() is None and "xl/workbook.xml" in xlsx.namelist()
    assert (output / "checks.pdf").read_bytes().startswith(b"%PDF-")
    assert (output / "checks.html").read_text(encoding="utf-8").count("<!DOCTYPE") == 1
    # The independent path must check the same rules without changing the open project.
    request = dict(path=str(model), language="en", reports=[str(output / "headless.json")],
                   ids=[str(ids / f) for f in ("NL_BIM_Basis_ILS_v2.ids", "RVB_BIM_Norm_v1.1.ids")])
    summary = tool("validate_ifc", request)
    other = json.loads((output / "headless.json").read_text(encoding="utf-8"))
    assert other[0]["report"]["specifications"] == specs, "different headless results"
    assert status()["checked_models"] == 1
    rules = output / "sample.rules.json"
    assert click("Save rule set", rules)["notice"]["tone"] == "Success"
    assert json.loads(rules.read_bytes())
    assert len(click("Open rule set", rules)["ids"]) == 2

    click("Issues", role="Tab")
    click("New issue")
    selected = tool("ui_select", {"name": "Priority", "option_index": 1})
    assert selected["applied"]
    bcf = output / "sample.bcfzip"
    assert click("Save BCF", bcf)["notice"]["tone"] == "Success"
    assert zipfile.is_zipfile(bcf)
    assert click("Open BCF", bcf)["notice"]["tone"] != "Error"

    click("Classification", role="Tab")
    click("NL-SfB example")
    classes = output / "classes.json"
    assert click("Export…", classes)["notice"]["tone"] == "Success"
    assert json.loads(classes.read_bytes())
    assert click("Import…", classes)["notice"]["tone"] == "Success"
    before = tool("get_state", {})["model"]
    for suffix in ("ifc", "ifczip"):
        target = output / ("compact." + suffix)
        click("Open", target)
        def loaded():
            active = tool("get_state", {}).get("model") or {}
            return active if active.get("file") and Path(active["file"]) == target else None
        after = wait_for(loaded)
        for key in ("elements", "bounds", "triangles", "vertices", "layers"):
            assert before[key] == after[key], (suffix, key)
    print(f"{len(specs)} rules, {summary['failed']} failed, GUI and headless match, five reports in {output}")


def main(run=exercise):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bin", type=Path)
    parser.add_argument("model", nargs="?", type=Path, default=ROOT / "test-models/ifc-wall-opening.ifc")
    parser.add_argument("--output", type=Path)
    parser.add_argument("--api", action="store_true", help="Use the local API directly instead of MCP")
    args = parser.parse_args()
    model = args.model.resolve(strict=True)
    if args.output:
        output = args.output.resolve()
        output.mkdir(parents=True)
    else:
        output = Path(tempfile.mkdtemp(prefix="validator-reports-"))
    with tempfile.TemporaryDirectory(prefix="validator-profile-", ignore_cleanup_errors=True) as profile:
        env = dict(os.environ, O3V_VIEWER=str((args.bin / "open-3d-viewer.exe").resolve()), APPDATA=profile, O3V_REMOTE="1", O3V_INSTANCE="", O3V_DEV_LABEL="IDS GUI",
                   O3V_DEV_SESSION=str(Path(profile) / "session.txt"))
        with subprocess.Popen([args.bin / "open-3d-viewer.exe", "--product", "validator",
                               "--language", "en"], env=env) as app:
            try:
                marker = Path(profile) / "OpenAEC/Open BIM Suite/remote.json"

                def ready():
                    if app.poll() is not None:
                        raise RuntimeError("Validator exited during startup")
                    try:
                        endpoint = json.loads(marker.read_text(encoding="utf-8"))
                        return endpoint if endpoint["pid"] == app.pid else None
                    except (FileNotFoundError, json.JSONDecodeError):
                        return False

                endpoint = wait_for(ready, 40)
                if args.api:
                    run(api_client(endpoint), model, output)
                    return
                with subprocess.Popen([args.bin / "open-3d-viewer-mcp.exe"], env=env,
                                      stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                      text=True, encoding="utf-8") as server:
                    try:
                        run(mcp_client(server), model, output)
                    finally:
                        server.terminate()
            finally:
                app.terminate()


if __name__ == "__main__":
    main()
