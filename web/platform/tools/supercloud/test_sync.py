import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from portal import plot_for, portal
from sync import run


class FakeCloud:
    portal_types = {key: key for key in "home dossier chat update report reply choice document portal".split()}

    def __init__(self, _):
        self.project = "project"

    def check(self):
        pass

    def rows(self, doc, fields, filters=None):
        return {
            "home": [{"name": "a", "bouwnummer": "0701"}, {"name": "b", "bouwnummer": "702"}],
            "chat": [{"woning": "a", "name": "msg", "tekst": "<b>Hello</b>", "creation": "2025-01-01"}],
            "choice": [{"woning": "b", "bouwnummer": "702", "name": "choice", "keuze": "A", "totaal": 40, "modified": "2025-01-01"}],
        }.get(doc, [])


class TestSync(unittest.TestCase):
    def test_scoped(self):
        data = portal(FakeCloud({}))
        self.assertEqual(data["messages"][0]["number"], "701")
        self.assertEqual(data["messages"][0]["description"], "Hello")
        self.assertEqual(data["choices"][0]["number"], "702")
        self.assertIsNone(plot_for({"woning": "x", "bouwnummer": "0701"}, {"a": "701"}))
        self.assertIsNone(plot_for({"woning": "a", "bouwnummer": "702"}, {"a": "701"}))

    @patch("sync.Client", FakeCloud)
    @patch("sync.refresh")
    def test_failure_retains_complete_snapshot(self, refresh):
        config = dict(slug="test", project="project", title="Example", host="example.invalid")
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            (home / "projects").mkdir()
            project = home / "projects/test.project.ifcx"
            project.write_text(json.dumps({"data": [{"attributes": {"openaec::project": {},
                                "openaec::platform": {"name": "Example"}}}]}))
            before = project.read_bytes()
            refresh.return_value = {"x": {"ext": ".msg", "value": {}}}
            run(config, home, True)
            folder = home / "projects/test/cloud"
            snapshot = (folder / "archive.json").read_bytes()
            refresh.side_effect = TimeoutError()
            with self.assertRaises(RuntimeError):
                run(config, home, True)
            self.assertEqual((folder / "archive.json").read_bytes(), snapshot)
            self.assertEqual(project.read_bytes(), before)
            status = json.loads((folder / "status.json").read_bytes())
            self.assertEqual(status["archive"]["error"], "TimeoutError")
            self.assertNotIn("error", status["portal"])
            refresh.side_effect = None
            run(config, home, True)
            self.assertNotIn("error", json.loads((folder / "status.json").read_bytes())["archive"])


if __name__ == "__main__":
    unittest.main()
