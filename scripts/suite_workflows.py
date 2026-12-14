"""Round-trip real models through the native Suite. Use a disposable English window."""
import argparse
import csv
import json
from pathlib import Path
import sys
import time
import xml.etree.ElementTree as ET
import zipfile
from collections import Counter

from suite_context_gui import Window
from validator_gui import ROOT, main, wait_for


class Workflow(Window):
    def ready(self):
        return wait_for(lambda: (v := self.view()["validator"]) and not v["running"]
                        and not v["reporting"] and v)

    def opened(self, path, add=False):
        before = len(self.call("place_model")["models"]) if add else 0
        self.press("Add model" if add else "Open", "Button", path=path)
        def loaded():
            models = self.call("place_model")["models"]
            return len(models) == before + 1 and models[-1]["file"] == path.name
        wait_for(loaded)
        print("Loaded", path.name, self.state()["model"]["elements"], flush=True)

    def export(self, button, filename):
        path = self.output / filename
        assert not path.exists()
        self.press(button, "Button", path=path)
        if self.product == "validator":
            notice = self.ready()["notice"]
            assert not notice or notice["tone"] != "Error", notice
        wait_for(lambda: path.is_file() and path.stat().st_size, 30)
        return path

    def choice(self, name, value):
        assert self.call("ui_select", name=name, option=value)["applied"]
        assert self.find(name, "ComboBox")["value"] == value

    def issues(self):
        return self.call("collab_issue", action="list")["issues"]

    def check(self, count):
        self.press("Check model", "Button")
        state = self.ready()
        assert state["checked_models"] == count, state

    def finding(self, code, number=0):
        self.press("Rule: " + code, "Row", nth=number)
        def row():
            return next((c for c in self.view()["controls"] if c["role"] == "Row"
                         and c["name"].startswith("Element: ")), None)
        element = row()
        if not element:
            rows = [c for c in self.view()["controls"] if c["role"] == "Row"]
            start = [i for i, c in enumerate(rows) if c["name"] == "Rule: " + code][number]
            group = rows[start + 1]
            assert not group["name"].startswith("Rule:"), group
            self.press(group["name"], index=group["index"])
            element = row()
        assert element, code
        self.press(element["name"], index=element["index"])
        return self.state()["selection"]


def report_checks(w, models):
    import fitz
    import openpyxl
    data = json.loads(w.export("JSON", "report.json").read_bytes())
    assert [r["model"] for r in data] == [m.name for m in models]
    rules, findings, csv_rows = [], [], []
    for path, model in zip(models, data):
        specs = model["report"]["specifications"]
        assert sum(s["source"] == "ids" for s in specs) == 38
        print(path.name, Counter(s["status"] for s in specs), flush=True)
        for s in specs:
            code = s.get("identifier") or ""
            rules.append((path.name, code, s["failed_count"]))
            for f in s["findings"]:
                findings.append((path.name, code, str(f["express_id"]), f.get("global_id") or ""))
            csv_rows.extend((path.name, code, str(f["express_id"]) if f else "",
                             (f.get("global_id") or "") if f else "") for f in s["findings"] or [None])
    with w.export("CSV", "report.csv").open("r", encoding="utf-8-sig", newline="") as stream:
        actual = [(r["model"], r["code"], r["express_id"], r["global_id"]) for r in csv.DictReader(stream)]
        assert Counter(actual) == Counter(csv_rows), (len(actual), len(csv_rows))
    book = openpyxl.load_workbook(w.export("Excel", "report.xlsx"), read_only=True)
    try:
        actual_rules = [(r[0], r[1] or "", r[5]) for r in book["Rules"].iter_rows(min_row=3, values_only=True)]
        actual = [(r[0], r[1] or "", str(r[8]), r[6] or "") for r in book["Findings"].iter_rows(min_row=3, values_only=True)]
        assert Counter(actual_rules) == Counter(rules), (len(actual_rules), len(rules))
        assert Counter(actual) == Counter(findings), (len(actual), len(findings))
    finally:
        book.close()
    html = w.export("HTML", "report.html").read_text(encoding="utf-8")
    assert html.count("<!DOCTYPE") == 1 and all(m.name in html for m in models)
    before = w.state()
    with fitz.open(w.export("PDF", "report.pdf")) as pdf:
        text = "\n".join(page.get_text() for page in pdf)
        assert len(pdf) > 1 and "BIM-ILS" in text and "RVB" in text
        assert all(m.name in text for m in models)
        print("PDF pages", len(pdf), "rules", len(rules), "findings", len(findings), flush=True)
    assert w.state()["selection"] == before["selection"]
    return data


