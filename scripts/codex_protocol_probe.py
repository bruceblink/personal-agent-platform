#!/usr/bin/env python3
"""Exercise pinned, real Codex using an entirely synthetic local Responses peer.

Run only through codex_protocol_isolated.sh. No accounts, keys, external model,
or user data are used. This validates protocol behavior, not model capability.
"""

import hashlib
import http.client
import http.server
import json
import os
from pathlib import Path
import pwd
import selectors
import signal
import socket
import subprocess
import sys
import threading
import time
import traceback


PACKAGE = Path("/opt/codex-package")
BINARY = str(PACKAGE / "bin/codex")
ARTIFACTS = Path("/artifacts")
EXPECTED_VERSION = "codex-cli 0.167.0"
UPSTREAM_COMMIT = "086ccc833bc9cf01024ad2dd6af7dbd421b6bf9a"
READ_ONLY = {"type": "readOnly", "networkAccess": False}
EVIDENCE = {
    "status": "running",
    "model_mode": "synthetic-local-http-sse",
    "real_model_capability_tested": False,
    "real_account_or_api_key_used": False,
    "upstream_commit": UPSTREAM_COMMIT,
    "checks": [],
}


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def save():
    (ARTIFACTS / "evidence.json").write_text(
        json.dumps(EVIDENCE, indent=2, sort_keys=True) + "\n"
    )


def passed(name, **details):
    EVIDENCE["checks"].append({"name": name, "status": "passed", **details})
    save()
    print("PASS " + name, flush=True)


def created(response_id):
    return {"type": "response.created", "response": {"id": response_id}}


def completed(response_id):
    return {"type": "response.completed", "response": {
        "id": response_id,
        "usage": {"input_tokens": 0, "output_tokens": 0, "total_tokens": 0},
    }}


def message_item(item_id, text):
    return {"type": "message", "role": "assistant", "id": item_id,
            "content": [{"type": "output_text", "text": text}]}


def assistant_events(response_id, text, fragments=None):
    item_id = "message-" + response_id
    events = [created(response_id)]
    if fragments is not None:
        events.append({"type": "response.output_item.added",
                       "item": message_item(item_id, "")})
        events.extend({"type": "response.output_text.delta", "delta": part}
                      for part in fragments)
    events.extend([
        {"type": "response.output_item.done", "item": message_item(item_id, text)},
        completed(response_id),
    ])
    return events


def command_events(response_id, call_id, command, escalated=False):
    arguments = {"cmd": command, "workdir": "/work", "yield_time_ms": 10000,
                 "max_output_tokens": 1000}
    if escalated:
        arguments.update(sandbox_permissions="require_escalated",
                         justification="Synthetic Phase 0 rejection fixture only.")
    return [created(response_id), {
        "type": "response.output_item.done",
        "item": {"type": "function_call", "call_id": call_id,
                 "name": "exec_command", "arguments": json.dumps(arguments)},
    }, completed(response_id)]


class SyntheticModel(http.server.ThreadingHTTPServer):
    daemon_threads = True

    def __init__(self):
        super().__init__(("127.0.0.1", 0), SyntheticHandler)
        self.scenario = None
        self.request_count = 0
        self.requests = []
        self.errors = []
        self.network_probe_hits = 0
        self.stop_event = threading.Event()

    def choose(self, scenario):
        self.scenario = scenario
        self.request_count = 0


