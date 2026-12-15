"""GUI checks for model placement, classification, source identity and wall joins.

Run from the repository with python scripts/project_workflows.py BIN MODEL
--add OTHER --workflow federation. Each run uses its own English Suite profile.
"""
import argparse
import hashlib
import json
import math
from pathlib import Path
import sys
import time
from uuid import UUID, uuid4

from suite_workflows import Workflow
from validator_gui import ROOT, main, wait_for


def submit(w, name, value):
    result = w.call("ui_type", name=name, text=str(value), submit=True)
    assert result["answered"], (name, value)


def entries(w):
    return w.call("place_model")["models"]


def federation(w, models):
    first, second = models
    before = [hashlib.sha256(path.read_bytes()).digest() for path in models]
    w.opened(first)
    w.opened(second, True)
    w.press("Pick model " + second.name)
    view = w.state()["camera"]["view_direction"]
    for field, value in (("Zero point · Discipline", "Structure"), ("Zero point · Party", "Team 2"),
                         ("Model moved (m) X", "21.735"), ("Model moved (m) Y", "-19.022"),
                         ("Model moved (m) Z", 2), ("Model turned (°)", "12.5"),
                         ("Zero point in model (m) X", 42), ("Zero point in model (m) Y", 3),
                         ("Zero point in model (m) Z", -2)):
        submit(w, field, value)
    placed = entries(w)[1]
    assert placed["moved"] == [21.735, -19.022, 2] and placed["turned"] == 12.5, placed
    assert placed["zero"] == [42, 3, -2] and placed["party"] == "Team 2" and placed["discipline"] == "Structure"
    assert w.state()["camera"]["view_direction"] == view
    print("Committed all origin fields", placed, flush=True)

    w.product_menu("View")
    try:
        w.call("place_model", action="set", model=1, moved=[5, 6, 7])
    except RuntimeError as err:
        assert "read-only" in str(err)
    else:
        raise AssertionError("Viewer changed placement")
    assert entries(w)[1] == placed
    w.product_menu("Validator")
    w.press("Show " + second.name, "CheckBox")
    w.opened(first, True)
    w.call("place_model", action="set", model=2, moved=[5, 6, 7], turned=52)
    saved = entries(w)
    assert not saved[1]["visible"] and saved[2]["moved"] != saved[0]["moved"]
    w.tab("Classification")
    w.press("NL-SfB example")
    w.press("New issue")
    wait_for(lambda: w.issues() and w.issues()[0]["snapshot"])
    w.type("Title", "Federation review")
    topic = w.issues()[0]
    path = w.output / "federation.project.ifcx"
    w.press("File")
    w.press("Save as federated project", "Link", path=path)
    wait_for(lambda: path.exists() and path.stat().st_size)
    data = json.loads(path.read_bytes())["data"][0]["attributes"]["openaec::project"]
    assert len(data["models"]) == 3 and data["bcf"] and data["rules"]["classifications"]
    for source, original in zip(data["models"], [first, second, first]):
        assert (path.parent / source["path"]).resolve() == original
    w.call("ui_key", key="Escape")
    w.press("Remove issue")
    w.call("collab_classification", action="remove", index=0)
    w.call("open_file", path=str(path))
    assert entries(w) == saved, entries(w)
    assert w.issues() == [topic]
    assert w.call("collab_classification", action="list")["classifications"][0]["name"] == "NL-SfB"
    print("Three placements, hidden source, BCF and classification restored", flush=True)
    copy = w.output / ("revision" + second.suffix)
    copy.write_bytes(second.read_bytes())
    w.call("place_model", action="replace", model=1, path=str(copy))
    assert entries(w)[1] == dict(saved[1], file=copy.name), entries(w)
    w.call("place_model", action="remove", model=2)
    assert len(entries(w)) == 2 and entries(w)[0] == saved[0]
    assert [hashlib.sha256(path.read_bytes()).digest() for path in models] == before
    print("Revision and removal preserved the other placements and source files", flush=True)


