"""Exercise context-dependent commands in an isolated English Suite window via MCP."""
import json
import sys
from pathlib import Path
from uuid import uuid4

from validator_gui import ROOT, main, wait_for


def building(output):
    """Provide one member of each example classification and one without a class."""
    source = (ROOT / "test-models/ifc-wall-opening.ifc").read_text(encoding="utf-8")
    extra = """#53=IFCCARTESIANPOINT((0.,-1.));
#54=IFCCARTESIANPOINT((0.,6.));
#55=IFCPOLYLINE((#53,#54));
#56=IFCCARTESIANPOINT((4.,-1.));
#57=IFCCARTESIANPOINT((4.,6.));
#58=IFCPOLYLINE((#56,#57));
#59=IFCCARTESIANPOINT((-1.,0.));
#60=IFCCARTESIANPOINT((5.,0.));
#61=IFCPOLYLINE((#59,#60));
#64=IFCGRIDAXIS('1',#55,.T.);
#65=IFCGRIDAXIS('2',#58,.T.);
#66=IFCGRIDAXIS('A',#61,.T.);
#67=IFCGRID('AYvctVUKr0kugbFTf53O9L',$,'Grid',$,$,#9,$,(#64,#65),(#66),$,.RECTANGULAR.);
#70=IFCPROPERTYSINGLEVALUE('IsExternal',$,IFCBOOLEAN(.T.),$);
#71=IFCPROPERTYSET('0YvctVUKr0kugbFTf53O9M',$,'Pset_WallCommon',$,(#70));
#72=IFCRELDEFINESBYPROPERTIES('0YvctVUKr0kugbFTf53O9N',$,$,$,(#103,#110),#71);
"""
    for i, kind in enumerate(("FOOTING PILE WALL SLAB ROOF SLAB STAIR BEAM WINDOW DOOR "
                              "RAILING COVERING PIPESEGMENT CABLESEGMENT FURNISHINGELEMENT FURNITURE").split(), 101):
        guid = f"1YvctVUKr0kugbFTf53{i}"
        attr = {104: ".BASESLAB.", 105: ".ROOF.", 106: ".FLOOR.", 109: "$,$,.WINDOW.,$,$",
                110: "$,$,.DOOR.,$,$", 115: "", 116: ".NOTDEFINED.,$"}.get(i, ".NOTDEFINED.")
        if attr:
            attr = "," + attr
        extra += f"#{i}=IFC{kind}('{guid}',$,'Sample {i}',$,$,#{i+300},#15,${attr});\n"
        extra += f"#{i+100}=IFCCARTESIANPOINT((0.,{(i-100)*0.5},0.));\n"
        extra += f"#{i+200}=IFCAXIS2PLACEMENT3D(#{i+100},#2,#3);\n"
        extra += f"#{i+300}=IFCLOCALPLACEMENT(#9,#{i+200});\n"
    target = output / "building.ifc"
    target.write_text(source.replace("#26=", extra + "#26="), encoding="utf-8")
    return target


class Window:
    def __init__(self, tool, output):
        self.tool = tool
        self.output = output
        self.records = []
        self.product = "validator"
        if self.view()["size"][0] <= 1280 and self.find("Maximize"):
            self.press("Maximize")
            wait_for(lambda: self.find("Restore"), 8)

    def call(self, cmd, **args):
        return self.tool(cmd, args)

    def view(self):
        return self.call("ui_controls")

    def find(self, name, role=None):
        return next((c for c in self.view()["controls"] if c["name"] == name
                     and (role is None or c["role"] == role)), None)

    def product_menu(self, name):
        menu = next(c for c in self.view()["controls"] if c.get("option_count") == 11 and c["bounds"][1] < 40)
        assert self.call("ui_select", index=menu["index"], option=name)["applied"]
        self.product = self.view()["product"]

    def record(self, name, action, result):
        self.records.append(dict(product=self.product, name=name, action=action, result=result))
        (self.output / "context.json").write_text(json.dumps(self.records, indent=2), encoding="utf-8")
        print(self.product, name, action, str(result)[:88], flush=True)

    def press(self, name, role=None, *, test=None, probe=False, path=None, **args):
        if "index" not in args:
            args.update(name=name)
            if role:
                args["role"] = role
        if path:
            args["file_path"] = str(path)
        reply = self.call("ui_press", dry_run=probe, **args)
        assert reply["control"]["name"] == name and reply["answered"] and reply["messages"], reply
        assert bool(reply.get("dry_run")) == probe
        if test:
            self.record(name if test is True else test, "probe" if probe else "applied", reply["messages"][0])
        return reply["messages"][0]

    def tab(self, name):
        self.press(name, "Tab")

    def type(self, name, text):
        self.call("ui_type", name=name, text=text)

    def state(self):
        return self.call("get_state")

    def select(self, *ids):
        self.call("select", ids=list(ids))
        assert set(self.state()["selection"]["elements"]) == set(ids)

    def idle(self):
        wait_for(lambda: not self.view()["validator"]["running"])