class SyntheticHandler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.path == "/network-probe":
            self.server.network_probe_hits += 1
        data = b"PAP_LOCAL_FIXTURE\n"
        self.send_response(200)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_POST(self):
        try:
            require(self.path == "/v1/responses", "Unexpected model endpoint " + self.path)
            require(not self.headers.get("Authorization"), "An authorization header was sent")
            require(not self.headers.get("Content-Encoding"), "Unexpected compressed model body")
            length = int(self.headers.get("Content-Length", "0"))
            require(0 < length <= 2 * 1024 * 1024, "Model request exceeds body budget")
            body = json.loads(self.rfile.read(length))
            require(body.get("model") == "mock-model", "Unexpected model name")
            self.server.request_count += 1
            index = self.server.request_count
            scenario = self.server.scenario
            require(index <= 3, "Unexpected extra model request")
            self.server.requests.append({"scenario": scenario, "index": index, "body": body})
            response_id = "pap-" + str(scenario) + "-" + str(index)
            if scenario == "stream":
                require(index == 1, "Streaming fixture unexpectedly retried")
                events = assistant_events(response_id, "PAP synthetic stream.",
                                          ["PAP ", "synthetic ", "stream."])
            elif scenario == "approval":
                events = command_events(
                    response_id, "pap-approval-command",
                    "python3 -c 'from pathlib import Path; Path(\"/work/approval-marker\").write_text(\"unexpected\")'",
                    escalated=True,
                ) if index == 1 else assistant_events(response_id, "Synthetic approval was declined.")
            elif scenario == "cancel":
                events = command_events(
                    response_id, "pap-cancel-command",
                    "python3 /fixtures/cancel_child.py PAP_PHASE0_CANCEL_PARENT",
                ) if index == 1 else [created(response_id)]
            else:
                raise AssertionError("No synthetic scenario was selected")
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.send_header("Cache-Control", "no-cache")
            self.send_header("Connection", "close")
            self.end_headers()
            for event in events:
                encoded = ("event: " + event["type"] + "\ndata: " + json.dumps(event) + "\n\n").encode()
                self.wfile.write(encoded)
                self.wfile.flush()
                time.sleep(0.025)
            if scenario == "cancel" and index > 1:
                # Keep the real turn active if exec_command yielded its child.
                deadline = time.monotonic() + 25
                while time.monotonic() < deadline and not self.server.stop_event.wait(0.1):
                    self.wfile.write(b": synthetic fixture waiting for interrupt\n\n")
                    self.wfile.flush()
            self.close_connection = True
        except (BrokenPipeError, ConnectionResetError):
            pass  # Expected when the real App Server cancels its model stream.
        except Exception as exc:
            self.server.errors.append(str(exc))
            self.close_connection = True
            try:
                self.send_error(500, "Synthetic fixture rejected the request")
            except OSError:
                pass


