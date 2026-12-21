"""Versioned local assets and an atomic index. Keep only parsed mail text."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import json
import os
import tempfile
import time

from archive import digest, parse
from client import Client


def atomic(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as tmp:
        tmp.write(data)
    try:
        for attempt in range(10):
            try:
                os.replace(tmp.name, path)
                return
            except PermissionError:
                time.sleep(0.1)
        raise PermissionError("Cache busy")
    finally:
        Path(tmp.name).unlink(missing_ok=True)


def write(path, value):
    atomic(path, json.dumps(value, ensure_ascii=False, allow_nan=False).encode())


def refresh(config, home):
    api = Client(config)
    api.check()
    items = sorted(api.files(), key=lambda i: i["path"])
    folder = home / "projects" / config["slug"] / "cloud"
    cache = home / "storage-index.json"
    old = json.loads(cache.read_bytes()) if cache.exists() else {}
    result = {}
    pending = []
    for item in items:
        key = digest(json.dumps([config["host"], item["ruimte"], item["name"], item["huidige_versie"],
                                 item["path"], item["grootte"]]))
        if key in old and (not old[key].get("asset") or (folder / old[key]["asset"]).is_file()):
            result[key] = old[key]
        else:
            pending.append((key, item))
    if not pending and result.keys() == old.keys():
        return old
    # Keep document parsing single-threaded. Download a bounded batch at a time.
    with ThreadPoolExecutor(max_workers=4) as pool:
        for offset in range(0, len(pending), 4):
            batch = pending[offset:offset+4]
            jobs = [pool.submit(Client(config).download, item) for _, item in batch]
            for (key, item), job in zip(batch, jobs):
                data = job.result()
                entry = dict(ext=item["ext"], value=parse(item, data, api.patterns))
                if item["ext"] in (".pdf", ".ifc") and entry["value"]:
                    entry["asset"] = key + item["ext"]
                    atomic(folder / entry["asset"], data)
                result[key] = entry
    write(cache, result)
    return result