def validator(w, model):
    def hit(name, **kw):
        return w.press(name, test=True, **kw)

    w.press("Open", path=model)
    wait_for(lambda: len(w.call("place_model", action="list")["models"]) == 1)
    for name in ("Save", "Save as"):
        path = w.output / (name + ".ifc")
        hit(name, path=path, nth=0)
        wait_for(lambda: path.exists() and path.stat().st_size)
    hit("Optimize IFC", path=w.output / "optimized.ifc")
    wait_for(lambda: (w.output / "optimized.ifc").exists())
    w.tab("Issues")
    w.press("New issue")
    w.press("Sharing and house style")
    connect_local_bcf(w)
    logo = w.output / "logo.svg"
    logo.write_text('<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="8" height="8"/></svg>')
    w.press("Choose logo", path=logo)
    hit("Default")
    w.type("Comment", "Local check")
    hit("Post")
    assert w.find("Post").get("disabled")
    w.tab("Clashes")
    w.select(16, 103)
    hit("Clash selection")
    w.idle()
    w.tab("Work packages")
    w.type("Package name", "Delivery")
    hit("Create package")
    w.press("In review")
    hit("In preparation")
    w.call("ui_select", name="Elements", option_index=1)
    w.select(16)
    hit("Add selection")
    hit("Show package in 3D")
    assert 16 in w.state()["selection"]["elements"]
    hit("Remove selection")
    assert w.find("Show package in 3D").get("disabled")
    w.select(16)
    hit("Mark selection preliminary")
    assert not w.find("Clear replacement").get("disabled")
    w.select(103)
    hit("Mark selection as delivery")
    hit("Clear replacement")
    assert w.find("Clear replacement").get("disabled")
    w.type("Required input or delivery", "Drawings")
    hit("Link input")
    hit("Quantities of the package")
    w.tab("Colours")
    w.select(16)
    hit("Save selection")
    w.tab("Classification")
    w.press("NL-SfB example")
    controls = w.view()["controls"]
    codes = [c["name"].split()[0] for c in controls if c["role"] == "Row"]
    expected = {"16": 101, "17": 102, "21": 103, "22": 16, "13": 104, "27": 105,
                "23": 106, "24": 107, "28": 108, "31": 110, "32": 109, "34": 111,
                "4-": 112, "5-": 113, "6-": 114, "7-": 115, "8-": 116, None: 24}
    assert set(codes + [None]) == expected.keys(), codes
    for code in codes + [None]:
        controls = w.view()["controls"]
        if code:
            row = next(i for i, c in enumerate(controls) if c["role"] == "Row" and c["name"].split()[0] == code)
            select = controls[row+1]
        else:
            select = [c for c in controls if c["name"] == "Select"][-1]
        assert not select.get("disabled"), (code, select)
        message = w.press("Select", index=select["index"], test="Select " + (code or "unclassified"))
        selected = w.state()["selection"]["elements"]
        assert "Select(" in message and selected == [expected[code]], (code, selected)
    row = next(c for c in controls if c["role"] == "Row")
    w.press(row["name"], "Row")
    w.press("↓")
    hit("↑")
    w.tab("Compare")
    w.press("Add model", path=ROOT / "test-models/test-pointcloud.xyz")
    wait_for(lambda: len(w.call("place_model", action="list")["models"]) == 2)
    assert "Cloud(Compare)" in hit("Compare", role="Button", nth=1)
    wait_for(lambda: not w.find("Off").get("disabled"))
    hit("Off")
    hit("Align")
    w.idle()
    w.tab("View")
    view_tools(w)


