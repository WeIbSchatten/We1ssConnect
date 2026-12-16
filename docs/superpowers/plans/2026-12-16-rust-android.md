# We1ssConnect для Android на Rust: план

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

Дата: 2026-12-16. Общий подход (Tauri, логика на Rust, Xray остаётся ядром) принят владельцем в плане
настольной версии. Этот документ ждёт утверждения.

**Goal:** Перевести приложение для Android на ту же логику Rust и те же экраны, что у компьютера,
без потери функций и данных; добавить на телефоне профили компании и вход со вторым фактором.

**Architecture:** Один крейт приложения для компьютера и телефона; различия — в модуле платформы.
Экраны работают в WebView внутри Tauri. VPN-служба, плитка и уведомление остаются на Kotlin и
получают от Rust готовый конфиг через свой плагин Tauri. Xray — тот же AAR из `core/`.

**Tech Stack:** Rust 1.100, Tauri 2, Kotlin, gomobile (Go 1.27), React Native Web.

**Spec:** `docs/superpowers/specs/2026-12-16-directory-clients-2fa-design.md` в репозитории панели
(раздел 9 — клиенты каталога, раздел 7 — вход в два шага) и `2026-12-16-rust-desktop.md` здесь.

## Почему часть остаётся на Kotlin

Система сама запускает VPN-службу: из плитки, после перезагрузки, в режиме «Постоянный VPN». Окна
приложения в этот момент нет, а Rust живёт вместе с окном. Поэтому служба, как и сейчас, умеет
поднять последнее подключение сама, вместе с kill switch. Переписать её на Rust значило бы вызывать те же
функции Android через прослойку и потерять запуск из плитки.

## Решения

| Вопрос | Решение |
| --- | --- |
| Экраны | Те же, что у компьютера; `src/lib/*.web.ts` становятся единственными, логика на TypeScript удаляется |
| Крейт | `rust/desktop` → `rust/app`; `Phone` рядом с `Computer`, выбор по `cfg(target_os)` |
| VPN | Крейт-плагин `rust/vpn-plugin` с Kotlin-библиотекой; `XrayVpnService`, `VpnTileService`, `KillSwitchPolicy` переносятся без изменения поведения |
| Данные | При первом запуске `state.v1` из SharedPreferences переходит в файл Rust; старая запись не удаляется |
| Обновление поверх | Прежние `com.we1bschatten.we1ssconnect`, ключ подписи и `versionCode = major*10000 + minor*100 + patch` |
| Файлы релиза | Прежние `we1ssconnect-android-<версия>-<abi>.apk`, три ABI, иначе сломается обновление из приложения |
| Минимальный Android | 8.0 (SDK 26), как сейчас |
| QR-код | `tauri-plugin-barcode-scanner` |
| Компания | Заголовок `auto-only` уходит с телефона; серверы в окно не попадают, в уведомлении «Автовыбор» |
| Проект Android | `rust/app/gen/android` хранится в репозитории; ключи — никогда |

## Global Constraints

- Интерфейс на русском и английском; новых строк без перевода нет.
- Токены, ключи серверов и конфиг не попадают в окно, журнал и тексты ошибок.
- Пока нет сигнала «подключено» от службы, приложение не показывает подключение.
- Ни одна функция нынешней версии не пропадает: выбор приложений, плитка, «Постоянный VPN»,
  kill switch, разрешение фоновой работы, обновление APK, ссылки `we1ssconnect://`.

## Review Focus

1. Телефон убил окно, а VPN работает: открытое заново приложение показывает «Подключено», а не «Нет».
2. Плитка и «Постоянный VPN» поднимают подключение, когда окно ни разу не открывали после перезагрузки.
3. Обновление с 1.11.5: профили, вход, выбранный сервер и список приложений на месте.
4. Старый WebView на Android 8: понятное сообщение «обновите Android System WebView», а не белый экран.
5. Клавиатура, вырез экрана, жест «назад» и поворот не перекрывают поля и не закрывают приложение.

---

### Task 1: Пробная сборка на вашем телефоне (точка решения)

**Files:** Rename `rust/desktop` → `rust/app`; Create `rust/app/gen/android/`, `rust/app/src/phone.rs`;
Modify `rust/app/src/{main,app,window}.rs`, `rust/app/tauri.conf.json`, `.github/workflows/android.yml`.

**Interfaces:** Produces: `type Device = Computer | Phone` по `cfg`; у обоих `tools() -> impl ShareLinks`,
`start(Connect)`, `stop()`, `status()`, `subscribe()`, `set_target(&str)`, `set_kill_switch(bool)`.

