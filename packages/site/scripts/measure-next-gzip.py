"""Estimate gzip bytes for external JavaScript in Next.js prerendered HTML."""

import argparse
import gzip
import json
from functools import cache
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urlsplit


class PageScripts(HTMLParser):
    def __init__(self):
        super().__init__()
        self.paths = set()

    def handle_starttag(self, tag, attrs):
        src = dict(attrs).get("src")
        if tag == "script" and src:
            path = urlsplit(src).path
            if path.startswith("/_next/static/") and path.endswith(".js"):
                self.paths.add(unquote(path.removeprefix("/_next/")))


def measure_routes(build_dir):
    @cache
    def gzip_bytes(path):
        return len(gzip.compress((build_dir / path).read_bytes(), compresslevel=6))

    manifest = json.loads((build_dir / "prerender-manifest.json").read_text(encoding="utf-8"))
    routes = []
    for route in sorted(manifest["routes"]):
        page = route.removeprefix("/") or "index"
        html = build_dir / "server" / "app" / f"{page}.html"
        if not html.is_file():
            continue

        scripts = PageScripts()
        scripts.feed(html.read_text(encoding="utf-8"))
        if scripts.paths:
            routes.append({
                "route": route,
                "gzipBytes": sum(gzip_bytes(path) for path in scripts.paths),
            })
    return routes


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build_dir", type=Path, help="Next.js output directory")
    args = parser.parse_args()
    print(json.dumps(measure_routes(args.build_dir)))
