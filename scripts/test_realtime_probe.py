#!/usr/bin/env python3
"""When the game hangs up, realtime-probe must pass that on, or one relay child per connection stays for ever."""
import os, socket, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


with tempfile.TemporaryDirectory() as tmp:
    exe = os.path.join(tmp, "probe")
    subprocess.run(["rustc", "--edition", "2021", "-o", exe, os.path.join(HERE, "realtime-probe.rs")], check=True)
    relay = socket.create_server(("127.0.0.1", 0))
    relay.settimeout(5)
    listen = free_port()
    probe = subprocess.Popen([exe, str(listen), str(relay.getsockname()[1]), os.path.join(tmp, "log")])
    try:
        for _ in range(50):
            try:
                game = socket.create_connection(("127.0.0.1", listen))
                break
            except OSError:
                time.sleep(0.1)
        up = relay.accept()[0]
        up.settimeout(5)
        game.sendall(b"hello")
        assert up.recv(5) == b"hello"
        game.close()
        try:
            assert up.recv(1) == b"", "expected end of stream"
        except TimeoutError:
            sys.exit("FAIL: the relay was never told the game hung up")
        print("ok")
    finally:
        probe.kill()
        probe.wait()
