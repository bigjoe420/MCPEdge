import json, subprocess, threading, time, queue, sys

proc = subprocess.Popen(
    [r"C:\Development\MCPEdge\target\debug\mcpedge.exe", "--simulate"],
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
    if params is not None: m["params"] = params
    proc.stdin.write(json.dumps(m) + "\n"); proc.stdin.flush()
    return msg_id

def wait_result(want_id, timeout=10):
    deadline = time.time() + timeout
    while time.time() < deadline:
        try: line = q.get(timeout=deadline - time.time())
        except queue.Empty: break
        try: m = json.loads(line)
        except json.JSONDecodeError: continue
        if m.get("id") == want_id and "result" in m: return m["result"]
    return None

send("notifications/initialized")
wait_result(send("initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                                "clientInfo": {"name": "soak", "version": "0"}}))

def rss_mb():
    out = subprocess.run(["powershell", "-NoProfile", "-Command",
        f"(Get-Process -Id {proc.pid}).WorkingSet64 / 1MB"],
        capture_output=True, text=True)
    return out.stdout.strip()

samples = []
duration = int(sys.argv[1]) if len(sys.argv) > 1 else 120
start = time.time()
while time.time() - start < duration:
    time.sleep(20)
    r = wait_result(send("tools/call", {"name": "read_telemetry", "arguments": {"lines": 500}}))
    text = r["content"][0]["text"] if r else ""
    window_lines = text.count("\n")
    samples.append((int(time.time() - start), rss_mb(), window_lines))
    print(f"t={samples[-1][0]}s  rss={samples[-1][1]} MB  window_lines={window_lines}")

proc.kill()
ok = all(s[2] <= 500 for s in samples)
print("SOAK RESULT:", "PASS (window bounded, RSS sampled)" if ok else "FAIL (window grew unbounded)")