def validator(w, models):
    for i, path in enumerate(models):
        w.opened(path, add=i > 0)
    for ids in ("NL_BIM_Basis_ILS_v2.ids", "RVB_BIM_Norm_v1.1.ids"):
        w.press("Load IDS", path=ROOT / "assets/ids" / ids)
        assert ids in w.ready()["ids"]
    w.check(len(models))
    selection = w.finding("BIM-ILS-3.4")
    assert selection and not w.state()["hidden_count"]
    guid = selection["properties"]["GlobalId"]
    w.press("Isolate: show only what you click", "Switch")
    assert w.state()["hidden_count"]
    assert not w.finding("BIM-ILS-3.3")
    assert not w.state()["hidden_count"]
    assert "no geometry" in w.ready()["notice"]["message"]
    w.press("Isolate: show only what you click", "Switch")
    assert w.finding("BIM-ILS-3.4")["properties"]["GlobalId"] == guid
    results = report_checks(w, models)
    assert guid in {f["global_id"] for s in results[0]["report"]["specifications"]
                    if s["identifier"] == "BIM-ILS-3.4" for f in s["findings"]}
    if len(models) > 1:
        selected = w.finding("BIM-ILS-3.4", 1)
        guid = selected["properties"]["GlobalId"]
        assert guid in {f["global_id"] for s in results[1]["report"]["specifications"]
                        if s["identifier"] == "BIM-ILS-3.4" for f in s["findings"]}
    w.press("New issue")
    wait_for(lambda: w.issues()[0]["snapshot"])
    w.type("Title", "Review A & B")
    w.type("Description", "Check <joint> Ø12 & position")
    w.type("Assigned to", "Coordination")
    w.type("Due (YYYY-MM-DD)", "2027-01-21")
    w.type("Labels, with commas", "Delivery, Detail")
    w.choice("Priority", "High")
    w.type("Comment", "Check joint clearance")
    w.press("Post")
    archive = w.export("Save BCF", "review.bcfzip")
    issue = w.issues()[0]
    assert issue["comments"] == 1 and issue["priority"] == "High"
    with zipfile.ZipFile(archive) as z:
        camera = ET.fromstring(z.read(next(n for n in z.namelist() if n.endswith(".bcfv"))))
        assert guid in [c.get("IfcGuid") for c in camera.findall(".//Component")]
        assert z.read(next(n for n in z.namelist() if n.endswith(".png"))).startswith(b"\x89PNG")
    w.press("Remove issue")
    assert not w.issues()
    w.call("select", clear=True)
    w.press("Open BCF", path=archive)
    assert w.issues() == [issue], w.issues()
    w.press("Issue: Review A & B", "Row")
    assert w.find("Description")["value"] == "Check <joint> Ø12 & position"
    assert w.state()["selection"]["properties"]["GlobalId"] == guid
    failed = sum(s["status"] == "failed" for r in results for s in r["report"]["specifications"])
    w.tab("Checks")
    w.press("Make issues")
    issues = w.issues()
    assert len(issues) == failed + 1, (len(issues), failed)
    original = issues[1]
    w.press("Issue: " + original["title"], "Row")
    w.type("Title", "Reviewed item")
    w.type("Comment", "Keep this decision")
    w.press("Post")
    w.choice("Priority", "Critical")
    w.press("BCF 3.0", "CheckBox")
    all_issues = w.export("Save BCF", "all.bcfzip")
    w.press("Remove issue")
    w.press("Open BCF", path=all_issues)
    w.tab("Checks")
    w.check(len(models))
    w.press("Make issues")
    reviewed = {i["guid"]: i for i in w.issues()}
    assert len(reviewed) == len(w.issues()) == failed + 1
    edited = reviewed[original["guid"]]
    assert edited["title"] == "Reviewed item" and edited["comments"] == 1 and edited["priority"] == "Critical"
    print("BCF restored", len(reviewed), "issues, no duplicates", flush=True)


