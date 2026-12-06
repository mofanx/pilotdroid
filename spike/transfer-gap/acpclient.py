#!/usr/bin/env python3
"""acpclient——devin-cli ACP 冻结loop测量级驱动(§158 L2管线)

设计纪律(p1冻结框架+p3成本结构尺):
- 冻结三件套:prompt模板/prompt内嵌loop规则/模型(默认SWE-2.1免费窗口);
- transcript全落盘:每行JSON-RPC进出都录——第三方可复现证据底线;
- 权限请求auto-approve(测量无人值守前提;ACP协议设计内客户端职责);
- in-process隔离:每run独立进程,零daemon串扰。
"""
import subprocess, json, sys, os, time, threading

class AcpSession:
    def __init__(self, cwd, model=None, logpath=None):
        cmd = ["devin", "acp", "--process-model", "in-process"]
        if model: cmd += ["--model", model]
        # §217僵尸根因焊死:text=True默认strict UTF-8——agent输出非UTF-8字节时
        # stdout迭代器UnicodeDecodeError逃逸_readloop线程→session挂死僵尸化(run1实证)
        self.p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.DEVNULL, text=True, bufsize=1,
                                  errors="replace")
        self.rid = 0
        self.log = open(logpath, "a") if logpath else None
        self.cwd = cwd
        self.session_id = None
        self._pending = {}
        self.updates = []  # session/update 流——transcript核心
        self._lock = threading.Lock()
        self._reader = threading.Thread(target=self._readloop, daemon=True)
        self._reader.start()

    def _rec(self, direction, obj):
        if self.log:
            self.log.write(json.dumps({"t": time.time(), "dir": direction, "msg": obj},
                                      ensure_ascii=False) + "\n")
            self.log.flush()

    def _readloop(self):
        for line in self.p.stdout:
            line = line.strip()
            if not line: continue
            try: msg = json.loads(line)
            except Exception: continue
            self._rec("in", msg)
            if "method" in msg and msg.get("id") is not None:
                # agent→client请求:权限auto-approve,其余拒
                if msg["method"] == "session/request_permission":
                    opts = msg.get("params", {}).get("options", [])
                    allow = next((o for o in opts if "allow" in str(o.get("kind", "")) or
                                  "allow" in str(o.get("name", "")).lower()), opts[0] if opts else None)
                    self._respond(msg["id"], {"outcome": {"outcome": "selected",
                                  "optionId": allow.get("optionId") if allow else None}})
                elif msg["method"] in ("fs/read_text_file",):
                    self._respond(msg["id"], {"content": ""})
                else:
                    self._respond(msg["id"], None)
            elif "method" in msg:
                if msg["method"] == "session/update":
                    with self._lock:
                        self.updates.append(msg.get("params", {}))
            elif msg.get("id") is not None:
                with self._lock:
                    self._pending[msg["id"]] = msg

    def _respond(self, rid, result):
        self._write({"jsonrpc": "2.0", "id": rid, "result": result or {}})

    def _write(self, obj):
        self._rec("out", obj)
        self.p.stdin.write(json.dumps(obj) + "\n")
        self.p.stdin.flush()

    def call(self, method, params, timeout=120):
        self.rid += 1
        rid = self.rid
        self._write({"jsonrpc": "2.0", "id": rid, "method": method, "params": params})
        t0 = time.time()
        while time.time() - t0 < timeout:
            with self._lock:
                if rid in self._pending:
                    return self._pending.pop(rid)
            time.sleep(0.2)
        raise TimeoutError(f"acp call {method} timeout")

    def open(self):
        r = self.call("initialize", {"protocolVersion": 1,
                      "clientCapabilities": {"fs": {"readTextFile": True, "writeTextFile": False},
                                             "terminal": False}})
        r2 = self.call("session/new", {"cwd": self.cwd, "mcpServers": []})
        res = r2.get("result", {})
        self.session_id = res.get("sessionId")
        return self.session_id

    def prompt(self, text, timeout=1800):
        """冻结prompt发射——阻塞至stopReason;updates流为transcript"""
        r = self.call("session/prompt", {"sessionId": self.session_id,
                      "prompt": [{"type": "text", "text": text}]}, timeout=timeout)
        return r

    def close(self):
        try: self.p.kill(); self.p.wait(timeout=5)
        except Exception: pass
        if self.log: self.log.close()

if __name__ == "__main__":
    # hello管线:selftest——最小任务证链路
    logp = sys.argv[1] if len(sys.argv) > 1 else "/tmp/acp-hello.jsonl"
    s = AcpSession("/tmp", logpath=logp)
    try:
        sid = s.open()
        print(f"session: {sid}", flush=True)
        r = s.prompt("用exec工具运行 echo ACP-HELLO-OK 然后把输出原文告诉我,不要做其他事。", timeout=600)
        print(f"prompt-result: {json.dumps(r.get('result', r), ensure_ascii=False)[:200]}", flush=True)
        texts = []
        for u in s.updates:
            upd = u.get("update", {})
            if upd.get("sessionUpdate") == "agent_message_chunk":
                texts.append(upd.get("content", {}).get("text", ""))
        joined = "".join(texts)
        print(f"agent-text({len(joined)}chars): {joined[:300]}", flush=True)
        print("HELLO-OK" if "ACP-HELLO-OK" in joined else "HELLO-UNCERTAIN", flush=True)
    finally:
        s.close()
