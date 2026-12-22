#!/usr/bin/env python3
"""Serves the skill-tree editor and saves what it draws into the repo.

    python3 apps/end-of-times/tools/skill-tree/serve.py

Standard library only. It listens on this machine alone and writes a single file,
`apps/end-of-times/assets/skill_tree.json` (or the one given with `--file`).
"""

import argparse
import hashlib
import json
import os
import tempfile
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Lock

HERE = Path(__file__).resolve().parent
APP = HERE.parent.parent
DEFAULT_FILE = APP / "assets" / "skill_tree.json"
FORMAT_VERSION = 1
MAX_BODY = 8 * 1024 * 1024

STATIC = {
    "/": (HERE / "index.html", "text/html; charset=utf-8"),
    "/style.css": (HERE / "style.css", "text/css; charset=utf-8"),
    "/editor.js": (HERE / "editor.js", "text/javascript; charset=utf-8"),
    "/model.js": (HERE / "model.js", "text/javascript; charset=utf-8"),
    "/font.ttf": (APP / "assets" / "fonts" / "PressStart2P-Regular.ttf", "font/ttf"),
}


def read_tree(path: Path) -> bytes:
    """The file's bytes, or an empty document when there is no file yet."""
    try:
        return path.read_bytes()
    except FileNotFoundError:
        return b"{}"


def revision(content: bytes) -> str:
    return hashlib.sha256(content).hexdigest()


def write_tree(path: Path, content: bytes) -> None:
    """Replaces the file in one step, so a crash cannot leave half a tree behind."""
    path.parent.mkdir(parents=True, exist_ok=True)
    handle, temporary = tempfile.mkstemp(dir=path.parent, prefix=f".{path.name}.")
    try:
        with os.fdopen(handle, "wb") as out:
            out.write(content)
        os.chmod(temporary, 0o644)
        os.replace(temporary, path)
    except BaseException:
        Path(temporary).unlink(missing_ok=True)
        raise


def make_handler(path: Path, port: int) -> type[BaseHTTPRequestHandler]:
    hosts = {f"localhost:{port}", f"127.0.0.1:{port}"}
    origins = {f"http://{host}" for host in hosts}
    lock = Lock()

    class Handler(BaseHTTPRequestHandler):
        def reply(self, status: int, body: bytes, kind: str = "application/json") -> None:
            self.send_response(status)
            self.send_header("Content-Type", kind)
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            self.wfile.write(body)

        def reply_json(self, status: int, value: object) -> None:
            self.reply(status, json.dumps(value).encode())

        def is_local(self) -> bool:
            """Turns away other websites open in the same browser."""
            origin = self.headers.get("Origin")
            if self.headers.get("Host") in hosts and (origin is None or origin in origins):
                return True
            self.reply_json(403, {"error": "only the editor itself may talk to this server"})
            return False

        def do_GET(self) -> None:
            if not self.is_local():
                return
            route = self.path.split("?", 1)[0]
            if route == "/api/tree":
                content = read_tree(path)
                try:
                    tree = json.loads(content)
                except ValueError as error:
                    self.reply_json(500, {"error": f"{path} is not valid JSON: {error}"})
                    return
                self.reply_json(
                    200, {"revision": revision(content), "tree": tree, "file": str(path)}
                )
            elif route in STATIC:
                source, kind = STATIC[route]
                self.reply(200, source.read_bytes(), kind)
            else:
                self.reply_json(404, {"error": "not found"})

        def do_PUT(self) -> None:
            if not self.is_local():
                return
            if self.path != "/api/tree":
                self.reply_json(404, {"error": "not found"})
                return
            try:
                length = int(self.headers.get("Content-Length", ""))
                if not 0 <= length <= MAX_BODY:
                    raise ValueError("bad length")
                body = json.loads(self.rfile.read(length))
                tree, base = body["tree"], body["base_revision"]
                if tree["version"] != FORMAT_VERSION:
                    raise ValueError("unknown format version")
            except (ValueError, KeyError, TypeError) as error:
                self.reply_json(400, {"error": f"not a skill tree: {error}"})
                return
            content = (json.dumps(tree, indent=2, ensure_ascii=False) + "\n").encode()
            with lock:
                current = revision(read_tree(path))
                if base != current:
                    self.reply_json(409, {"error": "the file changed on disk"})
                    return
                write_tree(path, content)
            self.reply_json(200, {"revision": revision(content)})

        def log_message(self, *_args: object) -> None:
            """Quiet: the editor polls, and a line per poll would bury the useful ones."""

    return Handler


def main() -> None:
    parser = argparse.ArgumentParser(description="End of Times skill-tree editor")
    parser.add_argument("--file", type=Path, default=DEFAULT_FILE, help="tree to edit")
    parser.add_argument("--port", type=int, default=8737)
    parser.add_argument("--no-open", action="store_true", help="don't open a browser")
    args = parser.parse_args()

    path = args.file.resolve()
    server = ThreadingHTTPServer(("127.0.0.1", args.port), make_handler(path, args.port))
    url = f"http://localhost:{args.port}/"
    print(f"Skill-tree editor: {url}\nSaving to:         {path}\nCtrl+C to stop.", flush=True)
    if not args.no_open:
        webbrowser.open(url)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
