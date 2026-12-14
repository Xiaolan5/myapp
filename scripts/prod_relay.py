"""把手机的明文 HTTP 请求转发给 Cloudflare Worker（经本机 SOCKS5 出去）。

用途：国内直连 *.workers.dev 会被重置，但桌面代理可用。真机验证时：
    python scripts/prod_relay.py            # 监听 127.0.0.1:8791
    adb reverse tcp:8791 tcp:8791           # 手机 127.0.0.1:8791 -> 桌面 127.0.0.1:8791
手机端 sync_url 填 http://127.0.0.1:8791 即可打到生产的 Worker。
"""

import argparse
import subprocess
import sys
import tempfile
import os
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


def forward(upstream, proxy, method, path, headers, body):
    with tempfile.NamedTemporaryFile(delete=False) as req, \
            tempfile.NamedTemporaryFile(delete=False) as out, \
            tempfile.NamedTemporaryFile(delete=False) as hdr:
        req_path, out_path, hdr_path = req.name, out.name, hdr.name
        req.write(body)

    cmd = [
        "curl", "-sS", "-X", method,
        "--proxy", proxy,
        "-D", hdr_path,
        "-o", out_path,
        "-w", "%{http_code}",
        "-m", "25",
    ]
    for key, value in headers.items():
        cmd += ["-H", f"{key}: {value}"]
    if body:
        cmd += ["--data-binary", f"@{req_path}"]
    cmd.append(upstream + path)

    try:
        done = subprocess.run(cmd, capture_output=True, text=True)
        code = done.stdout.strip() or "599"
        if done.returncode != 0:
            return 599, {"Content-Type": "text/plain"}, done.stderr.encode("utf-8") or b"relay failed"
        with open(hdr_path, "rb") as handle:
            raw_headers = handle.read().split(b"\r\n\r\n")
        # 最后一组响应头（跳过 100-continue 之类）
        block = [b for b in raw_headers if b.strip()][-1] if raw_headers else b""
        picked = {}
        for line in block.split(b"\r\n")[1:]:
            if b":" in line:
                name, value = line.split(b":", 1)
                key = name.decode("latin-1").strip()
                if key.lower() in {"transfer-encoding", "connection", "content-encoding",
                                   "content-length", "keep-alive"}:
                    continue
                picked[key] = value.decode("latin-1").strip()
        with open(out_path, "rb") as handle:
            payload = handle.read()
        return int(code), picked, payload
    finally:
        for path_to_clean in (req_path, out_path, hdr_path):
            try:
                os.unlink(path_to_clean)
            except OSError:
                pass


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    upstream = ""
    proxy = ""

    def log_message(self, fmt, *args):
        sys.stderr.write("[relay] %s %s\n" % (self.command, self.path))
        sys.stderr.flush()

    def relay(self):
        length = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(length) if length else b""
        headers = {}
        for name in ("Authorization", "Content-Type", "X-Device"):
            if self.headers.get(name):
                headers[name] = self.headers[name]
        code, reply_headers, payload = forward(
            self.upstream, self.proxy, self.command, self.path, headers, body
        )
        self.send_response(code)
        for key, value in reply_headers.items():
            self.send_header(key, value)
        self.send_header("Content-Length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)

    do_GET = relay
    do_POST = relay
    do_PUT = relay


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--listen", default="127.0.0.1:8791")
    parser.add_argument("--upstream", default="https://sanbiao-lite-sync.2411762397.workers.dev")
    parser.add_argument("--proxy", default="socks5h://127.0.0.1:1080")
    args = parser.parse_args()
    host, port = args.listen.split(":")
    Handler.upstream = args.upstream.rstrip("/")
    Handler.proxy = args.proxy
    server = ThreadingHTTPServer((host, int(port)), Handler)
    print(f"relay {args.listen} -> {args.upstream} via {args.proxy}", flush=True)
    server.serve_forever()


if __name__ == "__main__":
    main()