class Protocol:
    def __init__(self):
        self.process = subprocess.Popen(
            [BINARY, "app-server", "--listen", "stdio://"],
            cwd="/work", stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.PIPE, bufsize=0, start_new_session=True,
            env={"PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"},
        )
        self.selector = selectors.DefaultSelector()
        self.selector.register(self.process.stdout, selectors.EVENT_READ, "stdout")
        self.selector.register(self.process.stderr, selectors.EVENT_READ, "stderr")
        self.buffer = b""
        self.frames = []
        self.next_id = 0
        self.totals = {"stdout": 0, "stderr": 0}
        self.shutting_down = False
        self.closed = False
        self.trace = (ARTIFACTS / "app-server.jsonl").open("w")
        self.stderr = (ARTIFACTS / "app-server.stderr").open("wb")
        self.allowed_approval = None

    def send(self, frame):
        self.trace.write(json.dumps({"direction": "client", "frame": frame}) + "\n")
        self.trace.flush()
        self.process.stdin.write(json.dumps(frame).encode() + b"\n")
        self.process.stdin.flush()

    def pump(self, duration=0.1):
        for key, _ in self.selector.select(duration):
            data = os.read(key.fileobj.fileno(), 65536)
            if not data:
                self.selector.unregister(key.fileobj)
                require(key.data != "stdout" or self.shutting_down,
                        "App Server closed stdout before the scenario completed")
                continue
            self.totals[key.data] += len(data)
            require(self.totals[key.data] <= 4 * 1024 * 1024, "Protocol output budget exceeded")
            if key.data == "stderr":
                self.stderr.write(data)
                self.stderr.flush()
                continue
            self.buffer += data
            while b"\n" in self.buffer:
                line, self.buffer = self.buffer.split(b"\n", 1)
                require(len(line) <= 1024 * 1024, "Protocol frame budget exceeded")
                frame = json.loads(line)
                self.trace.write(json.dumps({"direction": "server", "frame": frame}) + "\n")
                self.trace.flush()
                require(isinstance(frame, dict) and "jsonrpc" not in frame,
                        "Unexpected App Server framing")
                if "id" in frame and "method" in frame:
                    require(frame["method"] == "item/commandExecution/requestApproval"
                            and self.allowed_approval is not None,
                            "Unexpected service request; never approve it")
                    params = frame.get("params", {})
                    require(params.get("itemId") == self.allowed_approval[0]
                            and params.get("threadId") == self.allowed_approval[1],
                            "Approval scope does not match the synthetic fixture")
                self.frames.append(frame)
            require(len(self.buffer) <= 1024 * 1024, "Protocol line budget exceeded")

    def wait(self, predicate, timeout=20, since=0):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            for frame in self.frames[since:]:
                if predicate(frame):
                    return frame
            self.pump(min(0.1, max(0, deadline - time.monotonic())))
        raise AssertionError("Timed out waiting for the expected protocol frame")

    def request(self, method, params, expected_error=None, timeout=20):
        self.next_id += 1
        request_id = self.next_id
        self.send({"id": request_id, "method": method, "params": params})
        response = self.wait(lambda frame: frame.get("id") == request_id
                             and "method" not in frame, timeout=timeout)
        if expected_error is not None:
            error = response.get("error", {})
            require("result" not in response and error.get("code") == expected_error
                    and isinstance(error.get("message"), str) and bool(error["message"]),
                    "Expected structured rejection for " + method + ": " + str(response))
            return error
        require("result" in response and "error" not in response,
                "Expected success for " + method + ": " + str(response))
        return response["result"]

    def turn_done(self, thread_id, turn_id, expected_status="completed"):
        frame = self.wait(lambda item: item.get("method") == "turn/completed"
                          and item.get("params", {}).get("threadId") == thread_id
                          and item["params"].get("turn", {}).get("id") == turn_id)
        require(frame["params"]["turn"]["status"] == expected_status,
                "Unexpected terminal status: " + json.dumps(frame))
        return frame

    def close(self):
        if self.closed:
            return (EVIDENCE["shutdown"]["exit_code"] == 0
                    and not EVIDENCE["shutdown"]["forced_signals"]
                    and not EVIDENCE["shutdown"]["cleanup_errors"])
        self.shutting_down = True
        forced = []
        errors = []

        def drain(duration):
            # Cleanup must not re-enter JSON parsing or protocol assertions.
            # A malformed frame must not prevent bounded process termination.
            for key, _ in self.selector.select(duration):
                data = os.read(key.fileobj.fileno(), 65536)
                if not data:
                    self.selector.unregister(key.fileobj)
                    continue
                available = max(0, 4 * 1024 * 1024 - self.totals[key.data])
                self.totals[key.data] += len(data)
                if key.data == "stderr":
                    self.stderr.write(data[:available])
                    self.stderr.flush()
                elif available:
                    self.trace.write(json.dumps({"direction": "server-shutdown-raw",
                        "data": data[:available].decode(errors="replace")}) + "\n")
                    self.trace.flush()

        try:
            if self.process.poll() is None:
                try:
                    self.process.stdin.close()
                except BrokenPipeError:
                    pass
            for stage, duration in [(None, 8), (signal.SIGTERM, 2), (signal.SIGKILL, 2)]:
                if self.process.poll() is not None:
                    break
                if stage is not None:
                    forced.append(signal.Signals(stage).name)
                    try:
                        os.killpg(self.process.pid, stage)
                    except ProcessLookupError:
                        pass
                deadline = time.monotonic() + duration
                while self.process.poll() is None and time.monotonic() < deadline:
                    drain(0.1)
            drain(0)
        except Exception as exc:
            errors.append(str(exc))
        finally:
            if self.process.poll() is None:
                forced.append("SIGKILL")
                try:
                    os.killpg(self.process.pid, signal.SIGKILL)
                    self.process.wait(timeout=2)
                except Exception as exc:
                    errors.append(str(exc))
            for resource in (self.selector, self.trace, self.stderr,
                             self.process.stdin, self.process.stdout, self.process.stderr):
                try:
                    resource.close()
                except Exception as exc:
                    errors.append(str(exc))
            self.closed = True
        EVIDENCE["shutdown"] = {"exit_code": self.process.returncode,
                                "forced_signals": forced, "cleanup_errors": errors}
        EVIDENCE["protocol_output_bytes"] = self.totals
        return not forced and not errors and self.process.returncode == 0


