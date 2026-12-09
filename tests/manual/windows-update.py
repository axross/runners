"""Qualify the production native MSI handoff with a local rehearsal feed.

Run as the disposable Windows user after implementation is complete.
"""

import argparse
import ctypes
import json
import os
import subprocess
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

BASE = "http://127.0.0.1:8765"
VERSION = "1.2.1"
MSI = f"marshal-{VERSION}-windows-x64.msi"
GUI_ARGS = ["--sign-in", "", "two words", 'embedded"quote', "ends in space and slash\\"]


def serve(directory):
    msi = directory / MSI
    signature = (directory / (MSI + ".sig")).read_text(encoding="ascii").strip()
    artifact = msi.read_bytes()
    feed = json.dumps({
        "version": VERSION,
        "platforms": {"windows-x86_64": {
            "url": f"{BASE}/download/{MSI}", "signature": signature,
        }},
    }).encode()

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path == "/latest.json":
                body, kind = feed, "application/json"
            elif self.path == f"/download/{MSI}":
                print("MSI requested. Capture baseline PIDs and state first.", flush=True)
                if input("Type OFFER to send the selected MSI bytes: ") != "OFFER":
                    self.send_error(409)
                    return
                body, kind = artifact, "application/octet-stream"
            else:
                self.send_error(404)
                return
            self.send_response(200)
            self.send_header("Content-Type", kind)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

    with HTTPServer(("127.0.0.1", 8765), Handler) as server:
        print(f"Serving {MSI} at {BASE}. Ctrl+C ends the server.", flush=True)
        server.serve_forever()


def arguments(command):
    count = ctypes.c_int()
    parse = ctypes.windll.shell32.CommandLineToArgvW
    parse.argtypes = [ctypes.c_wchar_p, ctypes.POINTER(ctypes.c_int)]
    parse.restype = ctypes.POINTER(ctypes.c_wchar_p)
    result = parse(command, ctypes.byref(count))
    if not result:
        raise ctypes.WinError()
    try:
        return result[:count.value]
    finally:
        ctypes.windll.kernel32.LocalFree(ctypes.cast(result, ctypes.c_void_p))


def snapshot(app, expected_agent):
    query = """
    $ErrorActionPreference = 'Stop'
    [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
    $rows = @(Get-CimInstance Win32_Process -Filter "Name='marshal-app.exe'" |
      Select-Object ProcessId, ParentProcessId, ExecutablePath, CommandLine)
    ConvertTo-Json -InputObject $rows -Compress
    """
    rows = json.loads(subprocess.check_output(
        ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", query],
        encoding="utf-8",
    ))
    running = []
    for row in rows:
        if not row["ExecutablePath"] or Path(row["ExecutablePath"]) != app:
            raise SystemExit(f"Unexpected Marshal process: {row}")
        row["argv"] = arguments(row["CommandLine"])[1:]
        running.append(row["argv"])
    print(json.dumps(rows, indent=2))
    if len(running) != 2 or running.count(GUI_ARGS) != 1:
        raise SystemExit("Expected one installed GUI with the original argument vector and one agent.")
    running.remove(GUI_ARGS)
    agent = running[0]
    if agent not in (["agent", "running"], ["agent", "stopped"]):
        raise SystemExit("Expected one installed agent.")
    if expected_agent and agent[1] != expected_agent:
        raise SystemExit(f"Expected the replacement agent to launch {expected_agent}.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    commands.add_parser("serve").add_argument("directory", type=Path)
    commands.add_parser("launch")
    commands.add_parser("snapshot").add_argument("--expect-agent", choices=["running", "stopped"])
    args = parser.parse_args()
    if args.action == "serve":
        serve(args.directory)
        return
    if os.name != "nt":
        parser.error("launch and snapshot require Windows")
    app = Path(os.environ["LOCALAPPDATA"]) / "Programs" / "marshal" / "marshal-app.exe"
    if args.action == "launch":
        child = subprocess.Popen([str(app), *GUI_ARGS])
        print(f"Started GUI PID {child.pid} with {json.dumps(GUI_ARGS)}")
    else:
        snapshot(app, args.expect_agent)


if __name__ == "__main__":
    main()