def walls(w, _):
    w.product_menu("Modeller")
    w.press("New")

    def draw(start, end):
        w.press("Wall")
        for x, y in (start, end):
            point = w.call("place_model_point", x=x, y=y)
        for _ in range(2):
            w.call("ui_key", key="Escape")
        return point["created"][0]

    def wall(id):
        element = w.call("get_element", id=id)
        assert element["closed"] and element["properties"]["Base element"] == "Planar"
        return element

    def volume(id):
        return float(wall(id)["properties"]["Volume"].split()[0])

    def nodes(path):
        return [n for n in json.loads(path.read_bytes())["data"] if "openaec::element" in n.get("attributes", {})]

    first = draw((0, 0), (10, 0))
    second = draw((5, -2), (5, 3))
    assert (volume(first), volume(second)) == (6, 2.88)
    initial = w.export("Save", "crossing.ifcx")
    paths = {n["path"] for n in nodes(initial)}
    assert len(paths) == 2 and all(UUID(path) for path in paths)
    print("Crossing wall volumes", volume(first), volume(second), flush=True)
    w.select(second)
    submit(w, "Height (m)", 1)
    assert volume(second) == 0.96
    edited = w.export("Save", "lower.ifcx")
    assert {n["path"] for n in nodes(edited)} == paths
    # Give the imported element a path unrelated to any generated id.
    doc = json.loads(edited.read_bytes())
    path = next(n["path"] for n in nodes(edited) if str(n["attributes"]["bsi::ifc::prop::id"]) == str(second))
    custom = str(uuid4())
    imported = w.output / "received.ifcx"
    imported.write_text(json.dumps(doc).replace(path, custom), encoding="utf-8")
    w.call("open_file", path=str(imported))
    assert volume(second) == 0.96
    w.select(second)
    submit(w, "Height (m)", 2)
    assert volume(second) == 1.92
    final = w.export("Save", "renamed.ifcx")
    assert {n["path"] for n in nodes(final)} == (paths - {path}) | {custom}
    w.call("open_file", path=str(final))
    assert volume(first) == 6 and volume(second) == 1.92
    print("Edited wall retained its incoming path", custom, flush=True)


def classification(w, models):
    first, second = models
    w.opened(first)
    w.opened(second, True)
    w.tab("Classification")
    w.press("NL-SfB example")
    w.tab("Checks")
    w.press("Load IDS", path=ROOT / "assets/ids/NL_BIM_Basis_ILS_v2.ids")
    w.check(2)

    def rules():
        return [c["name"] for c in w.view()["controls"] if c["name"].startswith("Rule: ")]

    def reports(name):
        return [m["report"]["specifications"] for m in json.loads(w.export("JSON", name).read_bytes())]

    menu = "Findings by class"
    all_rules = rules()
    before = reports("all.json")
    for index, (path, specs) in enumerate(zip(models, before, strict=True)):
        gui_ids = [s for s in specs if s["source"] == "ids"]
        assert len(gui_ids) == 12, (path, len(gui_ids))
        out = w.output / f"headless-{index}.json"
        w.call("validate_ifc", path=str(path), language="en",
               ids=[str(ROOT / "assets/ids/NL_BIM_Basis_ILS_v2.ids")], reports=[str(out)])
        headless = json.loads(out.read_bytes())[0]["report"]["specifications"]
        assert [s for s in headless if s["source"] == "ids"] == gui_ids
        print(path.name, len(gui_ids), "IDS specifications agree across GUI and headless", flush=True)
    assert all_rules.count("Rule: BIM-ILS-3.6") == 2
    for label, external, source in [("22 Binnenwanden", "false", first), ("21 Buitenwanden", "true", second)]:
        w.choice(menu, "NL-SfB · " + label)
        assert rules().count("Rule: BIM-ILS-3.6") == 1
        props = w.finding("BIM-ILS-3.6")["properties"]
        assert props["SourceModel"] == source.name and props["IsExternal"] == external, props
        print(label, source.name, props["GlobalId"], flush=True)
    w.choice(menu, "NL-SfB · 16 Funderingsconstructies")
    assert not rules()
    assert reports("filtered.json") == before
    w.choice(menu, "All classes")
    assert rules() == all_rules
    w.choice(menu, "NL-SfB · 22 Binnenwanden")
    w.check(2)
    assert w.find(menu)["value"] == "All classes" and rules() == all_rules
    print("Recheck restored", len(all_rules), "rows. Reports stayed complete.", flush=True)


