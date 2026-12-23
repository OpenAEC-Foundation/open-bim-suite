"""Probe GUI commands in an isolated window. See validator_gui.py for CLI flags."""
import json
import sys
import time
from collections import Counter

from validator_gui import ROOT, main, wait_for


def audit(tool, model, output, validator_only=False):
    results = []
    seen = set()
    roles = {"Button", "ToggleButton", "CheckBox", "Switch", "RadioButton",
             "ComboBox", "Tab", "MenuItem", "Link", "TreeItem", "Row"}

    def view():
        return tool("ui_controls", {})

    def press(name, role="Button", **extra):
        response = tool("ui_press", dict(name=name, role=role, **extra))
        assert response["answered"], (name, response)
        return response

    def wait_check():
        wait_for(lambda: not view()["validator"]["running"])
        # The camera may still be animating towards a finding. Wait until
        # the properties panel stops changing before taking its inventory.
        previous = None
        def settled():
            nonlocal previous
            time.sleep(0.35)
            current = [(c["role"], c["name"]) for c in view()["controls"]]
            same = current == previous
            previous = current
            return same
        wait_for(settled, 10)

    def scan(screen):
        data = view()
        controls = data["controls"]
        counts = Counter()
        names = Counter()
        for item in controls:
            role, name = item["role"], item["name"]
            if role not in roles:
                continue
            # Repeated controls that persist between tabs need one probe.
            nth = names[role, name]
            names[role, name] += 1
            scope = screen if role == "ComboBox" and name not in ("3D", "Validator") else None
            key = (data["product"], role, name, scope, item.get("disabled", False),
                   item.get("option_count"), item.get("value") if role == "ComboBox" else None)
            counts[key] += 1
            unique = (key, counts[key])
            if unique in seen:
                continue
            seen.add(unique)
            record = dict(screen=screen, product=data["product"], role=role,
                          name=name, index=item["index"])
            results.append(record)
            if item.get("disabled"):
                record["state"] = "disabled"
                continue
            try:
                args = dict(name=name, nth=nth, dry_run=True)
                if role != "ComboBox":
                    args["role"] = role
                if role == "ComboBox":
                    options = tool("ui_select", args)["options"]
                    assert len(options) == item["option_count"]
                    record["options"] = len(options)
                    if not options:
                        record["state"] = "empty"
                        continue
                    choices = range(len(options)) if data["product"] == "validator" else [len(options)-1]
                    for choice in choices:
                        reply = tool("ui_select", dict(args, option_index=choice))
                        assert not reply["applied"] and reply["choice"] == choice
                        assert reply["messages"], "missing selection action"
                    record["tested_options"] = len(choices)
                else:
                    reply = tool("ui_press", args)
                assert reply["control"]["name"] == name, "control changed"
                assert reply["answered"] and reply["messages"], "no action"
                record["state"] = "ok"
            except (RuntimeError, AssertionError, KeyError) as error:
                record.update(state="failed", error=str(error)[:200])
                print("FAILED", record, flush=True)
        (output / "controls.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
        print(screen, len(results), Counter(r["state"] for r in results), flush=True)

    scan("Validator / start")
    press("Open model", file_path=str(model))
    wait_for(lambda: view()["validator"]["models"] == 1)
    scan("Validator / controls")
    press("Layers", "Tab")
    scan("Validator / layers")
    press("Properties", "Tab")
    press("File")
    scan("Validator / file menu")
    tool("ui_key", {"key": "Escape"})

    def select(name, index):
        reply = tool("ui_select", {"name": name, "option_index": index})
        assert reply["applied"] and reply["choice"] == index
        selected = next(c for c in view()["controls"] if c["name"] == name and c["role"] == "ComboBox")
        assert selected["selected_index"] == index, selected

    press("Load IDS", file_path=str(ROOT / "assets/ids/NL_BIM_Basis_ILS_v2.ids"))
    press("Advanced", "Link")
    press("Add rule")
    scan("Validator / advanced checks")
    press("Done")
    press("Check model")
    wait_check()
    scan("Validator / results")
    press("Issues", "Tab")
    press("New issue")
    press("Sharing and house style")
    scan("Validator / issues")
    press("Clashes", "Tab")
    press("Advanced", "Link")
    select("Rule set", 1)
    select("Rule set", 0)
    press("Add discipline")
    scan("Validator / advanced clash tests")
    press("Done")
    scan("Validator / clashes")
    press("Find clashes")
    wait_check()
    scan("Validator / clash results")
    press("Work packages", "Tab")
    scan("Validator / packages")
    tool("ui_type", {"name": "Package name", "text": "Test"})
    press("Create package")
    select("Elements", 1)
    scan("Validator / package")
    press("Add model", file_path=str(ROOT / "test-models/ifc-shared-space-layer.ifc"))
    wait_for(lambda: view()["validator"]["models"] == 2)
    for tab in ("Compare", "Colours", "Takeoff", "Classification"):
        press(tab, "Tab")
        scan("Validator / " + tab)
        if tab == "Colours":
            press("New view")
            press("Add rule")
            scan("Validator / view")
        if tab == "Classification":
            press("NL-SfB example")
            scan("Validator / classification rules")
            row = next(c for c in view()["controls"] if c["role"] == "Row" and c["name"].startswith("16 "))
            press(row["name"], "Row")
            press("Add rule")
            press("Add condition")
            press("Add pair")
            scan("Validator / class")
        if tab == "Takeoff":
            press("Make takeoff")
            scan("Validator / takeoff")
    # A shifted copy of the test wall guarantees a collision and exposes the
    # decision card even when the supplied model has no internal clashes.
    fixture = ROOT / "test-models/ifc-wall-opening.ifc"
    shifted = output / "crossing.ifc"
    shifted.write_text(fixture.read_text().replace("YvctVU", "XvctVU").replace(
        "#9=IFCLOCALPLACEMENT($,#4);",
        "#27=IFCCARTESIANPOINT((0.05,0.02,0.1));\n#28=IFCAXIS2PLACEMENT3D(#27,#2,#3);\n#9=IFCLOCALPLACEMENT($,#28);"), encoding="utf-8")
    if model != fixture:
        press("Add model", file_path=str(fixture))
        wait_for(lambda: view()["validator"]["models"] == 3)
    press("Add model", file_path=str(shifted))
    wait_for(lambda: view()["validator"]["models"] == (3 if model == fixture else 4))
    press("Clashes", "Tab")
    press("Find clashes")
    wait_check()
    scan("Validator / decisions")
    menus = {r["name"] for r in results if r["role"] == "ComboBox" and r["state"] == "ok"}
    expected = {"Rule set", "Status", "Priority", "Assign to", "First group",
                "Second group", "For", "Group clashes", "Discipline", "Old", "New",
                "Colour", "Elements", "Property", "Tolerance", "Severity", "Colour by",
                "Filter by", "Group by", "Visibility", "Transparency", "Other elements",
                "With property"}
    assert not expected - menus, expected - menus
    press("Checks", "Tab")
    press("View", "Tab")
    scan("Validator / view tools")
    press("Collaborate", "Tab")
    press("Settings…")
    scan("Settings")
    tool("ui_key", {"key": "Escape"})

    if validator_only:
        assert not any(r["state"] == "failed" for r in results)
        return

    def product_menu():
        return next(c for c in view()["controls"]
                    if c["role"] == "ComboBox" and c.get("option_count") == 11)

    products = tool("ui_select", {"index": product_menu()["index"]})["options"]
    for product in products:
        if product == "Validator":
            continue
        tool("ui_select", {"index": product_menu()["index"], "option": product})
        assert product_menu()["value"] == product
        scan(product)
        if product == "GIC":
            tool("ui_type", {"name": "Location", "text": "Delft"})
            scan("GIC / search")
        # Ribbon tabs precede the workspace and document strip.
        tabs = [c["name"] for c in view()["controls"]
                if c["role"] == "Tab" and c["bounds"][1] < 85 and not c.get("disabled")]
        for tab in tabs:
            press(tab, "Tab")
            scan(product + " / " + tab)
    assert not any(r["state"] == "failed" for r in results)


if __name__ == "__main__":
    only = "--validator-only" in sys.argv
    if only:
        sys.argv.remove("--validator-only")
    main(lambda *args: audit(*args, validator_only=only))
