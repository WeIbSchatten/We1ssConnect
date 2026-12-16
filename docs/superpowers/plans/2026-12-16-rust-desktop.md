# We1ssConnect на Rust: дизайн и план

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

Дата: 2026-12-16. Подход принят владельцем в тот же день (Tauri, логика на Rust, Xray остаётся
ядром, OpenWrt не трогаем). Этот документ ждёт утверждения.

**Goal:** Перевести приложение для Windows и Linux с Go/Wails на Rust/Tauri без потери функций и
данных, добавив режим «только авто» для клиентов каталога; Android — следующим этапом.

**Architecture:** Вся логика (конфиг, подписки, правила, хранилище, вход) — в крейте Rust без
зависимости от интерфейса. Оболочка Tauri показывает нынешние экраны и вызывает этот крейт.
Xray работает в отдельном процессе-помощнике на Go, с которым Rust говорит по локальному HTTP.

**Tech Stack:** Rust 1.100, Tauri 2, serde, reqwest (rustls), tokio; нынешний React Native Web;
Go 1.27 только для ядра Xray.

## Зачем и чего не ждать

Выигрыш: одна логика для компьютера и телефона, строгие типы, управление сетью и ключами в
безопасном по памяти коде, падение ядра Xray не роняет окно приложения.

**Размер почти не изменится:** основное место занимает Xray, а он остаётся. Скорость VPN тоже
определяет Xray.

## Решения

| Вопрос | Решение |
| --- | --- |
| Xray | Тот же `core/` на Go, собранный отдельной программой `we1ssconnect-core` |
| Интерфейс | Нынешние экраны остаются, меняется только мост `modules/xray-vpn/index.web.ts` |
| Где состояние | В Rust; интерфейс читает и подписывается, сам ничего не хранит |
| Данные пользователя | Тот же файл и ключ `state.v1`; профили, настройки и вход сохраняются при обновлении |
| Обновление со старой версии | Имена файлов релиза, папка установки и запись в «Программах» прежние |
| Клиенты каталога | Режим «только авто» входит сразу (раздел 9 спецификации панели) |
| Второй шаг входа (2FA) | После PR 2FA в панели: сейчас проверить его не на чем |
| Версия | Та же серия, что у панели: 1.13.x (`scripts/check-version-series.sh`) |
| Android | Отдельный план после проверки настольной версии |

**Меняется прежний порядок:** раньше Rust шёл после 2FA. Теперь: Rust для компьютера → 2FA в панели
и приложении → Android.

Отвергнуто: полностью свой клиент на Rust вместо Xray (потеряем XHTTP и новые протоколы, годы
догонять); Xray как библиотека внутри процесса Rust (две среды выполнения в одном процессе, падение
ядра закрывает приложение); новый интерфейс на Rust (переделка всех экранов без пользы).

## Этап 1. Что делаю без вас

Ветка `claude/rust-desktop` в репозитории We1ssConnect, в конце — PR.

**Сделаю сам:** код, тесты, локальную сборку для Windows, коммиты, отправку ветки, открытие PR,
исправление упавшего CI.

**Не сделаю без вас:** не солью PR и не выпущу релиз приложения; не включу на вашем компьютере VPN
или системный прокси (это меняет интернет всей машины); не трону роутер и мост.

**Скачаю и установлю** (прошу разрешить вместе с планом):
- пакеты Rust с crates.io и `tauri-cli` через `cargo install`;
- пакеты npm проекта и `@tauri-apps/api`;
- модули Go для нынешнего `core/`;
- `wintun.dll` с wintun.net, тем же адресом и контрольной суммой, что в CI;
- NSIS для сборки установщика, который Tauri скачивает сам с GitHub.

## Global Constraints

- Поведение по умолчанию прежнее: системный прокси, без запроса прав администратора.
- Порты 10808 и 10809, адреса TUN, имя `We1ssConnect` и теги `tun-in`, `s-`, `main` не меняются.
- Помощник слушает только 127.0.0.1 и требует токен; токен не передаётся в командной строке.
- Ключи серверов, токены и пароли не попадают в журнал и тексты ошибок.
- После отключения, выхода и падения приложения системный прокси, маршруты и фильтры сняты.
- Тест сначала красный. Тесты на TypeScript и Go не удаляются, пока их случаи не перенесены.
- Без `Co-Authored-By` в коммитах. `git add` только по именам файлов.

