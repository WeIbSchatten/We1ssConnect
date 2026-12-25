"""VPN mode on a real Mac or Linux, in CI: the app's own TUN config, its helper as administrator, and an Xray
server on the same machine. Checks another program's traffic, the system's DNS, a reconnect, the
kill switch's blackhole and what is left after the helper is killed.

usage: test-vpn.py <we1ssconnect-core> <xray server program>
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
# Xray refuses VLESS without TLS to a public name, and Shadowsocks sends UDP from the network card,
# which does not reach this machine itself. VMess does neither.
LOGIN = {"id": "ce8d33df-3a64-4f10-8f9b-91c3a8e0c005"}
MAC = sys.platform == "darwin"
RESOLVED = not MAC and subprocess.run(["systemctl", "is-active", "-q", "systemd-resolved"]).returncode == 0
DNS = "172.19.0.1" if MAC else "172.19.0.2"
# A public name of this very machine: resolving it must not need the tunnel it is for.
SERVER = "127.0.0.1.nip.io"
root = pathlib.Path(__file__).resolve().parent.parent
log = pathlib.Path("vpn-access.log").resolve()
log.unlink(missing_ok=True)


def out(*command):
    return subprocess.run(command, capture_output=True, text=True).stdout


def probe(port):
    """A connection of another program to an address nobody else asks for."""
    # It has to say something: Xray looks at the first bytes before it passes a connection on.
    wait = ["-G", "3"] if MAC else ["-N"]
    subprocess.run(["nc", *wait, "-w", "3", "8.8.4.4", str(port)], input=b"hello\n", capture_output=True)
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
        print(dns()[:1500], routes()[:2500], log.read_text()[-2000:], sep="\n")
        sys.exit(1)


def dns():
    if MAC:
        return out("scutil", "--dns")
    return out("resolvectl", "dns") if RESOLVED else ""


def routes():
    return out("netstat", "-rnf", "inet") if MAC else out("ip", "route", "show", "table", "all")


def forget_names():
    subprocess.run(["sudo", "dscacheutil", "-flushcache"] if MAC else ["sudo", "resolvectl", "flush-caches"] if RESOLVED else ["true"])
    if MAC:
        subprocess.run(["sudo", "killall", "-HUP", "mDNSResponder"])


if MAC:
    interface = next(line.split()[-1] for line in out("route", "-n", "get", "default").splitlines() if "interface:" in line)
else:
    interface = out("ip", "route", "show", "default").split(" dev ")[1].split()[0]
server = {
    "log": {"access": str(log), "loglevel": "warning"},
    "inbounds": [{"listen": "127.0.0.1", "port": 10443, "protocol": "vmess",
                  "settings": {"clients": [LOGIN]}}],
    # The server runs on this machine, so its own traffic must stay out of the tunnel.
    "outbounds": [{"protocol": "freedom", "streamSettings": {"sockopt": {"interface": interface}}}],
}
pathlib.Path("server.json").write_text(json.dumps(server))
log.touch()
servers = subprocess.Popen([XRAY, "run", "-c", "server.json"])

made = json.loads((root / "rust/fixtures/desktop-{}.json".format("macos" if MAC else "linux")).read_text())
if not MAC and not RESOLVED:
    del made["inbounds"][0]["settings"]["autoSystemDnsToGateway"]
config = {
    "log": {"loglevel": "warning"},
    "inbounds": made["inbounds"],
    "dns": {"servers": ["9.9.9.9"], "queryStrategy": "UseIPv4"},
    "outbounds": [
        {"tag": "s-a", "protocol": "vmess",
         "settings": {"address": SERVER, "port": 10443, **LOGIN, "security": "auto"}},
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


def real_dns():
    """A DNS server of the real network, as a program or a resolv.conf may name it. Linux only."""
    path = "/run/systemd/resolve/resolv.conf" if RESOLVED else "/etc/resolv.conf"
    lines = pathlib.Path(path).read_text().splitlines()
    return next(line.split()[1] for line in lines if line.startswith("nameserver") and "." in line and DNS not in line)


def answers(server):
    """Asks this very server, past the system's resolver."""
    name = b"".join(bytes([len(part)]) + part for part in (secrets.token_hex(6).encode(), b"example", b"com")) + b"\0"
    query = secrets.token_bytes(2) + b"\1\0\0\1\0\0\0\0\0\0" + name + b"\0\1\0\1"
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as sock:
        sock.settimeout(4)
        sock.sendto(query, (server, 53))
        try:
            return sock.recv(2048)[:2] == query[:2]
        except OSError:
            return False


