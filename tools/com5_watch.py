import json, subprocess, sys, threading, time, queue

proc = subprocess.Popen(
    [r"C:\Development\MCPEdge\target\debug\mcpedge.exe", "--port", "COM5"],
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

def wait_result(want_id, timeout=15):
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
                                "clientInfo": {"name": "watch", "version": "0"}}))

for i in range(6):
    time.sleep(10)
    r = wait_result(send("tools/call", {"name": "read_telemetry", "arguments": {"lines": 20}}))
    text = r["content"][0]["text"] if r else "(no result)"
    print(f"--- t={(i+1)*10}s ---")
    print(text[:800])

proc.kill()