def coordination(w, models):
    assert len(models) == 2, "Supply the other model with --add"
    w.opened(models[0])
    w.opened(models[1], True)
    w.press("New issue")
    wait_for(lambda: w.issues()[0]["snapshot"])
    w.type("Labels, with commas", "Design")
    w.type("Comment", "Unsent draft")
    w.tab("Clashes")
    w.press("Find clashes", "Button", nth=0)
    w.ready()
    result = w.call("collab_clashes", action="list", limit=2)
    print("Clashes", result["total"], flush=True)
    first, second = result["clashes"]
    def verify(clash):
        assert w.call("collab_state")["picked_clash"] == clash["index"]
        assert set(w.state()["selection"]["elements"]) == {clash["a"], clash["b"]}
        box = w.call("section_box")
        assert box["enabled"] and all(n > 0 for n in box["world_bounds"]["size"])
        return box
    box = verify(first)
    w.press("Next clash")
    verify(second)
    w.press("Previous clash")
    verify(first)
    for name in ("Accept", "Reject"):
        w.press(name)
        assert w.call("collab_clashes", action="list", limit=1)["clashes"][0]["decision"] == name.lower() + "ed"
    w.press("Make issue")
    wait_for(lambda: w.issues()[-1]["snapshot"])
    issue = w.issues()[-1]
    assert issue["type"] == "Clash" and issue["elements"] == 2 and not issue["labels"]
    for field in ("Labels, with commas", "Comment"):
        assert not w.find(field, "TextField").get("value")
    archive = w.export("Save BCF", "clash.bcfzip")
    with zipfile.ZipFile(archive) as z:
        camera = ET.fromstring(z.read(next(n for n in z.namelist()
                                           if issue["guid"] in n and n.endswith(".bcfv"))))
        assert len(camera.findall(".//ClippingPlane")) == 6
        assert len(camera.findall(".//Selection/Component")) == 2
    w.press("Remove issue")
    w.tab("Compare")
    w.press("Compare", "Button")
    row = next(c for c in w.view()["controls"] if c["name"].startswith("Element: "))
    w.press(row["name"], index=row["index"])
    props = w.state()["selection"]["properties"]
    assert props["Name"] in row["name"] and props["SourceModel"] == models[1].name
    assert not w.call("section_box")["enabled"] and w.call("collab_state")["picked_clash"] is None
    w.press("Open BCF", path=archive)
    w.press("Issue: " + issue["title"], "Row")
    assert set(w.state()["selection"]["elements"]) == {first["a"], first["b"]}
    restored = w.call("section_box")
    assert restored["enabled"]
    for key in ("min", "max"):
        assert all(abs(a - b) < 0.001 for a, b in zip(restored[key], box[key])), (restored, box)
    print("Comparison and clash BCF restored", issue["guid"], flush=True)
    w.tab("Clashes")
    w.press("Make issues")
    generated = [t["guid"] for t in w.issues()]
    assert len(set(generated)) == len(generated) > 2
    w.tab("Clashes")
    w.press("Make issues")
    assert [t["guid"] for t in w.issues()] == generated
    print("Repeated clash generation kept", len(generated), "topics", flush=True)

