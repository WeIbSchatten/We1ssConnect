#!/bin/sh
# Installs or updates We1ssConnect on a Linux computer or a Mac, for the current user:
#   curl -fsSL https://raw.githubusercontent.com/WeIbSchatten/We1ssConnect/main/install.sh | sh
# Removes it, keeping servers and settings:
#   curl -fsSL https://raw.githubusercontent.com/WeIbSchatten/We1ssConnect/main/install.sh | sh -s -- --uninstall
#
# On Linux the program goes to ~/.local/bin, so it can update itself; only the system libraries need
# sudo. On a Mac it goes to Applications, and macOS does not block what did not come from a browser.
# Everything is in functions: a download cut halfway runs nothing.
set -eu

REPO=WeIbSchatten/We1ssConnect
# A folder with the release files instead of GitHub, for tests.
FILES="${WE1SSCONNECT_FILES:-https://github.com/$REPO/releases/latest/download}"
ICON="https://raw.githubusercontent.com/$REPO/main/assets/icon.png"

bin="$HOME/.local/bin/we1ssconnect"
share="${XDG_DATA_HOME:-$HOME/.local/share}"
entry="$share/applications/we1ssconnect.desktop"
icon="$share/icons/hicolor/512x512/apps/we1ssconnect.png"

# say <Russian> <English>
say() {
	case "${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}" in
		ru*) echo "$1" ;;
		*) echo "$2" ;;
	esac
}

die() {
	say "Ошибка: $1" "Error: $2" >&2
	exit 1
}

fetch() {
	if command -v curl > /dev/null 2>&1; then
		curl -fsSL --retry 3 --connect-timeout 15 -o "$2" "$1"
	else
		wget -qO "$2" "$1"
	fi
}

as_root() {
	if [ "$(id -u)" = 0 ]; then
		"$@"
	elif command -v sudo > /dev/null 2>&1; then
		sudo "$@"
	elif command -v doas > /dev/null 2>&1; then
		doas "$@"
	else
		die "нужен sudo, чтобы установить системные библиотеки." "sudo is needed to install the system libraries."
	fi
}

# download <name pattern>: the release file into $tmp/$name, checked against the release's sums.
download() {
	fetch "$FILES/SHA256SUMS" "$tmp/sums" ||
		die "GitHub не отвечает, проверьте интернет." "GitHub does not answer, check the internet access."
	name="$(sed -n "s/^[0-9a-f]\{64\} [ *]\($1\)\$/\1/p" "$tmp/sums" | head -n 1)"
	[ -n "$name" ] || die "в последнем релизе нет файла для этой системы." "the latest release has no file for this system."
	say "Скачиваю ${name}…" "Downloading ${name}…"
	fetch "$FILES/$name" "$tmp/$name" || die "не удалось скачать $name." "could not download $name."
	check=sha256sum
	command -v sha256sum > /dev/null 2>&1 || check="shasum -a 256"
	(cd "$tmp" && grep " [ *]$name\$" sums | $check -c - > /dev/null 2>&1) ||
		die "контрольная сумма не сошлась, файл повреждён. Запустите команду ещё раз." "the checksum does not match, the file is damaged. Run the command again."
}

make_tmp() {
	tmp="$(mktemp -d)"
	trap 'rm -rf "$tmp"' EXIT
	trap 'exit 1' INT TERM
}

refuse_sudo() {
	if [ -n "${SUDO_USER:-}" ] && [ "$(id -u)" = 0 ]; then
		die "запустите без sudo: программа ставится вашему пользователю, пароль спросится, когда понадобится." \
			"run it without sudo: the program is installed for your user, and the password is asked when needed."
	fi
}

