# Third-party software

We1ssConnect includes the following components, unmodified:

| Component | License | Source |
| --- | --- | --- |
| Xray-core | Mozilla Public License 2.0 | https://github.com/XTLS/Xray-core |
| libXray | MIT | https://github.com/XTLS/libXray |
| Tauri (desktop builds) | MIT or Apache-2.0 | https://github.com/tauri-apps/tauri |
| Wintun (Windows build) | Prebuilt Binaries License | https://www.wintun.net |
| Twemoji Country Flags font (Windows build) | CC-BY 4.0 (graphics), MIT (polyfill) | https://github.com/talkjs/country-flag-emoji-polyfill |

Xray-core's source code is available at the link above under MPL-2.0. If Xray-core files are
ever modified for this app, the modified files will be published under the same license.

JavaScript dependencies (React Native, Expo and others) are listed in `package.json` with
their own licenses. Rust dependencies of the desktop app are listed in `rust/Cargo.lock`.
