#!/usr/bin/env python3
"""The Git server for the `git-retea` QEMU scenario (PLAN-OS 4.1, P6-468): HTTPS (TLS 1.3, the test certificate for
test.cyber.local from tls/tests/data) on 127.0.0.1:18452 (guest: 10.0.2.2:18452), in front of the real
`git http-backend` (CGI) over the bare repositories in the folder given as the first argument. Every request needs
Basic authentication with the token "tok-git" (user x-access-token, as GitHub); without it 401, with another 403.
After the first `git-upload-pack` (the guest's clone) the "other computer" pushes two commits to main, so the guest's
`git pull` has something to take."""
import base64, os, socket, ssl, subprocess, sys

D = sys.path[0] + "/../tls/tests/data"
ROOT = sys.argv[1]
GOOD = "Basic " + base64.b64encode(b"x-access-token:tok-git").decode()
ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
ctx.minimum_version = ssl.TLSVersion.TLSv1_3
ctx.load_cert_chain(D + "/ec.pem", D + "/ec.key")
srv = socket.socket()
srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
srv.bind(("127.0.0.1", 18452))
srv.listen(4)
advanced = False


def advance():
    """Two commits on main from another clone (the guest's pull must take them)."""
    w = ROOT + "/alt"
    env = dict(os.environ, GIT_AUTHOR_NAME="Alt", GIT_AUTHOR_EMAIL="alt@example.invalid", GIT_COMMITTER_NAME="Alt",
               GIT_COMMITTER_EMAIL="alt@example.invalid", GIT_CONFIG_NOSYSTEM="1", HOME=ROOT)
    run = lambda *a: subprocess.run(a, cwd=w, env=env, check=True, capture_output=True)
    subprocess.run(["git", "clone", "-q", ROOT + "/Adriancu91/proba.git", w], env=env, check=True, capture_output=True)
    with open(w + "/mare.txt") as f:
        lines = f.readlines()
    lines[50] = "rand 50 de pe alt calculator\n"
    with open(w + "/mare.txt", "w") as f:
        f.writelines(lines)
    run("git", "rm", "-q", "docs/adanc/a.txt")
    os.makedirs(w + "/nou", exist_ok=True)
    with open(w + "/nou/n.txt", "w") as f:
        f.write("nou de pe alt calculator\n")
    run("git", "add", "-A")
    run("git", "commit", "-qm", "alt calculator 1")
    with open(w + "/nou/n.txt", "a") as f:
        f.write("a doua\n")
    run("git", "commit", "-qam", "alt calculator 2")
    run("git", "push", "-q", "origin", "main")
    print("git-test-server: main avansat cu 2 commit-uri (alt calculator)", flush=True)


def handle(method, path, h, body):
    if h.get("host") != "test.cyber.local:18452" and h.get("host") != "test.cyber.local":
        return 400, {}, b"host gresit\n"
    auth = h.get("authorization")
    if not auth:
        return 401, {"WWW-Authenticate": 'Basic realm="GitHub"'}, b"cere autentificare\n"
    if auth != GOOD:
        return 403, {}, b"token gresit\n"
    p, _, q = path.partition("?")
    env = dict(os.environ, GIT_PROJECT_ROOT=ROOT, GIT_HTTP_EXPORT_ALL="1", REQUEST_METHOD=method, PATH_INFO=p,
               QUERY_STRING=q, REMOTE_USER="x-access-token", REMOTE_ADDR="10.0.2.15",
               CONTENT_TYPE=h.get("content-type", ""), CONTENT_LENGTH=str(len(body)), GIT_CONFIG_NOSYSTEM="1", HOME=ROOT)
    out = subprocess.run(["git", "http-backend"], input=body, env=env, capture_output=True).stdout
    head, _, data = out.partition(b"\r\n\r\n")
    status, hdrs = 200, {}
    for l in head.decode("latin-1").split("\r\n"):
        k, _, v = l.partition(":")
        if k.lower() == "status":
            status = int(v.split()[0])
        elif k:
            hdrs[k.strip()] = v.strip()
    return status, hdrs, data


while True:
    raw, _ = srv.accept()
    raw.settimeout(20)
    try:
        conn = ctx.wrap_socket(raw, server_side=True)
        data = b""
        while b"\r\n\r\n" not in data:
            d = conn.recv(4096)
            if not d:
                break
            data += d
        head, _, body = data.partition(b"\r\n\r\n")
        lines = head.decode("latin-1").split("\r\n")
        h = {}
        for l in lines[1:]:
            k, _, v = l.partition(":")
            h[k.strip().lower()] = v.strip()
        want = int(h.get("content-length", 0))
        while len(body) < want:
            d = conn.recv(65536)
            if not d:
                break
            body += d
        method, path, _ = lines[0].split(" ")
        status, hdrs, payload = handle(method, path, h, body)
        extra = "".join(f"{k}: {v}\r\n" for k, v in hdrs.items() if k.lower() not in ("content-length", "connection")).encode()
        conn.sendall(b"HTTP/1.1 %d X\r\n%sContent-Length: %d\r\nConnection: close\r\n\r\n" % (status, extra, len(payload)) + payload)
        print("git-test-server:", method, path, status, len(payload), flush=True)
        conn.unwrap()
        if method == "POST" and path.endswith("/git-upload-pack") and status == 200 and not advanced:
            advanced = True
            advance()
    except Exception as e:
        print("git-test-server:", type(e).__name__, e, file=sys.stderr, flush=True)
    finally:
        raw.close()
