"""VPN mode on a real Mac, in CI: the app's own TUN config, its helper as administrator, and an Xray
server on the same machine. Checks another program's traffic, the system's DNS, a reconnect, the
kill switch's blackhole and what is left after the helper is killed.

usage: test-macos-vpn.py <we1ssconnect-core> <xray server program>
"""

import json
import os
import pathlib
import secrets
import signal
import socket
import subprocess
import sys
import time
import urllib.request

CORE, XRAY = sys.argv[1:3]
ID = "ce8d33df-3a64-4f10-8f9b-91c3a8e0c005"
DNS = "172.19.0.1"
root = pathlib.Path(__file__).resolve().parent.parent
log = pathlib.Path("macos-access.log").resolve()
log.unlink(missing_ok=True)


def out(*command):
    return subprocess.run(command, capture_output=True, text=True).stdout


def probe(port):
    """A connection of another program to an address nobody else asks for."""
    # It has to say something: Xray looks at the first bytes before it passes a connection on.
    subprocess.run(["nc", "-G", "3", "-w", "3", "8.8.4.4", str(port)], input=b"hello\n", capture_output=True)
    time.sleep(1)
    return f"tcp:8.8.4.4:{port}" in log.read_text()


def until(check, seconds=15):
    end = time.time() + seconds
    while time.time() < end:
        if check():
            return True
        time.sleep(0.5)
    return False


def expect(ok, what):
    print(("ok: " if ok else "FAILED: ") + what, flush=True)
    if not ok:
        print(out("scutil", "--dns")[:1500], out("netstat", "-rnf", "inet")[:2500], log.read_text()[-2000:], sep="\n")
        sys.exit(1)


interface = next(line.split()[-1] for line in out("route", "-n", "get", "default").splitlines() if "interface:" in line)
server = {
    "log": {"access": str(log), "loglevel": "warning"},
    "inbounds": [{"listen": "127.0.0.1", "port": 10443, "protocol": "vless",
                  "settings": {"clients": [{"id": ID}], "decryption": "none"}}],
    # The server runs on this machine, so its own traffic must stay out of the tunnel.
    "outbounds": [{"protocol": "freedom", "streamSettings": {"sockopt": {"interface": interface}}}],
}
pathlib.Path("server.json").write_text(json.dumps(server))
log.touch()
servers = subprocess.Popen([XRAY, "run", "-c", "server.json"])

made = json.loads((root / "rust/fixtures/desktop-macos.json").read_text())
config = {
    "log": {"loglevel": "warning"},
    "inbounds": made["inbounds"],
    "dns": {"servers": ["9.9.9.9"], "queryStrategy": "UseIPv4"},
    "outbounds": [
        {"tag": "s-a", "protocol": "vless",
         "settings": {"address": "127.0.0.1", "port": 10443, "id": ID, "encryption": "none"},
         "streamSettings": {"network": "raw", "security": "none"}},
        {"tag": "dns-out", "protocol": "dns"},
    ],
    "observatory": made["observatory"],
    "routing": {
        "balancers": [{"tag": "main", "selector": ["s-"], "fallbackTag": "s-a"}],
        "rules": [{"type": "field", "inboundTag": ["tun-in"], "port": "53", "outboundTag": "dns-out"},
                  {"type": "field", "network": "tcp,udp", "balancerTag": "main"}],
    },
}

token = secrets.token_hex(32)


def launch(port):
    path = pathlib.Path("token").resolve()
    path.write_text(token)
    helper = subprocess.Popen(["sudo", CORE, "--tun", str(port), str(path), str(os.getpid())])

    def ready():
        try:
            socket.create_connection(("127.0.0.1", port), 1).close()
            return True
        except OSError:
            return False

    expect(until(ready), "the helper answers")
    return helper


def post(port, path, body):
    request = urllib.request.Request(f"http://127.0.0.1:{port}{path}", json.dumps(body).encode(),
                                     {"Authorization": f"Bearer {token}", "Content-Type": "application/json"})
    try:
        return urllib.request.urlopen(request, timeout=30).read().decode()
    except urllib.error.HTTPError as err:
        return "error: " + err.read().decode()


def start(port, config):
    answer = post(port, "/start", {"config": json.dumps(config), "target": ""})
    expect("rror" not in answer, f"Xray starts {answer.strip()}")


def clean():
    return DNS not in out("scutil", "--dns") and "utun88" not in out("netstat", "-rnf", "inet")


signal.alarm(240)
try:
    expect(not probe(7000), "without the VPN the server sees nothing")
    helper = launch(18931)
    start(18931, config)
    expect(until(lambda: probe(7001)), "another program goes through the tunnel")
    expect(DNS in out("scutil", "--dns").split("resolver #2")[0], "the tunnel's DNS comes first")
    subprocess.run(["sudo", "dscacheutil", "-flushcache"])
    expect(bool(socket.getaddrinfo("one.one.one.one", 443)), "names resolve")
    expect("udp:9.9.9.9:53" in log.read_text(), "the system's DNS goes through the tunnel")
    page = out("curl", "-sS", "--max-time", "15", "-o", "/dev/null", "-w", "%{http_code}", "https://www.gstatic.com/generate_204")
    expect(page == "204", f"a page opens ({page})")

    print("memory, KB:", [l for l in out("ps", "-axo", "rss,command").splitlines() if "we1ssconnect-core --tun" in l and "sudo" not in l], flush=True)
    start(18931, config)
    expect(until(lambda: probe(7002)), "a reconnect keeps working")
    block = {"inbounds": config["inbounds"], "outbounds": [{"tag": "block", "protocol": "blackhole"}]}
    start(18931, block)
    expect(not probe(7003), "the kill switch lets nothing to the server")
    page = out("curl", "-sS", "--max-time", "5", "-o", "/dev/null", "-w", "%{http_code}", "https://1.1.1.1")
    expect(page == "000", "the kill switch lets nothing around the tunnel")
    start(18931, config)
    expect(until(lambda: probe(7004)), "the connection comes back after the kill switch")
    post(18931, "/stop", {})
    helper.wait(15)
    expect(until(clean), "disconnecting puts the routes and the DNS back")

    launch(18932)
    start(18932, config)
    expect(until(lambda: probe(7005)), "a second connection works")
    subprocess.run(["sudo", "pkill", "-9", "-f", "we1ssconnect-core --tun"])
    expect(until(clean), "a killed helper leaves nothing behind")
    page = out("curl", "-sS", "--max-time", "15", "-o", "/dev/null", "-w", "%{http_code}", "https://www.gstatic.com/generate_204")
    expect(page == "204", "the internet works after that")
    print("macOS VPN OK")
finally:
    subprocess.run(["sudo", "pkill", "-9", "-f", "we1ssconnect-core --tun"])
    servers.kill()