## Review Focus

1. Обновление с 1.11.5: файл состояния старой версии, в том числе битый или без новых полей.
2. Приложение убито во время работы: помощник закрывается сам, прокси снят при следующем старте.
3. Смена сервера при включённом kill switch: трафик не идёт мимо туннеля.
4. Отказ в окне UAC или pkexec: понятная ошибка, приложение работает дальше.
5. Подписка в base64, с пустыми строками, неизвестным протоколом или IPv6-адресом.

## Структура

| Путь | Ответственность |
| --- | --- |
| `rust/Cargo.toml` | Рабочее пространство |
| `rust/app-core/` | Логика: `config`, `rules`, `subscription`, `portal`, `state`, `updater` |
| `rust/engine/` | Запуск помощника, HTTP-клиент, сеанс, проверка связи, kill switch |
| `rust/desktop/` | Tauri: команды, трей, системный прокси, права, окно |
| `core/cmd/we1ssconnect-core/` | Помощник на Go: нынешний `desktop/helper.go` без Wails |
| `modules/xray-vpn/index.web.ts` | Мост экранов к командам Tauri |
| `src/lib/*` | Остаётся отображение; логика уходит в Rust |

---

### Task 1: Логика конфига и правил

**Files:** Create `rust/Cargo.toml`, `rust/app-core/src/{lib,model,rules,config}.rs`; Test `rust/app-core/tests/config.rs`, `rust/fixtures/config/*.json`.

**Produces:** `model::{Profile, Server, Settings, Outbound}` (serde, имена полей как в `state.v1`); `config::build_vpn_config(servers: &[Server], fallback: &Server, settings: &Settings, geo: bool) -> serde_json::Value`; `config::build_ping_config(&Outbound, &Settings) -> Value`; `config::server_endpoint(&Outbound) -> Option<Endpoint>`; `rules::parse_entries(&str) -> Parsed`.

- [ ] Выгрузить из нынешнего `src/lib/config.ts` эталонные JSON: каждая настройка по отдельности, VLESS Reality, Vision, XHTTP, VMess, Trojan, Shadowsocks, Hysteria2, с геофайлами и без них.
- [ ] Тест: `build_vpn_config` даёт тот же JSON, что эталон; случаи из `config.test.ts` и `rules.test.ts` перенесены. Увидеть красный.
- [ ] Реализовать, `cargo test -p app-core` зелёный. Commit `feat(rust): xray config and routing rules`.

### Task 2: Состояние, подписки и вход

**Files:** Create `rust/app-core/src/{state,subscription,portal,updater}.rs`; Test `rust/app-core/tests/{state,subscription,portal}.rs`.

**Produces:** `state::Store::open(path) -> Store` с `get()`, `update(|s| …)`, `subscribe()`; `subscription::refresh(&Store, id) -> Result<(), AppError>`; `portal::login(base, login, password, device) -> Result<Profile, PortalError>`; трейт `ShareLinks { fn convert(&self, text: &str) -> Result<Value> }` (реализует помощник).

- [ ] Тесты: файл состояния 1.11.5 читается и сохраняется без потерь, включая неизвестные поля; битый файл откладывается копией `.broken`, а не затирается; запись атомарная.
- [ ] Тесты через локальный HTTP-сервер: случаи `subscription.test.ts`, `account.test.ts`, `portal.test.ts`; отозванный токен оставляет старые серверы; вход во время обновления не затирается.
- [ ] Тесты режима каталога: запрос несёт `X-We1ssConnect-Features: auto-only`; ответ с `X-We1ssBoard-Policy: auto-only` ставит `restricted`; у такого профиля `state` отдаёт интерфейсу ноль серверов и никаких адресов; политика снята — серверы вернулись; `app_update_required` и `directory_restricted` дают свои тексты.
- [ ] Реализовать, зелёный. Commit `feat(rust): state, subscriptions and portal login`.

### Task 3: Помощник с Xray

**Files:** Create `core/cmd/we1ssconnect-core/main.go`; Move `desktop/helper.go` и его проверку конфига в `core/helper/`; Test `core/helper/helper_test.go`.

**Produces:** программа, которая читает токен и порт из первой строки stdin (при повышенных правах — из файла, доступного только пользователю и удаляемого после чтения), отвечает на прежние пути `/start`, `/stop`, `/target`, `/traffic`, `/observation`, `/balancer`, `/delay`, `/health` и новые `/convert`, `/share`, `/ping`, `/http`, `/version`; завершается, когда закрылся stdin или пропал процесс приложения.