def gis(w, models):
    first, second = models
    w.opened(first)
    w.opened(second, True)
    sources = entries(w)
    ref = w.state()["model"]["fit_bounds"]
    w.product_menu("GIC")
    w.type("Location", "Meester Postlaan 5, Maasland")
    w.press("Search")
    address = "Meester Postlaan 5, 3155BM Maasland"
    wait_for(lambda: w.find(address))
    w.press(address)
    w.press("100 m")

    def loaded(name):
        buttons = [c for c in w.view()["controls"] if c["name"] == name]
        return len(buttons) >= 2 and not buttons[-1].get("disabled")

    for name, count in (("Load map", 3), ("Load surroundings", 5), ("Load surroundings", 5)):
        w.press(name, nth=1)
        time.sleep(0.35)
        wait_for(lambda: loaded(name), 60)
        assert len(entries(w)) == count, entries(w)
        box = w.state()["model"]["fit_bounds"]
        print(name, count, box, flush=True)
        if count == 3:
            assert all(abs(n) < 1 for n in box["center"][:2])
            assert all(199 <= n <= 201 for n in box["size"][:2])
    w.product_menu("Validator")
    environment = entries(w)[2:]
    for m in environment:
        w.press("Show " + m["file"], "CheckBox")
    w.tab("View")
    w.press("Fit")
    wait_for(lambda: w.state()["model"]["fit_bounds"] == ref)
    assert w.state()["model"]["bounds"] != ref
    w.tab("Collaborate")
    for m in reversed(environment):
        w.press("Pick model " + m["file"])
        w.press("Remove · " + m["file"])
    assert entries(w) == sources
    print("Hidden sources excluded from Fit. Removed all three GIS layers.", flush=True)


def large(w, models):
    import psutil
    viewer, = [p for p in psutil.Process().children() if p.name() in ("open-3d-viewer.exe", "open-3d-viewer")]

    def mib():
        info = viewer.memory_info()
        return round(getattr(info, "private", info.rss) / 2**20)

    path, = models
    samples = []
    for i in range(3):
        start = time.monotonic()
        print("Opening", i + 1, "private MiB", mib(), flush=True)
        w.press("Open", "Button", path=path)

        def loaded():
            active = w.state().get("model") or {}
            return active if active.get("file") and Path(active["file"]) == path else None

        scene = wait_for(loaded, 600)
        size = {k: scene[k] for k in ("elements", "triangles", "layers")}
        assert size["triangles"] > 0
        elapsed = round(time.monotonic() - start, 2)
        print("Loaded", size, elapsed, "s", flush=True)
        time.sleep(5)
        loaded_mib = mib()
        assert len(entries(w)) == 1
        w.press("Close " + path.name)
        wait_for(lambda: not w.state().get("model"), 45)
        # Graphics resources can be released several frames after the tab disappears.
        closed = []
        for _ in range(30):
            time.sleep(1)
            closed.append(mib())
            if len(closed) >= 5 and max(closed[-4:]) - min(closed[-4:]) <= 8:
                break
        samples.append({"seconds": elapsed, "loaded_mib": loaded_mib, "closed_mib": closed[-1],
                        "after_close_mib": closed, **size})
        print(samples[-1], flush=True)
        (w.output / "memory.json").write_text(json.dumps(samples, indent=2), encoding="utf-8")
    for key in ("elements", "triangles", "layers"):
        assert len({sample[key] for sample in samples}) == 1, (key, samples)


def coverage(w, models):
    path, = models
    start = time.monotonic()
    w.press("Open", "Button", path=path)

    def opened():
        state = w.state()
        if state["status"] == "error":
            raise RuntimeError(state["message"])
        return state if (state.get("model") or {}).get("geometry_coverage") else None

    state = wait_for(opened, 600)
    elapsed = round(time.monotonic() - start, 3)
    source, = state["model"]["geometry_coverage"]
    timing = {key: state["model"][key] for key in ("elements", "triangles", "layers", "load_time_s")}
    timing["seconds"] = elapsed
    timing["models"] = source["models"]
    (w.output / "open.json").write_text(json.dumps(timing, indent=2), encoding="utf-8")
    print("Open to first loaded GUI state", timing, flush=True)
    counts = source["models"]
    print(source, state["message"], flush=True)
    assert source["file"] == path.name and 0 < counts["loaded"] <= counts["total"]
    partial = counts["loaded"] < counts["total"]
    if counts["skipped_memory"] or counts["skipped_triangles"]:
        assert partial
    labels = w.call("ui_controls", all=True, filter="Checks cover loaded geometry only")["controls"]
    assert bool(labels) == partial, labels
    if partial:
        fraction = f'{counts["loaded"]}/{counts["total"]}'
        assert fraction in labels[0]["name"] and fraction in state["message"]
        print(labels[0]["name"], flush=True)