- [ ] Переименование отдельным коммитом; настольные тесты зелёные.
- [ ] `lib.rs` с `#[cfg_attr(mobile, tauri::mobile_entry_point)]`; трей, один экземпляр и системный прокси — только для компьютера.
- [ ] APK с идентификатором `com.we1bschatten.we1ssconnect.preview`: ставится рядом с нынешним, VPN в нём не работает, профили добавляются вручную.
- [ ] Сравнить на телефоне с нынешним приложением: прокрутка списка серверов, переходы, шар подключения, время запуска.
- [ ] **Остановка: решение за владельцем.** Если плавность хуже — экраны Android остаются на React Native, а к ним через UniFFI подключается `app-core`; план задач 3–5 тогда переписывается.

### Task 2: VPN-плагин

**Files:** Create `rust/vpn-plugin/{Cargo.toml,build.rs,src/lib.rs,android/}`; перенести Kotlin из
`modules/xray-vpn/android`; Modify `scripts/build-libxray.sh` (путь AAR).

**Interfaces:** Produces в Rust: `Vpn::prepare() -> bool`, `start(StartRequest { config, title, target,
app_mode, apps, kill_switch })`, `stop()`, `status() -> Status`, `set_target`, `set_kill_switch`,
`convert(text) -> Value`, `share_link(outbound)`, `ping(configs, url, seconds)`, `server_ping(targets, ms)`,
`observation()`, `traffic()`, `http_get(url, ms)`, `installed_apps()`, `app_icon(id)`, `legacy_state()`.

- [ ] Перенести `KillSwitchPolicyTest` и добавить JVM-тест `last_request_round_trips`: запрос с приложениями и kill switch читается после записи таким же.
- [ ] Тест Rust `status_from_the_service_reaches_the_session`: события `connecting`, `connected`, `blocked` и ошибка дают те же состояния, что у компьютера.
- [ ] Служба берёт язык уведомления и последний запрос из прежних настроек, чтобы плитка работала сразу после обновления.

### Task 3: Логика и данные

**Files:** Modify `rust/app/src/{app,phone}.rs`, `rust/app-core/src/state.rs`; Test `rust/app-core/tests/state.rs`.

- [ ] Тест `imports_the_android_state_once`: `state.v1` от 1.11.5 (фикстура с профилем, входом, выбором и приложениями) читается полностью; второй запуск не затирает новые данные старыми.
- [ ] Тест `a_broken_android_state_starts_empty_and_is_kept_aside`.
- [ ] Подключение: разрешение VPN → разрешение уведомлений (Android 13+, отказ не ошибка) → файлы правил → служба. Отказ в VPN даёт `vpn_denied`.
- [ ] Обновление: тот же поиск релиза, файл по ABI телефона, установщик системы.

### Task 4: Экраны

**Files:** Modify `src/app/**`, `src/lib/*.web.ts`, `modules/xray-vpn/index.web.ts`; Delete TypeScript-логику
Android и её тесты (их заменяют тесты Rust), `plugins/`, `modules/xray-vpn/android`, зависимости `expo-camera`.

**Interfaces:** Consumes: `snapshot.platform` (`android-<abi>` или имя настольной сборки). Produces: `isPhone`
вместо проверок `Platform.OS`.

- [ ] Тест `the_phone_shows_its_own_settings`: на телефоне есть выбор приложений, фоновая работа и системные настройки VPN, нет режима прокси; на компьютере наоборот.
- [ ] Сканер QR, ссылки `we1ssconnect://add` и `?mode=login`, «назад», отступы выреза и клавиатуры.
- [ ] Проверка версии WebView до загрузки экранов с сообщением на двух языках.

### Task 5: CI, релиз, документация

**Files:** Modify `.github/workflows/android.yml`, `README.md`, `CHANGELOG.md`, `docs/content/**`, `app.json`.

- [ ] Сборка трёх APK, подпись `apksigner` прежним ключом, прежние имена; проверка в CI: `applicationId`, `versionCode` и сертификат такие же, как у APK 1.11.5.
- [ ] `cargo clippy` для цели `aarch64-linux-android`; JVM-тесты плагина.
- [ ] Эмулятор в CI: обновление с 1.11.5 поверх, запуск, профили на месте.

### Task 6: Проверка на телефоне и ревью

- [ ] Одно независимое ревью всей ветки, исправления.
- [ ] Вместе с владельцем на телефоне: обновление поверх 1.11.5, подключение, смена сервера без обрыва, плитка, перезагрузка с «Постоянным VPN», kill switch, выбор приложений, QR, вход с кодом, профиль компании.

## Что нужно от владельца

**Разрешить вместе с планом** — скачаю и установлю на этот компьютер:
- Android NDK и недостающие части Android SDK с серверов Google (несколько гигабайт);
- цели Rust для Android через `rustup`, пакеты с crates.io, `tauri-cli`;
- `gomobile` и модули Go, зависимости Gradle из Maven Central и Google.

**Телефон:** один раз в начале (задача 1) и один раз в конце (задача 6), с отладкой по USB.
Пробная версия ставится рядом и нынешнее приложение не трогает. VPN на телефоне включаем только
вместе.

**Не сделаю без владельца:** не солью PR и не выпущу релиз.