def design(w, models):
    import fitz

    def point(x, y):
        return w.call("place_model_point", x=x, y=y)

    def escape():
        w.call("ui_key", key="Escape")

    w.product_menu("Modeller")
    w.press("New")
    wait_for(lambda: not w.find("Beam").get("disabled"))
    w.press("Beam")
    point(0, 0)
    assert point(4, 0)["snap"] == "Ortho"
    assert len(point(4, 4)["created"]) == 2  # member and connection
    escape()
    escape()
    w.press("Wall")
    point(0, 0)
    wall = point(4, 0)["created"][0]
    escape()
    escape()
    elements = w.call("find_elements")["elements"]
    assert Counter(e["layer"] for e in elements) == {"IfcBeam": 2, "IfcWall": 1}
    w.press("Undo")
    assert w.state()["model"]["elements"] == 2
    w.press("Redo")
    assert w.state()["model"]["elements"] == 3
    w.press("Grid axis")
    point(-3, -2)
    assert point(-3, 5)["grid_created"]
    escape()
    grid = w.call("get_project_info")["grids"]
    assert grid[0]["a"] == [-3, -2, 0] and grid[0]["b"] == [-3, 5, 0]
    w.tab("Project")
    if not w.call("open_drawing")["drawings"]:
        w.press("Floor plan")
        w.press("Level 0")
    else:
        w.call("open_drawing", name="Level 0")
    w.tab("Draw")
    w.press("Rectangle")
    w.call("click_drawing", points=[[120, 110], [240, 200]])
    escape()
    w.tab("Project")
    w.press("Sheet")
    drawings = w.call("open_drawing")["drawings"]
    assert [d["kind"] for d in drawings] == ["plan", "sheet"], drawings
    with fitz.open(w.export("Booklet as PDF", "booklet.pdf")) as pdf:
        assert len(pdf) == 1 and pdf[0].rect.width > pdf[0].rect.height
    path = w.export("Save", "design.ifcx")
    attrs = [node.get("attributes", {}) for node in json.loads(path.read_bytes())["data"]]
    plan = next(a["o3v::view::plan"] for a in attrs if "o3v::view::plan" in a)
    assert plan["shapes"] == [["rectangle", 0, 4]]
    before = w.state()["model"]
    w.call("open_file", path=str(path))
    for k in ("bounds", "triangles", "elements"):
        assert w.state()["model"][k] == before[k]
    assert w.call("get_project_info")["grids"] == grid
    assert w.call("find_elements")["elements"] == elements
    assert w.call("open_drawing")["drawings"] == drawings
    for d in drawings:
        assert w.call("open_drawing", name=d["name"])["opened"] == d["name"]
    print("Reopened beams, wall, grid, plan and sheet", flush=True)
    w.product_menu("IFCX")
    w.press("Table")
    assert w.find("Table")["checked"] and w.find("10")
    w.press("Relations")
    assert any(c["name"].startswith("IfcRelContainedInSpatialStructure ") for c in w.view()["controls"])
    w.product_menu("View")
    w.press("3D", nth=0)
    w.select(wall)
    assert not w.find("Height (m)") and w.find("Save as")["disabled"]
    w.press("Isolate")
    assert w.state()["hidden_count"] == 2
    w.press("Show all")
    assert w.state()["hidden_count"] == 0
    w.select(wall)
    w.press("Section box")
    w.press("To selection")
    cut = w.call("section_box")["world_bounds"]
    assert cut["center"] == [2, 0, 1.5] and 0.2 <= cut["size"][1] < 0.3
    w.press("Reset")
    assert w.call("section_box")["world_bounds"]["size"][1] >= 4
    print("IFCX relations and read-only 3D isolation verified", flush=True)

def operations(w, models):
    w.opened(models[0])
    element = next(e for e in w.call("find_elements", details=True, limit=10)["elements"]
                   if e["properties"].get("GlobalId") and e["properties"].get("Name"))
    guid = element["properties"]["GlobalId"]
    w.product_menu("Docs")
    folder = w.output / "project"
    folder.mkdir()
    (folder / "details.txt").write_text("Detail A", encoding="utf-8")

    def attach():
        w.press("Project folder", path=folder)
        wait_for(lambda: w.find("details.txt"))
        w.press("details.txt")

    attach()
    w.select(element["id"])
    w.press("Link to selection", nth=0)
    record = next((folder / "_openaec/docs").glob("*.ifcx"))
    link = json.loads(record.read_bytes())["data"][0]["attributes"]["openaec::document"]
    assert link["file"] == "details.txt" and link["elements"][0]["key"] == guid
    w.press("Let go", nth=0)
    w.call("select", clear=True)
    attach()
    w.press(link["elements"][0]["name"])
    assert w.state()["selection"]["properties"]["GlobalId"] == guid
    print("Document link restored", guid, flush=True)
    w.product_menu("FM")
    w.select(element["id"])
    w.type("Name of the sensor", "Room temperature")
    w.press("Add sensor to selection")
    w.type("Value", "21.5")
    w.type("Time (empty: now)", "2026-10-10T10:00:00Z")
    w.press("Add", "Button", nth=1)
    w.press("File")
    project = w.output / "room.project.ifcx"
    w.press("Save project", "Link", path=project)
    wait_for(lambda: project.exists() and project.stat().st_size)
    sensor, = json.loads(project.read_bytes())["data"][0]["attributes"]["openaec::project"]["fm"]["sensors"]
    assert sensor["element"] == guid and sensor["readings"] == [{"at": "2026-10-10T10:00:00Z", "value": 21.5}]
    w.call("ui_key", key="Escape")
    w.press("Remove")
    w.call("select", clear=True)
    w.press("Open", "Button", path=project)
    name = "Sensor: Room temperature"
    row = wait_for(lambda: w.find(name, "Row"), 20)
    assert row["value"].startswith("21.5"), row
    if row.get("selected"):
        w.press(name, "Row")
    w.press(name, "Row")
    assert w.state()["selection"]["properties"]["GlobalId"] == guid
    print("FM reading and object restored", guid, flush=True)

