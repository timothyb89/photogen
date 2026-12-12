"""Serve the built browser page from this machine, as its host serves it.

Sends the headers that the page's `_headers` file gives every address
(`/*`), so that the page is cross-origin isolated here as on Cloudflare
Pages and the image models run on threads. Only this machine can reach it.

    uv run --no-project python tools/serve.py out/web 8765
"""

import functools
import http.server
import sys
from pathlib import Path


def headers_for_all(folder: Path) -> list[tuple[str, str]]:
    """The headers `_headers` sets under `/*`, or none without the file."""
    path = folder / "_headers"
    if not path.exists():
        return []
    found, inside = [], False
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        if not line[0].isspace():
            inside = line.strip() == "/*"
        elif inside and ":" in line:
            name, value = line.strip().split(":", 1)
            found.append((name.strip(), value.strip()))
    return found


def main() -> None:
    folder, port = Path(sys.argv[1]), int(sys.argv[2])
    extra = headers_for_all(folder)

    class Handler(http.server.SimpleHTTPRequestHandler):
        def end_headers(self) -> None:
            for name, value in extra:
                self.send_header(name, value)
            super().end_headers()

    serve = functools.partial(Handler, directory=str(folder))
    print(f"serving {folder} at http://127.0.0.1:{port}/ with {', '.join(n for n, _ in extra) or 'no extra headers'}")
    http.server.ThreadingHTTPServer(("127.0.0.1", port), serve).serve_forever()


if __name__ == "__main__":
    main()