def clean():
    return DNS not in dns() and made["inbounds"][0]["settings"]["name"] not in routes()


signal.alarm(300)
router = None if MAC else real_dns()
try:
    expect(MAC or answers(router), "the real network's DNS server answers")
    expect(not probe(7000), "without the VPN the server sees nothing")
    helper = launch(18931)
    start(18931, config)
    expect(until(lambda: probe(7001)), "another program goes through the tunnel")
    expect(DNS in dns().split("resolver #2")[0] or not (MAC or RESOLVED), "the system asks the tunnel's DNS")
    forget_names()
    expect(bool(socket.getaddrinfo("one.one.one.one", 443)), "names resolve")
    expect("udp:9.9.9.9:53" in log.read_text(), "the system's DNS goes through the tunnel")
    page = out("curl", "-sS", "--max-time", "15", "-o", "/dev/null", "-w", "%{http_code}", "https://www.gstatic.com/generate_204")
    expect(page == "204", f"a page opens ({page})")

    expect(MAC or answers(router), "names resolve at the real network's DNS server too")

    print("memory, KB:", [l for l in out("ps", "-axo", "rss,command").splitlines() if "we1ssconnect-core --tun" in l and "sudo" not in l], flush=True)
    forget_names()
    start(18931, config)
    expect(until(lambda: probe(7002)), "a reconnect keeps working, and finds the server by its name again")
    # The app's own config for a blocked internet.
    block = json.loads((root / "rust/fixtures/desktop-blocked.json").read_text()) | {"inbounds": config["inbounds"]}
    del block["env"]
    start(18931, block)
    expect(not probe(7003), "the kill switch lets nothing to the server")
    page = out("curl", "-sS", "--max-time", "5", "-o", "/dev/null", "-w", "%{http_code}", "https://1.1.1.1")
    expect(page == "000", "the kill switch lets nothing around the tunnel")
    forget_names()
    page = out("curl", "-sS", "--max-time", "8", "-o", "/dev/null", "-w", "%{http_code} %{errormsg}", "https://example.com")
    expect("esolv" in page, f"and no names ({page})")
    expect(MAC or not answers(router), "nor at the real network's DNS server")
    start(18931, config)
    expect(until(lambda: probe(7004)), "the connection comes back after the kill switch")
    post(18931, "/stop", {})
    helper.wait(15)
    expect(until(clean), "disconnecting puts the routes and the DNS back")
    expect(MAC or "10053" not in out("ip", "rule"), "and leaves no rule")

    launch(18932)
    start(18932, config)
    expect(until(lambda: probe(7005)), "a second connection works")
    subprocess.run(["sudo", "pkill", "-9", "-f", "we1ssconnect-core --tun"])
    expect(until(clean), "a killed helper leaves nothing behind")
    expect(MAC or answers(router), "the real network's DNS server answers again")
    page = out("curl", "-sS", "--max-time", "15", "-o", "/dev/null", "-w", "%{http_code}", "https://www.gstatic.com/generate_204")
    expect(page == "204", "the internet works after that")
    print("VPN OK")
finally:
    subprocess.run(["sudo", "pkill", "-9", "-f", "we1ssconnect-core --tun"])
    servers.kill()