check_linux() {
	case "$(uname -m)" in
		x86_64 | amd64) ;;
		*) die "пока есть только сборка x86_64, а у вас $(uname -m)." "there is only an x86_64 build, and this is $(uname -m)." ;;
	esac
	refuse_sudo
	if [ -e /etc/openwrt_release ]; then
		die "это OpenWrt, для него другая команда: см. README." "this is OpenWrt, which has another command: see the README."
	fi
	if [ -e /etc/NIXOS ]; then
		die "NixOS не запускает обычные программы; нужен steam-run или nix-ld." "NixOS does not run ordinary programs; use steam-run or nix-ld."
	fi
	if ! ldd --version 2>&1 | grep -qiE 'glibc|gnu libc'; then
		die "нужна система с glibc; Alpine и другие на musl не подходят." "a system with glibc is needed; Alpine and others on musl do not work."
	fi
	command -v curl > /dev/null 2>&1 || command -v wget > /dev/null 2>&1 ||
		die "нужен curl или wget." "curl or wget is needed."
	command -v sha256sum > /dev/null 2>&1 || die "нужен sha256sum." "sha256sum is needed."
}

# The libraries the program uses, the tray icon and pkexec for VPN mode.
install_libraries() {
	say "Устанавливаю системные библиотеки (может понадобиться пароль)…" "Installing the system libraries (a password may be needed)…"
	if [ -e /run/ostree-booted ]; then
		# An immutable Fedora has them in its image more often than not; the check below tells.
		return 0
	elif command -v apt-get > /dev/null 2>&1; then
		as_root apt-get update -q || true
		pkexec=pkexec
		apt-cache show pkexec > /dev/null 2>&1 || pkexec=policykit-1
		as_root env DEBIAN_FRONTEND=noninteractive apt-get install -y -q --no-install-recommends \
			libgtk-3-0 libwebkit2gtk-4.1-0 libayatana-appindicator3-1 "$pkexec"
	elif command -v dnf > /dev/null 2>&1; then
		as_root dnf install -y gtk3 webkit2gtk4.1 libayatana-appindicator-gtk3 polkit
	elif command -v pacman > /dev/null 2>&1; then
		as_root pacman -S --needed --noconfirm gtk3 webkit2gtk-4.1 libayatana-appindicator polkit || {
			say "Если pacman не нашёл пакеты, обновите систему: sudo pacman -Syu" "If pacman did not find the packages, update the system: sudo pacman -Syu" >&2
			return 1
		}
	elif command -v zypper > /dev/null 2>&1; then
		as_root zypper --non-interactive install --no-recommends libgtk-3-0 libwebkit2gtk-4_1-0 libayatana-appindicator3-1 /usr/bin/pkexec
	else
		say "Неизвестный дистрибутив. Нужны GTK 3, WebKitGTK 4.1 и libayatana-appindicator3." \
			"An unknown distribution. GTK 3, WebKitGTK 4.1 and libayatana-appindicator3 are needed."
	fi
}

check_libraries() {
	missing="$(ldd "$1" 2>&1 | grep -E 'not found' | sed 's/^[[:space:]]*//' | sort -u)" || true
	[ -z "$missing" ] && return 0
	echo "$missing" >&2
	if [ -e /run/ostree-booted ]; then
		die "не хватает библиотек. Поставьте их и перезагрузитесь: rpm-ostree install webkit2gtk4.1 libayatana-appindicator-gtk3" \
			"libraries are missing. Install them and reboot: rpm-ostree install webkit2gtk4.1 libayatana-appindicator-gtk3"
	fi
	die "в этом дистрибутиве нет нужных библиотек или он слишком старый. Нужны Ubuntu 22.04, Debian 12, Fedora, Arch, openSUSE или новее." \
		"this distribution lacks the libraries or is too old. It takes Ubuntu 22.04, Debian 12, Fedora, Arch, openSUSE or newer."
}

write_menu_entry() {
	mkdir -p "$(dirname "$entry")" "$(dirname "$icon")"
	fetch "$ICON" "$icon" || rm -f "$icon"
	cat > "$entry" <<- ENTRY
		[Desktop Entry]
		Type=Application
		Name=We1ssConnect
		Comment=VPN client
		Comment[ru]=VPN-клиент
		Exec="$bin"
		Icon=we1ssconnect
		Categories=Network;
		StartupWMClass=we1ssconnect
		Terminal=false
	ENTRY
	command -v update-desktop-database > /dev/null 2>&1 && update-desktop-database -q "$(dirname "$entry")" || true
}

