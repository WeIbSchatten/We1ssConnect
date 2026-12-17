#!/bin/sh
# Runs in a container of one distribution: installs the app as a user would, opens it on a virtual
# screen, updates over it and removes it. /files holds the release files, /src the repository.
set -eu

if command -v apt-get > /dev/null; then
	apt-get update -q
	DEBIAN_FRONTEND=noninteractive apt-get install -y -q curl sudo xvfb dbus > /dev/null
elif command -v dnf > /dev/null; then
	dnf install -y -q curl sudo xorg-x11-server-Xvfb dbus-daemon findutils procps-ng > /dev/null
elif command -v pacman > /dev/null; then
	pacman -Syu --noconfirm curl sudo xorg-server-xvfb dbus > /dev/null
elif command -v zypper > /dev/null; then
	zypper --non-interactive install curl sudo xorg-x11-server-Xvfb dbus-1 dbus-1-daemon shadow gawk > /dev/null ||
		zypper --non-interactive install curl sudo xorg-x11-server-Xvfb dbus-1 shadow gawk > /dev/null
fi

useradd -m tester
echo 'tester ALL=(ALL) NOPASSWD: ALL' > /etc/sudoers.d/tester

cat > /tmp/as-user.sh << 'USER'
set -eu
export HOME=/home/tester WE1SSCONNECT_FILES=file:///files
cd "$HOME"
sh < /src/install.sh
test -x .local/bin/we1ssconnect
grep -q 'Exec="/home/tester/.local/bin/we1ssconnect"' .local/share/applications/we1ssconnect.desktop
command -v pkexec

Xvfb :99 -screen 0 1280x1024x24 > /dev/null 2>&1 &
export DISPLAY=:99 WE1SSCONNECT_TRACE=1 WE1SSCONNECT_DATA="$HOME/data"
dbus-run-session -- .local/bin/we1ssconnect > app.log 2>&1 &
icons=0
for _ in $(seq 60); do
	icons="$(grep -oE 'icons=[0-9]+' app.log | tail -n 1 | cut -d= -f2)"
	[ "${icons:-0}" -ge 4 ] && break
	sleep 1
done
cat app.log
echo "icons on the screen: ${icons:-0}"
[ "${icons:-0}" -ge 4 ]

# Over the running program, then away.
sh < /src/install.sh
sh -s -- --uninstall < /src/install.sh
test ! -e .local/bin/we1ssconnect
test ! -e .local/share/applications/we1ssconnect.desktop
USER
sudo -u tester sh /tmp/as-user.sh
. /etc/os-release
echo "install OK: $PRETTY_NAME"
