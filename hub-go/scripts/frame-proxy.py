#!/usr/bin/env python3
"""Test-only reverse proxy for the mobile scroll probe (scripts/mobile-scroll-probe.js).

The hub forbids framing (frame-ancestors 'none', X-Frame-Options: DENY), which is right for production. The probe needs
the hub inside a phone-sized same-origin iframe, so this proxy forwards every request to the hub, streams responses
(SSE included) and drops only those two framing headers. Loopback only; never point it at a public hub.
Usage: frame-proxy.py [listen_port=7472] [hub=http://127.0.0.1:7471]
"""
import http.client, sys, urllib.parse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 7472
HUB = urllib.parse.urlparse(sys.argv[2] if len(sys.argv) > 2 else "http://127.0.0.1:7471")
DROP = {"x-frame-options", "content-length", "transfer-encoding", "connection"}

class H(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def log_message(self, *a): pass
    def handle_one(self):
        n = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(n) if n else None
        c = http.client.HTTPConnection(HUB.hostname, HUB.port, timeout=600)
        hdrs = {k: v for k, v in self.headers.items() if k.lower() not in ("host", "connection", "accept-encoding")}
        # Keep the browser's Host: the hub checks that a request's Origin matches it (CSRF guard).
        hdrs["Host"] = self.headers.get("Host", HUB.netloc)
        c.request(self.command, self.path, body=body, headers=hdrs)
        r = c.getresponse()
        self.send_response(r.status)
        for k, v in r.getheaders():
            lk = k.lower()
            if lk in DROP: continue
            if lk == "content-security-policy":
                v = "; ".join(p for p in v.split(";") if "frame-ancestors" not in p)
            self.send_header(k, v)
        self.send_header("Transfer-Encoding", "chunked")
        self.end_headers()
        while True:
            chunk = r.read1(65536) if hasattr(r, "read1") else r.read(65536)
            if not chunk: break
            self.wfile.write(b"%x\r\n%s\r\n" % (len(chunk), chunk)); self.wfile.flush()
        self.wfile.write(b"0\r\n\r\n"); self.wfile.flush()
    do_GET = do_POST = do_PUT = do_DELETE = handle_one

ThreadingHTTPServer(("127.0.0.1", PORT), H).serve_forever()
