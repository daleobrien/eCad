#!/usr/bin/env python3
"""Serve the web build on this computer: `serve.py FOLDER [PORT]`.

A plain `python3 -m http.server` won't do: a browser gives a page shared
memory, which eCad's threads need, only with the two headers sent here. A
website has to send them too.
"""

import functools
import http.server
import sys


class Handler(http.server.SimpleHTTPRequestHandler):
    def end_headers(self):
        self.send_header("Cross-Origin-Opener-Policy", "same-origin")
        self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
        self.send_header("Cache-Control", "no-cache")
        super().end_headers()


folder = sys.argv[1]
port = int(sys.argv[2]) if len(sys.argv) > 2 else 8000
handler = functools.partial(Handler, directory=folder)
with http.server.ThreadingHTTPServer(("127.0.0.1", port), handler) as server:
    print(f"Serving {folder} at http://localhost:{port} (Ctrl-C to stop)", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
