"""Read the configured project's portal and Storage. Never forward credentials to signed URLs."""
from pathlib import Path
from urllib.parse import urlsplit
import json
import re

from dotenv import dotenv_values
import requests


class Client:
    def __init__(self, config):
        env = dotenv_values(config["credentials"], interpolate=False)
        self.origin = env["ERPNEXT_URL"].rstrip("/")
        url = urlsplit(self.origin)
        if url.scheme != "https" or self.origin != "https://" + config["host"] or url.hostname != config["host"]:
            raise ValueError("Unexpected cloud host")
        self.api = requests.Session()
        self.api.headers.update(Authorization="token " + env["ERPNEXT_API_KEY"] + ":" + env["ERPNEXT_API_SECRET"],
                                Accept="application/json")
        self.project = config["project"]
        self.room = config["room"]
        self.title = config["title"]
        self.portal_types = config["portalTypes"]
        self.patterns = config["patterns"]

    def get(self, route, **params):
        res = self.api.get(self.origin + "/api/" + route, params=params, timeout=(6, 40), allow_redirects=False)
        if res.status_code != 200:
            raise ConnectionError(res.status_code)
        return res.json()

    def check(self):
        for doc, key, field in [("Project", self.project, "project_name"), ("Ruimte", self.room, "naam")]:
            if self.rows(doc, field, {"name": key}) != [{field: self.title}]:
                raise ValueError("Wrong project")

    def rows(self, doc, fields, filters=None, either=()):
        results = []
        while True:
            page = self.get("resource/" + doc, fields=json.dumps(fields.split()),
                            filters=json.dumps({"project": self.project} if filters is None else filters),
                            or_filters=json.dumps(either), limit_page_length=500, limit_start=len(results),
                            order_by="name asc")["data"]
            results.extend(page)
            if len(page) < 500:
                return results

    def files(self):
        scope = {"ruimte": self.room, "verwijderd_op": ["is", "not set"]}
        folders = {f["name"]: f for f in self.rows("Opslagmap", "name naam bovenliggende", scope)}
        files = self.rows("Opslagbestand", "name naam map grootte huidige_versie ruimte", scope,
                          [["naam", "like", pattern] for pattern in
                           ("%.msg", "%.eml", "%.xlsx", "%.ifc", "%.pdf")])
        for item in files:
            parts, parent, seen = [item["naam"]], item["map"], set()
            while parent:
                if parent in seen or parent not in folders:
                    break
                seen.add(parent)
                parts.append(folders[parent]["naam"])
                parent = folders[parent]["bovenliggende"]
            if parent or item["ruimte"] != self.room:
                continue
            path = "/".join(reversed(parts))
            ext = Path(item["naam"]).suffix.lower()
            record = {**item, "path": path, "ext": ext}
            if ext in (".msg", ".eml"):
                yield record
            else:
                key = {".pdf": "priceList", ".xlsx": "checklist", ".ifc": "model"}.get(ext)
                match = key and re.search(self.patterns[key], path, re.I)
                if match:
                    if key == "model":
                        record["number"] = match.group("number")
                    yield record

    def download(self, item):
        if item["ruimte"] != self.room or not re.fullmatch(r"[a-zA-Z0-9._-]+", item["name"]):
            raise ValueError("Invalid source")
        url = self.get("method/openaec_storage.api.download", bestand=item["name"])["message"]["url"]
        if urlsplit(url).scheme != "https" or not 0 < item["grootte"] <= 150_000_000:
            raise ValueError("Invalid download")
        with requests.get(url, timeout=(8, 100), allow_redirects=False, stream=True) as response:
            if response.status_code != 200:
                raise ConnectionError(response.status_code)
            data = bytearray()
            for chunk in response.iter_content(65536):
                data.extend(chunk)
                if len(data) > item["grootte"]:
                    raise ValueError("Source changed")
        if len(data) != item["grootte"]:
            raise ValueError("Incomplete file")
        return bytes(data)
