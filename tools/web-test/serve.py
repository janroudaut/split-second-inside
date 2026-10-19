"""Static server for the staged web build, bound to 127.0.0.1, plus `POST /dump?name=<file>` that stores the body in the dump folder.
Usage: python3 serve.py <web-dir> <dump-dir> [port]   (run it as a background task and stop it by pid afterwards)."""
import os
import re
import sys
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

web, dumps, port = sys.argv[1], sys.argv[2], int(sys.argv[3]) if len(sys.argv) > 3 else 8765
os.makedirs(dumps, exist_ok=True)


class H(SimpleHTTPRequestHandler):
    def __init__(self, *a, **k):
        super().__init__(*a, directory=web, **k)

    def do_POST(self):
        u = urlparse(self.path)
        name = re.sub(r"[^A-Za-z0-9_.-]", "_", parse_qs(u.query).get("name", ["dump.bin"])[0])
        n = int(self.headers.get("Content-Length", 0))
        with open(os.path.join(dumps, name), "wb") as f:
            f.write(self.rfile.read(n))
        self.send_response(204)
        self.send_header("Access-Control-Allow-Origin", "*")
        self.end_headers()

    def log_message(self, *a):
        pass


ThreadingHTTPServer(("127.0.0.1", port), H).serve_forever()