def analysis(w, models):
    from suite_context_gui import structure

    class Analysis(Workflow):
        def press(self, name, *args, **kwargs):
            if kwargs.get("test"):
                wait_for(lambda: self.find(name), 8)
            return super().press(name, *args, **kwargs)

        def record(self, name, action, result):
            super().record(name, action, result)
            message = self.state()["message"]
            print(message, flush=True)
            if name in ("Moment My", "Next field", "Next step", "Previous step", "Previous field"):
                path = self.output / (name.replace(" ", "-") + ".png")
                self.call("screenshot", area="window", max_size=1400, save_to=str(path))
                assert path.stat().st_size > 10000
            if name in ("Next field", "Next step", "Previous step", "Previous field"):
                values = {c.get("value") for c in self.view()["controls"] if c["role"] == "ComboBox"}
                channel = "Temperature" if name == "Previous field" else "Pressure"
                step = "t = 1" if name == "Next step" else "t = 0"
                assert {channel, step} <= values, values
            if name == "Moment My":
                assert self.find(name)["checked"]
                counts = self.call("list_structural")["parts"][0]["counts"]
                assert (counts["nodes"], counts["members"], counts["supports"]) == (4, 3, 2)
                assert counts["result_sets"] == counts["load_cases"] == 2
                member = self.call("get_structural_element", id=5)
                assert member["geometry"] == "line" and member["bounds"]["size"] == [0, 0, 4]
                assert member["section"]["start"]["name"] == "HEB 200"
                self.call("select", ids=[5])
                assert self.state()["selection"]["structural"] == [5]
            elif name in ("Next result set", "Next case"):
                assert "Second" in message, message
            elif name in ("Previous result set", "Previous case"):
                assert "Second" not in message and "LC1" in message, message

    structure(Analysis(w.tool, w.output))
    assert (w.output / "Next-step.png").read_bytes() != (w.output / "Next-field.png").read_bytes()

def survey(w, models):
    from suite_context_gui import cloud
    cloud(w)
    source = next(w.output.glob("survey-*.xyz"))
    points = w.output / "points.xyz"
    def coords(path):
        return Counter(tuple(map(float, s.split())) for s in path.read_text().splitlines())
    assert coords(source) == coords(points)
    section = (w.output / "section.dxf").read_text().splitlines()
    assert "ENTITIES" in section and section.count("POINT") > 1000 and "EOF" in section
    obj = w.output / "surface.obj"
    faces = [row for row in obj.read_text().splitlines() if row.startswith("f ")]
    assert len(faces) == 119 * 119 * 2
    for path, key, total in ((points, "points", 14400), (obj, "triangles", len(faces))):
        model = w.call("open_file", path=str(path))
        assert model[key] == total, model
        assert model["bounds"]["size"] == [2.38, 2.38, 0.238], model["bounds"]
        print("Reopened", path.name, total, key, flush=True)

def location(w, models):
    from suite_context_gui import location as load
    load(w)
    sources = w.call("place_model")["models"]
    print([(s["file"], s.get("bounds")) for s in sources], flush=True)
    assert len(sources) >= 3 and w.state()["model"]["triangles"] > 100
    assert min(w.state()["model"]["bounds"]["size"]) > 0

def library(w, models):
    w.product_menu("Modeller")
    w.press("New")
    w.product_menu("Library")
    w.press("Project")
    w.press("Materials", "Row")
    w.press("+ Material")
    name = "Workflow finish"
    w.type("English", name)
    w.type("Grade", "C28/35")
    key = w.find(name)["value"]

    def saved(file, grade):
        path = w.export("Save", file)
        nodes = json.loads(path.read_bytes())["data"]
        materials = [node.get("attributes", {}).get("openaec::material", {}) for node in nodes]
        match, = [m for m in materials if m.get("key") == key]
        assert match["names"]["en"] == name and match["grade"] == grade
        return path

    path = saved("empty.ifcx", "C28/35")
    w.type("English", "Unsaved change")
    w.call("open_file", path=str(path))
    w.product_menu("Library")
    w.press("Project")
    w.press("Materials", "Row")
    w.press(name)
    w.type("Grade", "C30/37")
    saved("regraded.ifcx", "C30/37")
    print("Reopened material and saved grade change before adding geometry", flush=True)