def metadata(w, models):
    """Use the first wall in the CLT example to exercise object identity changes."""
    import re
    first, second = models
    original = first.read_bytes()
    guid = b"2nNh3yibf8Aw9uzCMEHyaN"
    assert b"#90=IFCWALL('" + guid in original and b"#9999990" not in original
    revision = w.output / "renumbered.ifc"
    revision.write_bytes(re.sub(rb"#90(?!\d)", b"#9999990", original))
    different = w.output / "reused-number.ifc"
    different.write_bytes(original.replace(guid, guid[:-1] + b"Z"))

    def check(number, expected):
        w.select(number)
        assert w.call("get_element", id=number)["project_metadata"] == expected
        assert w.state()["selection"]["project_metadata"] == expected

    def save_and_reopen(name):
        path = w.output / (name + ".project.ifcx")
        w.press("File")
        w.press("Save as federated project", "Link", path=path)
        wait_for(lambda: path.exists() and path.stat().st_size)
        data = json.loads(path.read_bytes())["data"][0]["attributes"]["openaec::project"]
        assert "metadata" not in data["models"][1]
        w.call("ui_key", key="Escape")
        w.call("open_file", path=str(path))
        return data["models"][0].get("metadata")

    w.opened(first)
    w.opened(second, True)
    check(90, None)
    w.type("Metadata name", "Supplier")
    submit(w, "Metadata value", "Building team")
    check(90, {"Supplier": "Building team"})
    w.press("Edit metadata Supplier")
    w.type("Metadata value", "Team 2")
    w.press("Apply metadata")
    expected = {"Supplier": "Team 2"}
    check(90, expected)
    records = save_and_reopen("original")
    assert records == {"GlobalId/" + guid.decode(): expected}
    check(90, expected)
    print("Metadata added, edited, saved and restored", flush=True)
    w.opened(first, True)
    copies = w.call("find_elements", where={"GlobalId": guid.decode()})["elements"]
    assert len(copies) >= 2
    for copy in copies:
        if copy["id"] != 90:
            check(copy["id"], None)
    w.call("place_model", action="remove", model=2)
    duplicate = w.output / "ambiguous.ifc"
    other = next(g for g in re.findall(rb"IFCWALL\('([^']+)'", original) if g != guid)
    duplicate.write_bytes(original.replace(other, guid))
    w.call("place_model", action="replace", model=0, path=str(duplicate))
    check(90, None)
    assert not w.find("Remove metadata Supplier")
    print("Independent links and duplicate identities verified", flush=True)
    w.call("place_model", action="replace", model=0, path=str(different))
    check(90, None)
    assert save_and_reopen("intermediate") == records
    w.call("place_model", action="replace", model=0, path=str(revision))
    check(9999990, expected)
    assert save_and_reopen("revision") == records
    check(9999990, expected)
    print("Reused number ignored, original identity restored after renumbering", flush=True)
    w.product_menu("View")
    check(9999990, expected)
    names = {c["name"] for c in w.call("ui_controls", all=True)["controls"]}
    assert "Supplier · Team 2" in names
    assert names.isdisjoint({"Edit metadata Supplier", "Remove metadata Supplier", "Metadata name", "Apply metadata"})
    w.product_menu("Validator")
    check(9999990, expected)
    w.press("Remove metadata Supplier")
    check(9999990, None)
    assert save_and_reopen("removed") is None
    check(9999990, None)
    assert original == first.read_bytes()
    print("Read-only viewing and persistent removal verified", flush=True)