def view_tools(w):
    def hit(name):
        w.press(name, test=True)

    for name in ("Grid lines", "Grid dimensions"):
        hit(name)
        w.press(name)
    w.select(16)
    if w.product != "validator":
        hit("Select layer")
        w.select(16)
        hit("Isolate")
        w.press("Show all")
        w.select(16)
    w.press("Hide", test=w.product != "validator")
    assert w.state()["hidden_count"]
    hit("Show all")
    assert not w.state()["hidden_count"]
    w.call("section_plane", axis="x", at=1)
    hit("Flip")
    if w.product != "validator":
        w.select(16)
        hit("To selection")
        hit("Fill cut")
        hit("Reset")
    else:
        w.press("Reset")
    for name in ("Clear measurements", "Clear all"):
        w.call("measure_distance", a=[0, 0, 0], b=[1, 0, 0])
        assert w.state()["measurements"]
        hit(name)
        assert not w.state()["measurements"]


def views(w):
    for name in ("View", "PointCloud", "Struct", "Modeller", "Docs", "FM", "GIC"):
        w.product_menu(name)
        if name != "View":
            w.tab("View")
        else:
            w.press("Add", path=ROOT / "test-models/ifc-shared-space-layer.ifc")
            wait_for(lambda: w.find("Save as merged model"))
            for command in ("New", "Save as merged model"):
                assert w.find(command).get("disabled")
                try:
                    reply = w.call("ui_press", name=command, dry_run=True)
                except RuntimeError as err:
                    assert "disabled" in str(err), err
                else:
                    assert not reply["answered"] and not reply["messages"], reply
                w.record(command, "read-only", "blocked")
            w.call("open_file", path=str(w.output / "building.ifc"))
        view_tools(w)


def structure(w):
    import base64
    import struct
    w.product_menu("Struct")
    portal = ROOT / "crates/bim-structural/tests/fixtures/portal_frame.samjson"
    doc = json.loads(portal.read_text(encoding="utf-8"))
    model = doc["models"][0]
    case = model["load_cases"][0]
    model["load_cases"].append(dict(case, id=2, no="LC2", name="Second"))
    result = model["results"][0]
    # SAMR v1, node displacement table, result 1, two nodes and six components.
    nodes = [(1 << 56) + i for i in (2, 3)]
    payload = struct.pack("<4sHHQII2Q12d", b"SAMR", 1, 3, 1, 2, 0, *nodes,
                          0.001, 0.002, *([0.] * 10))
    result["inline"]["node_displacements"] = base64.b64encode(payload).decode()
    result["tables"].append("node_displacements")
    second = dict(result, id=2, no="LC2", name="Second", **{"for": {"case": 2}})
    second["inline"] = {}
    for key, block in result["inline"].items():
        raw = bytearray(base64.b64decode(block))
        struct.pack_into("<Q", raw, 8, 2)
        second["inline"][key] = base64.b64encode(raw).decode()
    model["results"].append(second)
    sam = w.output / "frame.samjson"
    sam.write_text(json.dumps(doc), encoding="utf-8")
    w.call("open_file", path=str(sam))
    for name in ("Axial force N", "Shear force Vy", "Shear force Vz", "Torsion Mx",
                 "Moment My", "Moment Mz", "Deformed shape", "Reactions",
                 "Next result set", "Previous result set", "Loads", "Next case", "Previous case"):
        w.press(name, test=True)
    cube = (ROOT / "test-models/test-cube.vtk").read_text()
    for i in range(2):
        vtk = cube + "\nPOINT_DATA 8\n"
        for field in ("Temperature", "Pressure"):
            vtk += f"SCALARS {field} float 1\nLOOKUP_TABLE default\n"
            vtk += " ".join(str(x + i) for x in range(8)) + "\n"
        (w.output / f"step{i}.vtk").write_text(vtk)
    collection = w.output / "fields.pvd"
    collection.write_text('<VTKFile type="Collection" version="0.1" byte_order="LittleEndian">'
                          '<Collection><DataSet timestep="0" part="0" file="step0.vtk"/>'
                          '<DataSet timestep="1" part="0" file="step1.vtk"/></Collection></VTKFile>')
    w.call("open_file", path=str(collection))
    for name in ("Next field", "Next step", "Previous step", "Previous field"):
        w.press(name, test=True)