- [ ] Перенести тесты `helper_test.go`; добавить: запрос без токена — 401, закрытие stdin останавливает программу за 2 секунды, конфиг с лишними файлами и портами отклоняется. Красный.
- [ ] Реализовать, `go test ./...` в `core/` зелёный. Commit `feat(core): standalone xray helper`.

### Task 4: Сеанс и kill switch

**Files:** Create `rust/engine/src/{lib,client,session,probe,desktop_config}.rs`; Test `rust/engine/tests/session.rs`.

**Produces:** трейт `Engine` (те же действия, что `engine` в Go); `Session::{start, stop, set_target, set_kill_switch, status}`; поток `Status { state, error }` с состояниями `disconnected, connecting, connected, blocked, error`.

- [ ] Перенести случаи `session_test.go`, `config_test.go`, `engine_test.go` с подставным `Engine`; добавить смену сервера при kill switch и опоздавший запуск помощника. Красный.
- [ ] Реализовать. Проверить с настоящим помощником в режиме без TUN на случайных портах: старт, `/health`, остановка. Commit `feat(rust): session and kill switch`.

### Task 5: Приложение Tauri

**Files:** Create `rust/desktop/{tauri.conf.json,build.rs,src/*}`; Modify `modules/xray-vpn/index.web.ts`, `src/lib/{store,subscription,account,config,vpn,live,updater}.ts`; Test `rust/desktop/src/proxy_*.rs`, нынешние тесты `src/lib`.

**Produces:** команды Tauri по списку `Bridge` из `index.web.ts`; трей «Подключить / Отключить»; один экземпляр; системный прокси Windows и Linux; повышение прав через UAC и pkexec.

- [ ] Тесты: прокси включается и возвращается к прежним значениям (на Windows — в отдельном временном ключе реестра, не в настоящих настройках); флаг падения снимает прокси при старте; отказ UAC/pkexec даёт `vpn-declined`.
- [ ] Перевести экраны на состояние из Rust. Окну разрешены только собственные файлы и перечисленные команды.
- [ ] Для `restricted`-профиля: нет списка серверов, адресов, «Поделиться», QR, Telegram-ссылок и ссылки подписки; в трее и уведомлениях нет имени сервера.
- [ ] Проверить окно вживую на этом компьютере: старт, экраны, темы, языки, добавление тестовой подписки, без подключения VPN. Commit `feat(desktop): tauri shell`.

### Task 6: Сборка, установщик и CI

**Files:** Modify `.github/workflows/android.yml`, `desktop/installer/project.nsi` → `rust/desktop/installer/`; Delete `desktop/` (Wails); Modify `README.md`, `NOTICE.md`, `CHANGELOG.md`, страницы `docs/` для разработчиков.

- [ ] Имена файлов прежние: `we1ssconnect-desktop-<версия>-windows-amd64-setup.exe` и `-linux-amd64`. Linux остаётся одним исполняемым файлом: помощник вложен внутрь и распаковывается в папку пользователя с проверкой контрольной суммы.
- [ ] CI: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test` на Windows и Linux; сборка Android прежним способом не ломается.
- [ ] Собрать установщик локально и проверить его содержимое, не устанавливая поверх вашего приложения.
- [ ] Commit `build(desktop): ship the tauri app`. Свежий рецензент проверяет ветку, важные замечания исправляются. Отправить ветку и открыть PR.

## Что проверить вам перед выпуском

1. Обновление поверх установленной 1.11.5: серверы, вход и настройки на месте.
2. Подключение через системный прокси и в режиме VPN на Windows, kill switch при обрыве.
3. То же на Linux, если есть под рукой.

До этого PR не сливаем: автоматические тесты не заменят настоящее подключение.

## Этап 2. Android (отдельный план)

Оболочка Tauri с теми же экранами и крейтом `app-core`. `XrayVpnService`, плитка и уведомление
остаются на Kotlin: этого требует система. Идентификатор приложения и ключ подписи прежние, чтобы
обновление ставилось поверх. Понадобится ваш телефон: экраны станут веб-страницей внутри
приложения, и плавность надо оценить вживую. Если она окажется хуже, оставим нынешний интерфейс
Android и подключим к нему ту же логику на Rust.