def progressive(w, models, max_open_seconds=None):
    """Cold-open a large coordination file and navigate the live preview."""
    path, = models
    wanted = None
    samples = []

    def shot(name):
        out = w.output / (name + ".png")
        w.call("screenshot", area="window", max_size=1400, save_to=str(out))
        assert out.stat().st_size > 10000

    def frame():
        nonlocal wanted
        state = w.state()
        elapsed = round(time.monotonic() - start, 3)
        if state["status"] == "error":
            raise RuntimeError(state["message"])
        model = state.get("model") or {}
        if model.get("preview"):
            assert state["status"] == "loading" and not model.get("geometry_coverage")
            if not samples or samples[-1]["triangles"] != model["triangles"]:
                samples.append(dict(seconds=elapsed, triangles=model["triangles"]))
                print("Interactive preview", samples[-1], flush=True)
            if wanted is None:
                before = state["camera"]
                sent = time.monotonic()
                wanted = w.call("navigate", zoom=1.35, orbit_yaw_deg=8)
                samples[-1]["navigation_ms"] = round((time.monotonic() - sent) * 1000, 1)
                assert abs(wanted["distance"] * 1.35 - before["distance"]) < 0.01
                assert w.state()["camera"] == wanted
                shot("preview")
                print("Zoom and orbit", samples[-1], flush=True)
            else:
                assert state["camera"] == wanted, (wanted, state["camera"])
        return state if model.get("geometry_coverage") else None

    start = time.monotonic()
    w.press("Open", "Button", path=path)
    state = wait_for(frame, 600)
    elapsed = time.monotonic() - start
    model = state["model"]
    source, = model["geometry_coverage"]
    counts = source["models"]
    timing = dict(seconds=elapsed, previews=samples, models=counts,
                  **{k: model[k] for k in ("elements", "triangles", "layers", "load_time_s")})
    if max_open_seconds is not None:
        timing.update(max_open_seconds=max_open_seconds, within_budget=elapsed <= max_open_seconds)
    print("Final scene", timing, flush=True)
    (w.output / "open.json").write_text(json.dumps(timing, indent=2), encoding="utf-8")
    layers = w.call("list_layers", limit=10000)["layers"]
    (w.output / "layers.json").write_text(json.dumps(layers, indent=2), encoding="utf-8")
    visible = [l for l in layers if l["visible"] and l["triangles"] and l["elements"]]
    print("Visible nonempty layers", len(visible), flush=True)
    shot("navigated")
    w.call("zoom_to", target="model")
    shot("overview")
    assert len(samples) >= 2 and wanted == state["camera"]
    assert not model["preview"] and counts["total"] == counts["loaded"] > 0
    import re
    sources = {re.sub(r" \(part \d+/\d+\)$", "", l["name"]) for l in visible}
    print("Distinct visible source names", len(sources), flush=True)
    assert len(sources) == counts["total"], (len(sources), counts)
    if counts["simplified_elements"]:
        labels = w.call("ui_controls", all=True, filter="Geometry checks are approximate")["controls"]
        assert labels and f'{counts["loaded"]}/{counts["total"]}' in labels[0]["name"]
    if max_open_seconds is not None and elapsed > max_open_seconds:
        raise AssertionError(f'Complete scene took {elapsed:.3f}s, limit {max_open_seconds:g}s')


def run(tool, model, output):
    paths = [model] + [path.resolve(strict=True) for path in options.add]
    kwargs = {} if options.max_open_seconds is None else {"max_open_seconds": options.max_open_seconds}
    workflows[options.workflow](Workflow(tool, output), paths, **kwargs)
    (output / "passed.txt").write_text(options.workflow, encoding="utf-8")


workflows = {f.__name__: f for f in (federation, walls, classification, gis, large, coverage, metadata, progressive)}
if __name__ == "__main__":
    parser = argparse.ArgumentParser(add_help=False)
    parser.add_argument("--workflow", choices=workflows, default="federation")
    parser.add_argument("--add", action="append", type=Path, default=[])
    parser.add_argument("--max-open-seconds", type=float)
    options, rest = parser.parse_known_args()
    if options.max_open_seconds is not None and (
        options.workflow != "progressive" or not math.isfinite(options.max_open_seconds) or options.max_open_seconds <= 0
    ):
        parser.error("--max-open-seconds requires --workflow progressive and a positive finite duration")
    sys.argv[1:] = rest
    main(run)