def planner(w, models):
    import subprocess
    w.product_menu("Planner")
    marker = wait_for(lambda: next(profile.rglob("DevToolsActivePort"), None), 20)
    port = int(marker.read_text().splitlines()[0])
    with subprocess.Popen(["node", str(options.browser_mcp), "--cdp-endpoint", f"http://127.0.0.1:{port}",
                           "--output-dir", str(w.output)], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          text=True, encoding="utf-8") as server:
        seq = 0
        refreshing = False

        def request(method, **params):
            nonlocal seq
            seq += 1
            server.stdin.write(json.dumps(dict(jsonrpc="2.0", id=seq, method=method, params=params)) + "\n")
            server.stdin.flush()
            while True:
                answer = json.loads(server.stdout.readline())
                if answer.get("id") == seq:
                    assert "error" not in answer, answer.get("error")
                    return answer["result"]

        def browser(name, **args):
            result = request("tools/call", name="browser_" + name, arguments=args)
            text = "\n".join(c.get("text", "") for c in result["content"])
            if name == "snapshot" and refreshing and '"beforeunload" dialog' in text:
                # The sample is back at its original row count in this disposable profile.
                browser("handle_dialog", accept=True)
                return ""
            assert not result.get("isError"), result["content"]
            return text

        try:
            request("initialize", protocolVersion="2024-11-05", capabilities={},
                    clientInfo={"name": "suite-workflows", "version": "1"})
            time.sleep(3)
            print(browser("tabs", action="list"), flush=True)
            import re
            def click(label, snapshot):
                ref = re.search(r'button "' + re.escape(label) + r'"[^\n]*?\[ref=([^\]]+)\]', snapshot)
                assert ref, label
                return browser("click", target=ref[1], element=label)
            def loaded():
                current = browser("snapshot")
                if 'button "Decline"' in current:
                    click("Decline", current)
                elif 'button "Skip"' in current:
                    click("Skip", current)
                elif 'gridcell "Handover inspection"' in current:
                    return current

            wait_for(loaded, 30)
            time.sleep(1)
            before = wait_for(loaded, 30)
            count = before.count("- row ")
            assert count > 10
            click("New task at the bottom of the list", before)
            after = wait_for(loaded, 20)
            (w.output / "after.txt").write_text(after, encoding="utf-8")
            assert after.count("- row ") == count + 1, (count, after.count("- row "))
            click("Undo (Ctrl+Z)", after)
            undone = browser("snapshot")
            assert undone.count("- row ") == count
            click("Redo (Ctrl+Y)", undone)
            assert browser("snapshot").count("- row ") == count + 1
            click("Undo (Ctrl+Z)", browser("snapshot"))
            assert browser("snapshot").count("- row ") == count
            refreshing = True
            w.press("Refresh")
            time.sleep(1)
            assert wait_for(loaded, 30).count("- row ") == count
            print("Planner rows, create / undo / redo / undo", count, count + 1, count, count + 1, count)
        finally:
            server.terminate()

def run(tool, model, output):
    w = Workflow(tool, output)
    paths = [model] + [path.resolve(strict=True) for path in options.add]
    workflows[options.workflow](w, paths)
    (output / "passed.txt").write_text(options.workflow, encoding="utf-8")


workflows = {f.__name__: f for f in (
    validator, coordination, design, operations, analysis, survey, location, library, planner
)}

if __name__ == "__main__":
    parser = argparse.ArgumentParser(add_help=False)
    parser.add_argument("--workflow", choices=workflows, default="validator")
    parser.add_argument("--add", action="append", type=Path, default=[])
    parser.add_argument("--browser-mcp", type=Path)
    options, rest = parser.parse_known_args()
    sys.argv[1:] = rest
    if options.workflow == "planner":
        import os
        import tempfile
        if not options.browser_mcp:
            parser.error("Planner requires --browser-mcp pointing to the browser MCP CLI")
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as temp:
            profile = Path(temp)
            os.environ["WEBVIEW2_USER_DATA_FOLDER"] = temp
            os.environ["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = (
                "--remote-debugging-port=0 --remote-debugging-address=127.0.0.1")
            main(run)
    else:
        main(run)