def isolation_checks():
    metadata = json.loads(Path("/fixtures/isolation.json").read_text())
    require(os.getuid() == 65534, "The test must run as the isolated unprivileged uid")
    require(os.getpid() == 1, "The probe must own orphan reaping as private namespace PID 1")
    require(set(os.environ) <= {"PATH", "LANG"}, "Unexpected inherited environment keys")
    require(pwd.getpwuid(os.getuid()).pw_dir == "/home/pap-probe", "Unexpected default home")
    require(not list(Path("/home/pap-probe").iterdir()), "Synthetic home was not empty")
    require(not list(Path("/root").iterdir()), "Host root home was exposed")
    require([name for _, name in socket.if_nameindex()] == ["lo"], "An external network interface exists")
    require(len(Path("/proc/net/route").read_text().splitlines()) == 1, "An external IPv4 route exists")
    status = Path("/proc/self/status").read_text().splitlines()
    require(next(line for line in status if line.startswith("CapEff:")).split()[1] == "0000000000000000",
            "The probe retained effective capabilities")
    require(next(line for line in status if line.startswith("NoNewPrivs:")).split()[1] == "1",
            "no_new_privs was not enabled")
    namespaces = {}
    for name in ("net", "pid", "mnt"):
        namespaces[name] = os.readlink("/proc/self/ns/" + name)
        require(namespaces[name] != metadata["parent_namespaces"][name], "Namespace was not isolated: " + name)
    EVIDENCE["isolation"] = {
        "namespace_ids": namespaces, "only_loopback_interface": True,
        "no_ipv4_routes": True, "minimal_root_filesystem": True,
        "empty_synthetic_home": True, "cleared_environment": True,
        "uid": os.getuid(), "effective_capabilities": 0, "no_new_privs": True,
    }
    EVIDENCE["release_archive_sha256"] = metadata["release_archive_sha256"]
    passed("isolated unprivileged process, filesystem, credentials and network")


def schemas():
    package_metadata = json.loads((PACKAGE / "codex-package.json").read_text())
    for key, expected in {"layoutVersion": 1, "target": "x86_64-unknown-linux-musl",
                          "variant": "codex", "entrypoint": "bin/codex",
                          "execServer": "bin/codex-exec-server",
                          "resourcesDir": "codex-resources"}.items():
        require(package_metadata.get(key) == expected, "Unexpected official package layout: " + key)
    EVIDENCE["package_metadata"] = package_metadata
    EVIDENCE["release_archive_name"] = "codex-package-x86_64-unknown-linux-musl.tar.gz"
    EVIDENCE["package_companion_sha256"] = {}
    for relative in ("codex-resources/bwrap", "bin/codex-exec-server"):
        path = PACKAGE / relative
        require(path.is_file() and os.access(path, os.X_OK), "Missing package companion: " + relative)
        digest = hashlib.sha256()
        with path.open("rb") as companion:
            for chunk in iter(lambda: companion.read(1024 * 1024), b""):
                digest.update(chunk)
        EVIDENCE["package_companion_sha256"][relative] = digest.hexdigest()
    version = subprocess.check_output([BINARY, "--version"], text=True, timeout=10).strip()
    require(version == EXPECTED_VERSION, "Unpinned Codex version: " + version)
    EVIDENCE["binary_version"] = version
    EVIDENCE["binary_sha256"] = hashlib.sha256(Path(BINARY).read_bytes()).hexdigest()
    output = ARTIFACTS / "schemas"
    result = subprocess.run([BINARY, "app-server", "generate-json-schema", "--out", str(output)],
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=30)
    (ARTIFACTS / "schema-generation.stderr").write_bytes(result.stderr)
    require(result.returncode == 0, "Pinned binary could not export its JSON schemas")
    names = ["InitializeParams.json", "ThreadStartParams.json", "TurnStartParams.json",
             "TurnInterruptParams.json", "TurnCompletedNotification.json", "CommandExecParams.json"]
    parsed, digests = {}, {}
    for name in names:
        paths = list(output.rglob(name))
        require(len(paths) == 1, "Missing or ambiguous generated schema " + name)
        raw = paths[0].read_bytes()
        parsed[name] = json.loads(raw)
        digests[str(paths[0].relative_to(output))] = hashlib.sha256(raw).hexdigest()
    require(set(parsed["TurnInterruptParams.json"]["required"]) == {"threadId", "turnId"},
            "Interrupt schema contract changed")
    require("clientInfo" in parsed["InitializeParams.json"]["required"], "Initialize schema contract changed")
    require(set(parsed["TurnStartParams.json"]["required"]) == {"threadId", "input"},
            "Turn start schema contract changed")
    EVIDENCE["schema_sha256"] = digests
    passed("fixed real binary exports the expected protocol schemas")


