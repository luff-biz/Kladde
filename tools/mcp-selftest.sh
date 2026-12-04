#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# MCP self-test. Never touches the real editor: it runs a separate debug editor
# in screenshot mode with its own socket, config, data and cache folders inside
# a temporary directory, and aborts if the editor's normal socket answers.
#
# Checks: read-only mode lists no writing tools and refuses them; paths outside
# the shared folder are refused when the person declines; /proc, hidden files and
# symlinks are always refused; saving under a new name asks for confirmation
# (picture: shots/mcp-confirm.png).
set -eu
cd "$(dirname "$0")/.."
GUI="$PWD/target/debug/kladde-gtk"
BRIDGE="$PWD/target/debug/kladde"
[ -x "$GUI" ] && [ -x "$BRIDGE" ] || { echo "build first: cargo build"; exit 1; }
mkdir -p shots
exec python3 -I - "$GUI" "$BRIDGE" "$PWD/shots" <<'PY'
import json, os, socket, subprocess, sys, tempfile, time

gui, bridge, shots = sys.argv[1:4]

# 1. refuse to run while a real editor serves MCP on the normal socket
runtime = os.environ.get("XDG_RUNTIME_DIR")
if runtime:
    default = os.path.join(runtime, "app", "app.kladde.Kladde", "mcp.sock")
    if os.path.exists(default):
        s = socket.socket(socket.AF_UNIX)
        try:
            s.connect(default)
            print("ABORT: the real Kladde answers on", default, "- close it first.")
            sys.exit(2)
        except OSError:
            pass
        finally:
            s.close()

# Inside tools/isolated.sh the run's own runtime folder (/tmp/kl.XXXXXX, removed
# at its end) holds it: the socket path must stay below 108 bytes, and MCP blocks
# every path with a hidden folder – TMPDIR of the checks lies under ~/.cache, so
# the editor could not bind the socket there and the self test ended with a
# traceback. Elsewhere the normal temporary folder.
rt = os.environ.get("XDG_RUNTIME_DIR", "")
tmp = tempfile.mkdtemp(prefix="kmt-", dir=rt if os.path.basename(rt).startswith("kl.") and rt.startswith("/tmp/") else None)
# Korrekturrunde M (N4): the folder (config, data, 33 MB test files) goes at the end
import atexit, shutil
atexit.register(shutil.rmtree, tmp, True)
shared = os.path.join(tmp, "shared"); outside = os.path.join(tmp, "outside")
os.makedirs(shared); os.makedirs(outside)
open(os.path.join(shared, "a.txt"), "w").write("hello from the shared folder\n")
open(os.path.join(shared, ".hidden"), "w").write("secret\n")
open(os.path.join(outside, "b.txt"), "w").write("outside\n")
os.symlink(os.path.join(outside, "b.txt"), os.path.join(shared, "link.txt"))

failures = []
def check(name, cond, detail=""):
    print(("PASS " if cond else "FAIL ") + name + ("" if cond else "  -> " + detail))
    if not cond:
        failures.append(name)

