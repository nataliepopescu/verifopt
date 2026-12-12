"""Local HTTP server for the workloads (hurl, asciinema play URL, rustscan target).
Usage: python3 -I http_server.py PORT DOCROOT   (binds 127.0.0.1 only)
GET    /<file>          static files from DOCROOT
GET    /api/users       JSON list (deterministic)
GET    /api/users/<id>  one user, 404 if unknown
POST   /api/echo        echoes the request body as JSON {"length":..,"body":..}
GET    /api/redirect    302 to /api/users
"""
import http.server, json, sys, functools

USERS = [{"id": i, "name": f"user{i}", "city": ["Paris", "Lima", "Oslo", "Kyoto"][i % 4]} for i in range(1, 9)]


class Handler(http.server.SimpleHTTPRequestHandler):
    def _json(self, code, obj):
        body = json.dumps(obj).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if self.path == "/api/users":
            return self._json(200, USERS)
        if self.path.startswith("/api/users/"):
            try:
                uid = int(self.path.rsplit("/", 1)[1])
            except ValueError:
                return self._json(400, {"error": "bad id"})
            for u in USERS:
                if u["id"] == uid:
                    return self._json(200, u)
            return self._json(404, {"error": "not found"})
        if self.path == "/api/redirect":
            self.send_response(302)
            self.send_header("Location", "/api/users")
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        return super().do_GET()

    def do_POST(self):
        n = int(self.headers.get("Content-Length", "0"))
        data = self.rfile.read(n).decode("utf-8", "replace")
        return self._json(200, {"length": n, "body": data})

    def log_message(self, fmt, *args):
        sys.stderr.write("%s\n" % (fmt % args))


if __name__ == "__main__":
    port, root = int(sys.argv[1]), sys.argv[2]
    srv = http.server.ThreadingHTTPServer(("127.0.0.1", port), functools.partial(Handler, directory=root))
    srv.serve_forever()
