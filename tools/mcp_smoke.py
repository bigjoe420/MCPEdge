import json, subprocess, sys, threading, time, queue

# Usage: python tools/mcp_smoke.py [--port COM99]   (default: --simulate)
# Env: MCPEDGE_BIN overrides the server executable path.
import os
args = sys.argv[1:]
binary = os.environ.get("MCPEDGE_BIN", r"C:\Development\MCPEdge\target\debug\mcpedge.exe")
server_cmd = [binary] + args if args else \
             [binary, "--simulate", "--allow-write", "--allowlist", "restart"]

proc = subprocess.Popen(
    server_cmd,
    stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, bufsize=1)

q = queue.Queue()
def reader():
    for line in proc.stdout:
        q.put(line)
threading.Thread(target=reader, daemon=True).start()

msg_id = 0
def send(method, params=None):
    global msg_id
    msg_id += 1
    m = {"jsonrpc": "2.0", "id": msg_id, "method": method}
    if params is not None:
        m["params"] = params
    proc.stdin.write(json.dumps(m) + "\n")
    proc.stdin.flush()
    return msg_id

def wait_result(want_id, timeout=10):
    deadline = time.time() + timeout
    while time.time() < deadline:
        try:
            line = q.get(timeout=deadline - time.time())
        except queue.Empty:
            break
        try:
            m = json.loads(line)
        except json.JSONDecodeError:
            continue
        if m.get("id") == want_id and "result" in m:
            return m["result"]
    return None

time.sleep(3)  # let simulated telemetry accumulate

send("notifications/initialized")
r = wait_result(send("initialize", {"protocolVersion": "2025-11-25",
    "capabilities": {}, "clientInfo": {"name": "smoke", "version": "0"}}))
print("SERVER INFO:", json.dumps(r.get("serverInfo", {})))

r = wait_result(send("tools/list"))
print("TOOLS:", [t["name"] for t in r["tools"]])

r = wait_result(send("tools/call", {"name": "list_devices", "arguments": {}}))
print("\n--- list_devices ---")
print(r["content"][0]["text"])

r = wait_result(send("tools/call", {"name": "read_telemetry", "arguments": {"lines": 5}}))
print("\n--- read_telemetry(5) ---")
print(r["content"][0]["text"])

r = wait_result(send("tools/call", {"name": "analyze_crash", "arguments": {}}))
print("\n--- analyze_crash ---")
print(r["content"][0]["text"])

r = wait_result(send("tools/call", {"name": "send_command", "arguments": {"command": "restart"}}))
print("\n--- send_command(restart) ---")
print(json.dumps(r["content"][0], indent=1)[:300] if r else "(no result; likely no command channel in this mode)")

r = wait_result(send("tools/call", {"name": "send_command", "arguments": {"command": "format_flash"}}))
print("\n--- send_command(format_flash, off-allowlist) ---")
print(json.dumps(r["content"][0], indent=1)[:300])

proc.kill()
print("\nSMOKE RESULT: PASS")