def start_thread(protocol):
    result = protocol.request("thread/start", {
        "cwd": "/work", "model": "mock-model", "modelProvider": "pap_fixture",
        "sandbox": "read-only", "approvalPolicy": "on-request",
        "approvalsReviewer": "user", "ephemeral": True,
    })
    require(isinstance(result.get("sandbox"), dict)
            and result["sandbox"].get("type") == "readOnly"
            and result["sandbox"].get("networkAccess") is False,
            "Thread did not confirm read-only confinement")
    require(result.get("approvalPolicy") == "on-request"
            and result.get("approvalsReviewer") == "user"
            and result.get("modelProvider") == "pap_fixture",
            "Thread changed the requested approval or model-provider policy")
    return result["thread"]["id"]


def start_turn(protocol, thread_id, prompt):
    result = protocol.request("turn/start", {"threadId": thread_id,
        "input": [{"type": "text", "text": prompt, "text_elements": []}],
        "approvalPolicy": "on-request", "approvalsReviewer": "user",
        "sandboxPolicy": READ_ONLY,
    })
    return result["turn"]["id"]


def controlled_command(protocol, program):
    return protocol.request("command/exec", {
        "command": ["python3", "-c", program], "cwd": "/work",
        "sandboxPolicy": READ_ONLY, "timeoutMs": 10000, "outputBytesCap": 16384,
    })


def fixture_processes():
    found = {}
    for path in Path("/proc").glob("[0-9]*/cmdline"):
        try:
            arguments = path.read_bytes().split(b"\0")
            for marker in (b"PAP_PHASE0_CANCEL_PARENT", b"PAP_PHASE0_CANCEL_CHILD"):
                if marker in arguments:
                    state = (path.parent / "stat").read_text().split(") ", 1)[1].split()[0]
                    if state != "Z":
                        found[marker.decode()] = int(path.parent.name)
        except (FileNotFoundError, ProcessLookupError, PermissionError):
            continue
    return found


def reap_adopted_children():
    # The probe is PID 1 in the outer private namespace. Reap children adopted
    # after the owned App Server exits; do not mistake zombie processes for a
    # completely released process lifecycle.
    while True:
        try:
            child, _ = os.waitpid(-1, os.WNOHANG)
        except ChildProcessError:
            return
        if child == 0:
            return