def documents(w):
    w.product_menu("Docs")
    folder = w.output / "project"
    folder.mkdir()
    (folder / "wall.ifc").write_bytes((ROOT / "test-models/ifc-wall-opening.ifc").read_bytes())
    w.press("Project folder", path=folder)
    wait_for(lambda: w.find("wall.ifc"))
    w.press("Refresh", test=True)
    w.press("wall.ifc")
    w.select(16)
    w.press("Link to selection", test=True)
    w.press("Save model in project folder", test=True)
    wait_for(lambda: w.find("building.ifcx"), 15)
    if launch:
        (folder / "status.txt").write_text("Local Suite test.", encoding="utf-8")
        w.press("Refresh")
        wait_for(lambda: w.find("status.txt"))
        w.press("status.txt")
    for name in ("Open in its program", "Show in folder"):
        w.press(name, test=True, probe=not launch)
    w.press("wall.ifc")
    w.press("Open in the suite", test=True)
    wait_for(lambda: Path(w.state()["model"]["file"]).name == "wall.ifc", 15)
    w.press("Let go", test=True)
    w.product_menu("FM")
    w.select(16)
    w.type("Name of the sensor", "Room temperature")
    w.press("Add sensor to selection", test=True)
    assert w.find("Hang on selection")


def location(w):
    w.product_menu("GIC")
    w.type("Location", "Delft")
    w.press("Search", test=True)
    wait_for(lambda: not w.find("Load terrain").get("disabled"), 15)
    w.press("100 m")
    w.press("1 m")
    for name in ("Load map", "Load surroundings", "Load terrain"):
        before = len(w.call("place_model", action="list")["models"])
        c = [c for c in w.view()["controls"] if c["name"] == name][-1]
        w.press(name, index=c["index"], test=True)
        def done():
            choices = [c for c in w.view()["controls"] if c["name"] == name]
            return len(choices) >= 2 and not choices[-1].get("disabled")
        wait_for(done, 60)
        assert len(w.call("place_model", action="list")["models"]) > before, (name, w.state()["message"])


def cloud(w):
    w.product_menu("PointCloud")
    source = w.output / f"survey-{uuid4().hex}.xyz"
    with source.open("w") as points:
        for i in range(120):
            for j in range(120):
                points.write(f"{i/50} {j/50} {(i+j)/1000}\n")
    w.call("open_file", path=str(source))

    def ready():
        return not w.find("Export points").get("disabled")

    def export(name, file):
        path = w.output / file
        w.press(name, path=path, test=True)
        wait_for(ready)
        assert path.is_file() and path.stat().st_size, w.state()["message"]

    export("Export points", "points.xyz")
    w.call("section_box", fit="model", enabled=True)
    export("Section drawing", "section.dxf")
    w.call("section_box", enabled=False)
    w.press("Terrain mesh", test=True)
    wait_for(ready)
    assert not w.find("Export mesh").get("disabled"), w.state()["message"]
    export("Export mesh", "surface.obj")
    w.press("Surface mesh", test=True)
    wait_for(ready)
    wait_for(lambda: len(w.call("place_model", action="list")["models"]) == 3, 15)
    w.press("Faces", test=True)
    wait_for(ready)
    wait_for(lambda: len(w.call("place_model", action="list")["models"]) == 4, 15)
    w.press("Closed mesh", test=True)
    w.press("Stop", test=True)
    wait_for(ready)
    assert w.find("Stop").get("disabled")


