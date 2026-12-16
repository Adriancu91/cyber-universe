#!/usr/bin/env python3
"""Adds TLS between the test runner and the WPT server, both on this machine.

The runner (`examples/wpt.rs`) is written with the standard library only, which has no TLS: it connects to
127.0.0.1:(port + 10000) and this script passes everything on to 127.0.0.1:port with TLS, checking the certificate
against the WPT copy's own authority. Listens on 127.0.0.1 only.

    python3 tls_local.py <WPT copy> [port ...]
"""
import asyncio
import ssl
import sys


async def pump(r, w):
    try:
        while data := await r.read(65536):
            w.write(data)
            await w.drain()
    except (OSError, ssl.SSLError):
        pass
    finally:
        try:
            w.close()
        except OSError:
            pass


async def main():
    root, ports = sys.argv[1], [int(p) for p in sys.argv[2:]] or [8443, 8444, 8889]
    context = ssl.create_default_context(cafile=f"{root}/tools/certs/cacert.pem")
    # The WPT authority is an old-style certificate: checked, but not by the strictest rules of form.
    context.verify_flags &= ~ssl.VERIFY_X509_STRICT

    def handler(port):
        async def handle(r, w):
            try:
                r2, w2 = await asyncio.open_connection("127.0.0.1", port, ssl=context, server_hostname="web-platform.test")
            except (OSError, ssl.SSLError) as e:
                print(port, e, file=sys.stderr)
                w.close()
                return
            await asyncio.gather(pump(r, w2), pump(r2, w))
        return handle

    servers = [await asyncio.start_server(handler(p), "127.0.0.1", p + 10000) for p in ports]
    await asyncio.gather(*(s.serve_forever() for s in servers))


asyncio.run(main())