install_linux() {
	check_linux
	make_tmp
	install_libraries || die "не удалось установить библиотеки." "the libraries were not installed."
	download 'we1ssconnect-desktop-[0-9.]*-linux-amd64'
	chmod 755 "$tmp/$name"
	check_libraries "$tmp/$name"

	# Next to the target first: a running program is replaced by a rename, never written over.
	mkdir -p "$(dirname "$bin")"
	cp "$tmp/$name" "$bin.new"
	mv -f "$bin.new" "$bin"
	write_menu_entry
	if pgrep -u "$(id -u)" -f "^$bin\$" > /dev/null 2>&1; then
		say "We1ssConnect открыт: закройте и откройте его снова, чтобы перейти на новую версию." "We1ssConnect is open: quit and open it again to get the new version."
	fi
	say "Готово. We1ssConnect есть в меню приложений; запуск из терминала: $bin" \
		"Done. We1ssConnect is in the applications menu; from a terminal: $bin"
}

uninstall_linux() {
	refuse_sudo
	# It puts the proxy settings back on its way out.
	pkill -TERM -u "$(id -u)" -f "^$bin\$" 2> /dev/null && sleep 3
	rm -f "$bin" "$entry" "$icon"
	say "We1ssConnect удалён. Серверы и настройки остались в ~/.config/We1ssConnect." \
		"We1ssConnect is removed. Servers and settings stay in ~/.config/We1ssConnect."
}

# Only an administrator may write to /Applications; everyone has a folder of their own.
mac_app() {
	for app in /Applications/We1ssConnect.app "$HOME/Applications/We1ssConnect.app"; do
		[ -e "$app" ] && return 0
	done
	app=/Applications/We1ssConnect.app
	[ -w /Applications ] || app="$HOME/Applications/We1ssConnect.app"
}

quit_mac() {
	pkill -f "$app/Contents/MacOS/we1ssconnect\$" 2> /dev/null || return 0
	# It puts the proxy settings back on its way out; without it nothing else would.
	for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do
		pgrep -f "$app/Contents/MacOS/we1ssconnect\$" > /dev/null 2>&1 || return 0
		sleep 1
	done
	die "We1ssConnect не закрывается. Закройте его сами и повторите команду." "We1ssConnect does not quit. Quit it yourself and run the command again."
}

install_mac() {
	major="$(sw_vers -productVersion | cut -d. -f1)"
	[ "$major" -ge 13 ] || die "нужна macOS 13 или новее." "macOS 13 or newer is needed."
	[ "$(id -u)" != 0 ] || die "запустите без sudo." "run it without sudo."
	make_tmp
	download 'we1ssconnect-desktop-[0-9.]*-macos-universal.dmg'
	mkdir "$tmp/volume"
	hdiutil attach -nobrowse -readonly -quiet -mountpoint "$tmp/volume" "$tmp/$name" ||
		die "не удалось открыть образ диска." "could not open the disk image."
	ditto "$tmp/volume/We1ssConnect.app" "$tmp/We1ssConnect.app" || copied=no
	hdiutil detach -quiet -force "$tmp/volume" || true
	[ -z "${copied:-}" ] || die "не удалось скопировать приложение." "could not copy the app."

	mac_app
	quit_mac
	mkdir -p "$(dirname "$app")"
	rm -rf "$app"
	mv "$tmp/We1ssConnect.app" "$app"
	open "$app"
	say "Готово. We1ssConnect в папке «Программы»: $app" "Done. We1ssConnect is in Applications: $app"
}

uninstall_mac() {
	mac_app
	quit_mac
	rm -rf "$app"
	say "We1ssConnect удалён. Серверы и настройки остались в ~/Library/Application Support/We1ssConnect." \
		"We1ssConnect is removed. Servers and settings stay in ~/Library/Application Support/We1ssConnect."
}

case "$(uname -s)" in
	Linux) system=linux ;;
	Darwin) system=mac ;;
	*) die "эта команда только для Linux и macOS." "this command is for Linux and macOS only." ;;
esac
case "${1:-}" in
	"") "install_$system" ;;
	--uninstall) "uninstall_$system" ;;
	*) die "неизвестный параметр $1." "unknown option $1." ;;
esac