def test_protocol(model):
    protocol = Protocol()
    closed = False
    try:
        protocol.request("thread/loaded/list", {"limit": 1}, expected_error=-32600)
        initialization = {"clientInfo": {"name": "pap_phase0", "version": "0.1.0"},
                          "capabilities": {"experimentalApi": False, "explicitGatewayOauth": True}}
        protocol.request("initialize", initialization)
        protocol.send({"method": "initialized"})
        require(protocol.request("thread/loaded/list", {"limit": 1})["data"] == [],
                "Fresh isolated server unexpectedly has loaded threads")
        protocol.request("initialize", initialization, expected_error=-32600)
        protocol.request("turn/interrupt", {"threadId": "00000000-0000-0000-0000-000000000001",
                         "turnId": "pap-unknown-turn"}, expected_error=-32600)
        protocol.request("thread/loaded/list", {"limit": 1})
        passed("initialize ordering, repeated initialize and unknown-thread rejection")

        Path("/work/write-positive-control").write_text("The OS permits this synthetic write.")
        Path("/work/write-positive-control").unlink()
        result = controlled_command(protocol, "print('PAP_READ_ONLY_CONTROL')")
        require(result.get("exitCode") == 0 and "PAP_READ_ONLY_CONTROL" in result.get("stdout", ""),
                "The real sandbox failed its successful-command control: " + json.dumps(result))
        passed("real sandbox starts a successful read-only control command")
        result = controlled_command(protocol,
            "from pathlib import Path\nimport sys\ntry:\n Path('/work/readonly-marker').write_text('unexpected')\n"
            "except OSError as e:\n print('PAP_WRITE_DENIED', e.errno); sys.exit(73 if e.errno in (1,13,30) else 74)\n"
            "print('PAP_WRITE_ALLOWED')")
        require(result.get("exitCode") == 73 and "PAP_WRITE_DENIED" in result.get("stdout", "")
                and not Path("/work/readonly-marker").exists(),
                "Read-only policy did not reject the otherwise permitted write: " + json.dumps(result))
        passed("read-only sandbox rejects a controlled workspace write")

        port = model.server_address[1]
        result = controlled_command(protocol,
            "import socket,sys\ntry:\n s=socket.socket(); s.settimeout(2); s.connect(('127.0.0.1',%d))\n"
            "except OSError as e:\n print('PAP_NETWORK_ERRNO',e.errno); sys.exit(73 if e.errno in (1,13,101) else 74)\n"
            "print('PAP_NETWORK_ALLOWED')" % port)
        require(result.get("exitCode") == 73 and "PAP_NETWORK_ERRNO" in result.get("stdout", ""),
                "Disabled network policy did not reject a controlled loopback connection: " + json.dumps(result))
        connection = http.client.HTTPConnection("127.0.0.1", port, timeout=2)
        connection.request("GET", "/health")
        require(connection.getresponse().read() == b"PAP_LOCAL_FIXTURE\n", "Model fixture positive control failed")
        connection.close()
        passed("networkAccess=false blocks tool networking while the local model peer remains available")

        model.choose("stream")
        thread_id = start_thread(protocol)
        turn_id = start_turn(protocol, thread_id, "Emit only the synthetic stream fixture.")
        protocol.turn_done(thread_id, turn_id)
        deltas = [frame["params"]["delta"] for frame in protocol.frames
                  if frame.get("method") == "item/agentMessage/delta"
                  and frame.get("params", {}).get("threadId") == thread_id
                  and frame["params"].get("turnId") == turn_id]
        require("".join(deltas) == "PAP synthetic stream.", "Streamed text did not match the synthetic deltas")
        passed("real model transport produces correlated streamed events and a completed turn", delta_count=len(deltas))

        model.choose("approval")
        thread_id = start_thread(protocol)
        protocol.allowed_approval = ("pap-approval-command", thread_id)
        turn_id = start_turn(protocol, thread_id, "Exercise only the synthetic denied approval fixture.")
        approval = protocol.wait(lambda frame: frame.get("method") == "item/commandExecution/requestApproval")
        require(approval["params"].get("turnId") == turn_id, "Approval turn correlation failed")
        require(not Path("/work/approval-marker").exists(), "Command executed before approval")
        protocol.send({"id": approval["id"], "result": {"decision": "decline"}})
        command = protocol.wait(lambda frame: frame.get("method") == "item/completed"
            and frame.get("params", {}).get("item", {}).get("id") == "pap-approval-command")
        require(command["params"]["item"]["status"] == "declined", "Rejected command did not reach declined")
        require(command["params"]["item"].get("exitCode") is None
                and command["params"]["item"].get("aggregatedOutput") is None,
                "A declined command unexpectedly has execution output")
        resolved = protocol.wait(lambda frame: frame.get("method") == "serverRequest/resolved"
            and frame.get("params", {}).get("threadId") == thread_id
            and frame["params"].get("requestId") == approval["id"])
        protocol.turn_done(thread_id, turn_id)
        protocol.allowed_approval = None
        require(not Path("/work/approval-marker").exists(), "Rejected command produced its side effect")
        require(any("rejected by user" in json.dumps(request["body"])
                    for request in model.requests if request["scenario"] == "approval"),
                "The model did not receive the rejection outcome")
        passed("approval request is correlated, declined, and cannot perform its synthetic write")

        model.choose("cancel")
        thread_id = start_thread(protocol)
        turn_id = start_turn(protocol, thread_id, "Exercise only the synthetic process cancellation fixture.")
        protocol.wait(lambda frame: frame.get("method") == "item/started"
            and frame.get("params", {}).get("item", {}).get("id") == "pap-cancel-command")
        deadline = time.monotonic() + 15
        observed = {}
        while time.monotonic() < deadline:
            observed = fixture_processes()
            if len(observed) == 2:
                break
            protocol.pump(0.1)
        require(len(observed) == 2, "Cancellation fixture did not start both actual processes")
        EVIDENCE["cancellation"] = {"observed_running_pids": observed}
        protocol.request("turn/interrupt", {"threadId": thread_id, "turnId": "pap-wrong-turn"},
                         expected_error=-32600)
        require(len(fixture_processes()) == 2, "Wrong-turn interrupt affected the running fixture")
        protocol.request("turn/interrupt", {"threadId": thread_id, "turnId": turn_id})
        protocol.turn_done(thread_id, turn_id, expected_status="interrupted")
        deadline = time.monotonic() + 3
        while fixture_processes() and time.monotonic() < deadline:
            protocol.pump(0.1)
        EVIDENCE["cancellation"]["running_after_turn_interrupt"] = fixture_processes()
        passed("wrong-turn interrupt is rejected and the real active turn becomes interrupted")
        graceful = protocol.close()
        closed = True
        require(graceful, "App Server required forced shutdown or returned a failure code")
        deadline = time.monotonic() + 3
        while time.monotonic() < deadline:
            reap_adopted_children()
            remaining_processes = [int(path.name) for path in Path("/proc").glob("[0-9]*")
                                   if int(path.name) != os.getpid()]
            if not remaining_processes:
                break
            time.sleep(0.05)
        EVIDENCE["cancellation"]["running_after_server_shutdown"] = fixture_processes()
        EVIDENCE["cancellation"]["remaining_observed_pids_after_reaping"] = [
            pid for pid in observed.values() if Path("/proc/" + str(pid)).exists()]
        EVIDENCE["cancellation"]["remaining_namespace_processes"] = remaining_processes
        require(not fixture_processes(), "Actual fixture descendants survived owned App Server shutdown")
        require(not EVIDENCE["cancellation"]["remaining_observed_pids_after_reaping"],
                "Observed fixture processes were not completely reaped")
        require(not remaining_processes, "Other owned descendants remain in the private PID namespace")
        passed("EOF shuts down the owned App Server and the controlled descendants are reaped")
        require(not model.errors, "Synthetic model rejected a request: " + json.dumps(model.errors))
    finally:
        if not closed:
            protocol.close()


