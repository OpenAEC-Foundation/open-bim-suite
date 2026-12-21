"""Verify the standalone CLI and MCP tools with no interactive instance or GPU."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

from validator_gui import ROOT, mcp_client


def main():
    folder = Path(sys.argv[1]).resolve()
    exe = folder / "open-3d-viewer.exe"
    source = (Path(sys.argv[2]) if len(sys.argv) > 2 else ROOT / "test-models/ifc-wall-opening.ifc").resolve()
    ids = ROOT / "assets" / "ids"
    with tempfile.TemporaryDirectory(prefix="checks-") as directory:
        work = Path(directory)
        env = dict(os.environ, APPDATA=directory, O3V_VIEWER=str(exe), O3V_REMOTE="1", O3V_INSTANCE="")
        marker = work / "OpenAEC/Open BIM Suite/remote.json"

        def run(*args, expected, model=source):
            proc = subprocess.run([exe, model, *args], env=env, stdout=subprocess.PIPE, timeout=180)
            data = json.loads(proc.stdout)
            assert proc.returncode in expected, data
            assert not marker.exists()
            return data

        # Contain the sample wall in a spatial hierarchy. Missing material,
        # type and optional units should warn without failing a build.
        warning_model = work / "contained.ifc"
        sample = (ROOT / "test-models/ifc-wall-opening.ifc").read_text(encoding="utf-8")
        spatial = """#27=IFCBUILDINGSTOREY('0avctVUKr0kugbFTf53O9L',$,'01',$,$,#9,$,$,.ELEMENT.,0.);
#28=IFCRELCONTAINEDINSPATIALSTRUCTURE('0bvctVUKr0kugbFTf53O9L',$,$,$,(#16),#27);
#29=IFCSITE('0cvctVUKr0kugbFTf53O9L',$,'Site',$,$,#9,$,$,.ELEMENT.,$,$,$,$,$);
#30=IFCBUILDING('0dvctVUKr0kugbFTf53O9L',$,'Building',$,$,#9,$,$,.ELEMENT.,$,$,$);
#31=IFCRELAGGREGATES('0evctVUKr0kugbFTf53O9L',$,$,$,#8,(#29));
#32=IFCRELAGGREGATES('0fvctVUKr0kugbFTf53O9L',$,$,$,#29,(#30));
#33=IFCRELAGGREGATES('0gvctVUKr0kugbFTf53O9L',$,$,$,#30,(#27));"""
        warning_model.write_text(sample.replace("ENDSEC;\nEND-ISO", spatial + "\nENDSEC;\nEND-ISO"), encoding="utf-8")
        only_warnings = run("--headless", model=warning_model, expected=[0])
        assert only_warnings["errors"] == 0 and only_warnings["warnings"] > 0
        compact = work / "compact.ifc"
        size = run("--optimize-ifc", compact, expected=[0])
        assert size["optimized_bytes"] <= size["original_bytes"] == source.stat().st_size
        assert "error" in run("--optimize-ifc", compact, expected=[2])
        reports = [work / ("checks." + ext) for ext in ("json", "html", "pdf", "xlsx", "csv")]
        rules = [ids / "NL_BIM_Basis_ILS_v2.ids", ids / "RVB_BIM_Norm_v1.1.ids"]
        summary = run("--headless", "--language", "en", "--ids", rules[0], "--ids", rules[1],
                      *(v for path in reports for v in ("--check", path)), "--issues", work / "checks.bcf",
                      expected=[0, 1])
        assert summary["total"] == sum(summary[k] for k in ("passed", "failed", "not_checkable"))
        assert all(path.stat().st_size > 0 for path in reports)
        assert zipfile.is_zipfile(work / "checks.bcf") and zipfile.is_zipfile(reports[3])
        assert reports[2].read_bytes().startswith(b"%PDF-")
        assert "error" in run("--headless", "--ids", work / "missing.ids", expected=[2])
        assert "error" in run("--headless", "--check", reports[0], expected=[2])
        specs = json.loads(reports[0].read_bytes())[0]["report"]["specifications"]
        assert summary["failed"] == summary["errors"] + summary["warnings"]
        assert summary["warnings"] == sum(s["status"] == "failed" and s["severity"] == "warning" for s in specs)
        assert sum(s["source"] == "ids" for s in specs) == 38
        with subprocess.Popen([folder / "open-3d-viewer-mcp.exe"], env=env, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, text=True, encoding="utf-8") as server:
            try:
                tool = mcp_client(server)
                archive = work / "model.ifczip"
                packed = tool("optimize_ifc", {"path": str(source), "output": str(archive)})
                with zipfile.ZipFile(archive) as z:
                    assert z.read(source.name) == source.read_bytes()
                other = work / "other.json"
                result = tool("validate_ifc", {"path": str(source), "language": "en",
                                               "ids": list(map(str, rules)), "reports": [str(other)]})
                assert result["failed"] == summary["failed"]
                assert json.loads(other.read_bytes())[0]["report"]["specifications"] == specs
                compact_result = tool("validate_ifc", {"path": str(compact), "language": "en",
                                                       "ids": list(map(str, rules))})
                assert compact_result["failed"] == result["failed"]
                assert not marker.exists()
                print(len(specs), "rules,", result["failed"], "failed, sizes in bytes",
                      size["original_bytes"], size["optimized_bytes"], packed["optimized_bytes"])
            finally:
                server.terminate()


if __name__ == "__main__":
    main()