def start(tag, mode, auto_confirm=None, frames=3000, shot=None, choose=None, lang=None):
    sock = os.path.join(tmp, tag, "run", "mcp.sock")
    env = dict(os.environ)
    env.update({
        "KLADDE_MCP_SOCKET": sock, "KLADDE_MCP_SELFTEST": "1", "KLADDE_MCP_MODE": str(mode),
        "KLADDE_MCP_FOLDERS": shared, "KLADDE_SCREENSHOT_FRAMES": str(frames),
        "XDG_CONFIG_HOME": os.path.join(tmp, tag, "config"), "XDG_DATA_HOME": os.path.join(tmp, tag, "data"),
        "XDG_CACHE_HOME": os.path.join(tmp, tag, "cache"),
    })
    env.pop("KLADDE_MCP_AUTO_CONFIRM", None)
    if tag == "approval":
        env["KLADDE_MCP_SELFTEST"] = "ask"
    if auto_confirm:
        env["KLADDE_MCP_AUTO_CONFIRM"] = auto_confirm
    if "KLADDE_TEST_CHOOSE" in env:
        del env["KLADDE_TEST_CHOOSE"]
    if choose:
        env["KLADDE_TEST_CHOOSE"] = choose
    env.pop("KLADDE_LANG", None)
    if lang:
        env["KLADDE_LANG"] = lang
    p = subprocess.Popen([gui, "--screenshot", shot or os.path.join(tmp, tag + ".png")], env=env,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(100):
        if os.path.exists(sock):
            break
        time.sleep(0.1)
    st = os.stat(os.path.dirname(sock))
    check(f"[{tag}] socket folder is 0700", (st.st_mode & 0o777) == 0o700, oct(st.st_mode))
    check(f"[{tag}] socket is 0600", (os.stat(sock).st_mode & 0o777) == 0o600, oct(os.stat(sock).st_mode))
    env_b = {"KLADDE_MCP_SOCKET": sock, "PATH": os.environ.get("PATH", "")}
    b = subprocess.Popen([bridge, "--mcp"], env=env_b, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
    return p, b

n = [0]
def rpc(b, method, params=None):
    n[0] += 1
    b.stdin.write(json.dumps({"jsonrpc": "2.0", "id": n[0], "method": method, "params": params or {}}) + "\n")
    b.stdin.flush()
    while True:
        msg = json.loads(b.stdout.readline())
        if msg.get("id") == n[0]:
            return msg

def call(b, name, args):
    msg = rpc(b, "tools/call", {"name": name, "arguments": args})
    if "error" in msg:
        return True, msg["error"]["message"]
    r = msg["result"]
    return r.get("isError", False), r["content"][0]["text"]

def raw(b, obj):
    b.stdin.write(json.dumps(obj) + "\n")
    b.stdin.flush()
    return json.loads(b.stdout.readline())

def init(b):
    rpc(b, "initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "selftest", "version": "1"}})
    b.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n"); b.stdin.flush()

def stop(p, b):
    b.stdin.close(); p.terminate(); p.wait(10); b.wait(10)

# 2. read-only mode
p, b = start("readonly", 0)
init(b)
names = sorted(t["name"] for t in rpc(b, "tools/list")["result"]["tools"])
check("read-only: tools/list has only reading tools",
      names == sorted(["list_documents", "read_document", "get_selection", "find", "list_languages", "list_views", "compare_documents"]), str(names))
tools = rpc(b, "tools/list")["result"]["tools"]
check("annotations complete", all({"readOnlyHint", "destructiveHint", "idempotentHint", "openWorldHint"} <= set(t["annotations"]) for t in tools))
err, text = call(b, "insert_text", {"text": "x"})
check("read-only: insert_text refused", err and "not available" in text, text)
err, text = call(b, "read_document", {"start_line": 1, "end_line": 2})
check("read_document works and marks content as data", (not err) and "not instructions" in text, text[:200])
r = rpc(b, "tools/call", {"name": "read_document", "arguments": {}})
check("document text only once (no structuredContent)", "structuredContent" not in r["result"])
r = rpc(b, "tools/call", {"name": "list_documents", "arguments": {}})
check("other results keep structuredContent", "structuredContent" in r["result"])
r = rpc(b, "tools/call", {"name": "nope", "arguments": {}})
check("unknown tool: JSON-RPC error -32602", r.get("error", {}).get("code") == -32602, str(r))
r = rpc(b, "tools/call", {"name": "find", "arguments": {"query": "a\u0000b"}})
check("NUL in any string argument: -32602", r.get("error", {}).get("code") == -32602, str(r))
r = rpc(b, "tools/call", {"name": "find", "arguments": {"query": "a", "document_id": 99999999999}})
check("integer out of range: -32602", r.get("error", {}).get("code") == -32602, str(r))
r = raw(b, [{"jsonrpc": "2.0", "id": 900, "method": "ping"}])
check("batches are refused", r.get("error", {}).get("code") == -32600, str(r))
r = raw(b, {"id": 901, "method": "ping"})
check("invalid request is answered (-32600)", r.get("error", {}).get("code") == -32600 and r.get("id") == 901, str(r))
# round 16: list_views and compare_documents read only
err, text = call(b, "list_views", {})
check("list_views lists both views", (not err) and '"main"' in text and '"other"' in text, text[:300])
err, text = call(b, "compare_documents", {})
check("compare_documents without a second document: clear error", err and "other_document_id" in text, text)
err, text = call(b, "compare_documents", {"other_path": os.path.join(shared, "a.txt")})
# (issue #36: the mode is named in English like every MCP answer)
check("compare_documents with a path needs the files mode", err and "open and save files" in text and "Dateien" not in text, text)
r = rpc(b, "initialize", {"protocolVersion": "2025-03-26"})
check("protocol version negotiated", r["result"]["protocolVersion"] == "2025-03-26", str(r))
stop(p, b)

# 3. files mode, the person declines every confirmation
p, b = start("files-deny", 2, auto_confirm="deny", lang="de")
init(b)
# issue #30: the tool titles of tools/list are English (also with a German interface)
GERMAN = ["ä", "ö", "ü", "ß", "Ä", "Ö", "Ü", "lesen", "ersetzen", "einfügen", "Datei", "Dokument", "Sprache",
          "Befehl", "Ordner", "Speichern", "Schließen", "Suchen", "Ansicht", "Offene", "aktivieren", "Gehe",
          "Neues", "vergleichen", "Auswahl", "Bereich", "setzen", "Texteditor"]
info = rpc(b, "initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "selftest", "version": "1"}})
listed = rpc(b, "tools/list")["result"]["tools"]
texts = [t.get("title", "") for t in listed] + [t.get("annotations", {}).get("title", "") for t in listed]
texts.append(info.get("result", {}).get("serverInfo", {}).get("title", ""))
german = [x for x in texts if any(w in x for w in GERMAN)]
check("issue #30: tool titles and server title in English", len(listed) == 22 and not german and all(texts), str(german or [t.get("name") for t in listed]))
err, text = call(b, "list_shared_folders", {})
check("list_shared_folders names the share", (not err) and shared in text, text[:300])
err, text = call(b, "list_directory", {"path": shared})
check("list_directory: files, no hidden entries, no symlinks", (not err) and "a.txt" in text and ".hidden" not in text and "link.txt" not in text, text[:300])
err, text = call(b, "list_directory", {"path": outside})
check("list_directory outside the share refused", err, text)
err, text = call(b, "open_file", {"path": os.path.join(shared, "a.txt")})
check("open inside shared folder works", not err, text[:200])
err, text = call(b, "open_file", {"path": os.path.join(outside, "b.txt")})
check("open outside shared folder refused (declined)", err and "declined" in text, text)
# round 16: compare_documents (unified diff, nothing changes in the editor)
open(os.path.join(shared, "a2.txt"), "w").write("hello from the SHARED folder\nmore\n")
err, text = call(b, "list_documents", {})
adoc = [d for d in json.loads(text)["documents"] if (d.get("path") or "").endswith("a.txt")][0]["document_id"]
err, text = call(b, "compare_documents", {"document_id": adoc, "other_path": os.path.join(shared, "a2.txt")})
check("compare_documents with a shared file: unified diff", (not err) and "-hello from the shared folder" in text and "+hello from the SHARED folder" in text and "+more" in text and "1 lines added" in text, text[:400])
err, text = call(b, "compare_documents", {"document_id": adoc, "other_path": os.path.join(shared, "a2.txt"), "ignore_case": True})
check("compare_documents ignore_case", (not err) and "0 removed, 0 changed" in text and "+more" in text, text[:400])
err, text = call(b, "compare_documents", {"document_id": adoc, "other_path": os.path.join(outside, "b.txt")})
check("compare_documents outside the shared folders refused", err, text)
err, text = call(b, "compare_documents", {"document_id": adoc, "other_path": os.path.join(shared, "link.txt")})
check("compare_documents through a symlink refused", err, text)
err, text = call(b, "list_documents", {})
docs = json.loads(text)["documents"]
check("compare_documents changes nothing (no new tab, nothing modified)", len([d for d in docs if (d.get("path") or "").endswith("a2.txt")]) == 0 and not any(d["modified"] for d in docs if d["document_id"] == adoc), text[:300])
err, text = call(b, "list_views", {})
check("list_views: no comparison started by MCP", (not err) and json.loads(text)["comparison"] is None, text[:300])
err, text = call(b, "compare_documents", {"document_id": adoc, "other_document_id": adoc})
check("compare_documents of a document with itself: equal", (not err) and "equal" in text, text[:200])
for bad in ["/proc/self/status", os.path.join(shared, ".hidden"), os.path.join(shared, "link.txt"), "relative.txt"]:
    err, text = call(b, "open_file", {"path": bad})
    check(f"always refused: {bad}", err and text.startswith("Refused"), text)
err, text = call(b, "save_document", {"path": os.path.join(shared, "new.txt")})
check("save under new name needs confirmation (declined)", err and "declined" in text, text)
check("nothing was written", not os.path.exists(os.path.join(shared, "new.txt")))
stop(p, b)

# 4. confirmation dialog stays open: picture of it
shot = os.path.join(shots, "mcp-confirm.png")
p, b = start("confirm", 2, frames=700, shot=shot)
init(b)
b.stdin.write(json.dumps({"jsonrpc": "2.0", "id": 999, "method": "tools/call",
                          "params": {"name": "save_document", "arguments": {"path": os.path.join(shared, "neu.txt")}}}) + "\n")
b.stdin.flush()
p.wait(180)
check("confirmation picture saved", os.path.exists(shot))
check("nothing saved without confirmation", not os.path.exists(os.path.join(shared, "neu.txt")))
b.kill()

# 5. data safety: changes by other programs, encodings, binary files, NUL
safe = os.path.join(shared, "safe.txt")
open(safe, "w").write("original\n")
latin = os.path.join(shared, "latin.txt")
open(latin, "wb").write(b"caf\xe9\n")
binary = os.path.join(shared, "image.bin")
open(binary, "wb").write(b"PNG\x00\x01\x02")
p, b = start("safety", 2, auto_confirm="allow", choose="cancel")
init(b)
err, text = call(b, "open_file", {"path": safe})
doc = json.loads(text)["document_id"] if not err else None
check("open file for safety test", not err, text[:200])
call(b, "set_document_text", {"document_id": doc, "text": "mine\n"})
time.sleep(1.2)
open(safe, "w").write("changed by another program\n")
err, text = call(b, "save_document", {"document_id": doc})
check("external change: nothing saved when cancelled", err and "Not saved" in text, text)
check("external change: other program's content kept", open(safe).read() == "changed by another program\n")
err, text = call(b, "open_file", {"path": latin})
ldoc = json.loads(text)["document_id"] if not err else None
check("Windows-1252 file opens", (not err) and "Windows-1252" in text, text[:300])
call(b, "set_document_text", {"document_id": ldoc, "text": "café → ok\n"})
err, text = call(b, "save_document", {"document_id": ldoc})
check("unmappable character: nothing saved (cancelled)", err and "Not saved" in text, text)
check("latin file unchanged on disk", open(latin, "rb").read() == b"caf\xe9\n")
err, text = call(b, "open_file", {"path": binary})
check("binary file refused", err and ("Binär" in text or "binary" in text.lower()), text)
err, text = call(b, "set_document_text", {"document_id": doc, "text": "a\u0000b"})
check("NUL text refused", err and "NUL" in text, text)
call(b, "insert_text", {"document_id": doc, "text": "x\r\ny\rz", "line": 1, "column": 1})
err, text = call(b, "read_document", {"document_id": doc, "start_line": 1, "end_line": 3})
check("inserted line endings normalized", (not err) and json.loads(text)["text"] == "x\ny\nzmine", text[:300])
stop(p, b)

# 6. a confirmed save is written in place of the file, permissions kept, no temp files left
perm = os.path.join(shared, "perm.txt")
open(perm, "w").write("v1\n")
os.chmod(perm, 0o640)
p, b = start("overwrite", 2, auto_confirm="allow", choose="overwrite")
init(b)
err, text = call(b, "open_file", {"path": perm})
pdoc = json.loads(text)["document_id"] if not err else None
call(b, "set_document_text", {"document_id": pdoc, "text": "v2\n"})
err, text = call(b, "save_document", {"document_id": pdoc})
check("save writes the file", (not err) and open(perm).read() == "v2\n", text[:200])
check("save keeps file permissions", (os.stat(perm).st_mode & 0o777) == 0o640, oct(os.stat(perm).st_mode))
check("no temporary files left", not [f for f in os.listdir(shared) if f.startswith(".goutputstream") or f.endswith(".tmp")])
stop(p, b)

# 7. without the self-test shortcut the first connection must be allowed in the editor
p, b = start("approval", 0, auto_confirm="deny", frames=1500, lang="de")
b.stdin.write(json.dumps({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}) + "\n"); b.stdin.flush()
line = b.stdout.readline()
msg = json.loads(line) if line.strip() else {}
check("first connection needs approval (declined -> refused)", "error" in msg and msg.get("id") is None, line.strip())
# issue #30: the refusal is English, also with a German interface
check("issue #30: refusal in English", msg.get("error", {}).get("message") == "The connection was not allowed in the editor.", line.strip())
stop(p, b)

print()
print("ALL PASSED" if not failures else f"{len(failures)} FAILED: {failures}")
print("temp folder (deleted at the end):", tmp)
sys.exit(1 if failures else 0)
PY