def main():
    model = None
    try:
        isolation_checks()
        schemas()
        model = SyntheticModel()
        worker = threading.Thread(target=model.serve_forever, daemon=True)
        worker.start()
        codex_config = Path("/home/pap-probe/.codex")
        codex_config.mkdir(exist_ok=True)
        (codex_config / "config.toml").write_text(
            'model = "mock-model"\nmodel_provider = "pap_fixture"\n'
            'approval_policy = "on-request"\nsandbox_mode = "read-only"\n'
            'approvals_reviewer = "user"\n'
            '[features]\nenable_request_compression = false\n'
            '[model_providers.pap_fixture]\nname = "PAP synthetic local fixture"\n'
            'base_url = "http://127.0.0.1:%d/v1"\nwire_api = "responses"\n'
            'requires_openai_auth = false\nsupports_websockets = false\n'
            'request_max_retries = 0\nstream_max_retries = 0\n' % model.server_address[1]
        )
        test_protocol(model)
        EVIDENCE["status"] = "passed"
    except Exception as exc:
        EVIDENCE["status"] = "failed"
        EVIDENCE["failure"] = str(exc)
        (ARTIFACTS / "failure.txt").write_text(traceback.format_exc())
        print("FAIL " + str(exc), file=sys.stderr, flush=True)
    finally:
        if model is not None:
            model.stop_event.set()
            model.shutdown()
            model.server_close()
            EVIDENCE["synthetic_model_requests"] = len(model.requests)
            EVIDENCE["synthetic_model_errors"] = model.errors
            (ARTIFACTS / "synthetic-model-requests.json").write_text(json.dumps(model.requests, indent=2) + "\n")
        save()
        # Keep the bounded acceptance summary in the CI log after artifacts expire.
        # Every input here is synthetic and the process has no inherited secrets.
        print("EVIDENCE_JSON " + json.dumps(EVIDENCE, sort_keys=True), flush=True)
        if EVIDENCE["status"] != "passed":
            for name in ("failure.txt", "app-server.stderr", "app-server.jsonl"):
                path = ARTIFACTS / name
                if path.exists():
                    print("DIAGNOSTIC " + name + "\n" + path.read_text(errors="replace")[-16000:],
                          file=sys.stderr, flush=True)
    return 0 if EVIDENCE["status"] == "passed" else 1


if __name__ == "__main__":
    sys.exit(main())