def modeller(w):
    w.product_menu("Modeller")
    w.press("New")

    def hit(name, **args):
        return w.press(name, test=True, **args)

    def escape():
        w.call("ui_key", key="Escape")

    def point(x, y):
        return w.call("place_model_point", x=x, y=y)

    wait_for(lambda: not w.find("Grid axis").get("disabled"))
    hit("Select")
    w.press("Beam")
    point(0, 0)
    first = point(4, 0)["created"][0]
    second = point(4, 4)["created"][0]
    escape()
    escape()
    hit("Undo")
    hit("Redo")
    w.press("Beam")
    point(-4, 0)
    extension = point(0, 0)["created"][0]
    escape()
    escape()
    for name in ("Butt", "Mitre", "Cut", "End plate", "Butt to profile",
                 "Apart", "Fin plate", "Splice", "Base plate"):
        if name in ("Splice", "Base plate"):
            w.select(extension, first)
        else:
            w.select(first, second)
        hit(name)
        assert w.find("Redo").get("disabled"), name
        w.press("Undo")
    for name in ("Reinforcement", "Stirrups", "Extra bars", "Hairpins"):
        w.select(first)
        hit(name)
        escape()
    w.press("Stair")
    point(-2, -1)
    stair = point(-2, 3)["created"][0]
    escape()
    w.select(stair)
    path = w.output / "stair.oss.json"
    hit("Export straight stair", path=path)
    wait_for(path.exists, 10)
    assert json.loads(path.read_bytes())["stair"]["type"] == "straight"
    escape()
    hit("Grid axis")
    assert not point(-3, -2)["grid_created"]
    assert point(-3, 5)["grid_created"]
    hit("All grid lines")
    hit("Lock")
    w.press("Unlock")
    w.tab("Project")
    w.press("Lock", test="Project / Lock")
    w.press("Unlock")
    escape()
    w.tab("MEP")
    w.select(first, second)
    hit("Align")
    escape()
    w.tab("Draw")
    for name in ("Edit", "Move", "Copy", "Rotate", "Mirror"):
        w.select(first)
        hit(name)
        escape()
        escape()
    w.select(stair)
    hit("Delete")
    w.press("Undo")
    w.tab("Project")
    w.press("Floor plan")
    assert "NewPlan" in w.press("Level 0")
    hit("Section")
    escape()
    w.tab("Draw")
    for name in ("Line", "Polyline", "Circle", "Arc", "Ellipse", "Dimension",
                 "Text", "Level mark", "Trim", "Extend", "Fillet", "Chamfer"):
        hit(name)
        escape()
    hit("Rectangle")
    clicks = w.call("click_drawing", points=[[120, 110], [240, 200]])
    assert "AddShape" in str(clicks), clicks
    escape()
    for name in ("Offset", "Explode"):
        w.call("click_drawing", points=[[180, 110]])
        hit(name)
        escape()
    hit("Standard dimensions")
    escape()
    w.tab("Project")
    w.press("Sheet")
    hit("Booklet")
    pdf = w.output / "booklet.pdf"
    hit("Booklet as PDF", path=pdf)
    wait_for(pdf.exists, 20)
    assert pdf.read_bytes().startswith(b"%PDF-")
    hit("Export sheets")
    escape()


def connect_local_bcf(w):
    from http.server import BaseHTTPRequestHandler, HTTPServer
    from threading import Thread

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path == "/bcf/versions":
                data = {"versions": [{"version_id": "3.0"}]}
            elif self.path == "/bcf/3.0/projects":
                data = [{"project_id": "sample", "name": "Local BCF project"}]
            else:
                self.send_error(404)
                return
            body = json.dumps(data).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

    with HTTPServer(("127.0.0.1", 0), Handler) as server:
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            w.type("https://…", f"http://127.0.0.1:{server.server_port}")
            w.press("Connect", test=True)
            w.idle()
            assert w.find("Local BCF project"), w.view()["validator"]["notice"]
        finally:
            server.shutdown()
            thread.join()


SCENARIOS = {fn.__name__: fn for fn in (validator, views, cloud, structure, modeller, documents, location)}


def run(tool, _, output):
    w = Window(tool, output)
    model = building(output)
    for section in sections:
        if section == "validator":
            validator(w, model)
        else:
            w.call("open_file", path=str(model))
            SCENARIOS[section](w)


if __name__ == "__main__":
    launch = "--launch-external" in sys.argv
    if launch:
        sys.argv.remove("--launch-external")
    sections = sys.argv.pop(2).split(",") if len(sys.argv) > 2 and not sys.argv[2].startswith("-") else ["validator"]
    if not set(sections) <= SCENARIOS.keys():
        raise SystemExit("Available scenarios: " + ", ".join(SCENARIOS))
    main(run)
