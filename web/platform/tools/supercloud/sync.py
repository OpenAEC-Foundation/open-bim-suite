"""Run beside the desktop Platform host. Each source retains its last complete snapshot."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import re
import time

from client import Client
from portal import portal
from storage import refresh, write

INTERVAL = {"portal": 60, "archive": 300}


def publish(folder, key, value, previous):
    revision = hashlib.sha256(json.dumps(value, sort_keys=True).encode()).hexdigest()
    target = folder / (key + ".json")
    if previous.get("revision") != revision or not target.exists():
        write(target, {"revision": revision, "value": value})
    return {"revision": revision, "at": int(time.time())}


def run(config, home, once=False):
    slug = config["slug"]
    if not re.fullmatch("[a-z0-9-]+", slug):
        raise ValueError("Invalid local project")
    folder = home / "projects" / slug / "cloud"
    manifest = home / "projects" / (slug + ".project.ifcx")
    root = next(n["attributes"] for n in json.loads(manifest.read_text(encoding="utf-8-sig"))["data"]
                if {"o3v::project", "openaec::project"} & n.get("attributes", {}).keys())
    if root["openaec::platform"]["name"] != config.get("localTitle", config["title"]):
        raise ValueError("Wrong local project")
    status = folder / "status.json"
    state = json.loads(status.read_bytes()) if status.exists() else {"slug": slug, "project": config["project"], "host": config["host"]}
    if any(state[k] != config[k] for k in ("project", "host", "slug")):
        raise ValueError("Unexpected local binding")
    # A large new mail attachment must not delay the portal poll.
    def poll(key):
        while True:
            try:
                if key == "portal":
                    api = Client(config)
                    api.check()
                    value = portal(api)
                else:
                    value = list(refresh(config, home).values())
                result = publish(folder, key, value, state.get(key, {}))
            except Exception as error:
                # Do not log request URLs (signed links), response bodies or tokens.
                result = {**state.get(key, {}), "error": type(error).__name__}
            with lock:
                state[key] = result
                write(status, state)
            if once:
                return
            time.sleep(60 if state[key].get("error") else INTERVAL[key])

    from threading import Lock
    lock = Lock()
    with ThreadPoolExecutor(max_workers=2) as pool:
        for _ in pool.map(poll, INTERVAL):
            pass
    if any(state[key].get("error") for key in INTERVAL):
        raise RuntimeError("Sync incomplete")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("config", type=Path)
    parser.add_argument("home", type=Path)
    parser.add_argument("--once", action="store_true")
    args = parser.parse_args()
    run(json.loads(args.config.read_text(encoding="utf-8-sig")), args.home, args.once)
