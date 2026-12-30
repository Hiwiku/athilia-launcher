# Athilia Launcher 0.1.2-beta

Лаунчер для сервера **play.athilia.fun**. Он устанавливает Minecraft 1.21.11, Java и Fabric, а перед запуском проверяет файлы сборки. В «Библиотеке» можно менять набор модов, шейдеров и ресурспаков.

## Установка

Установщик Windows пока без цифровой подписи. Windows может показать предупреждение о неизвестном издателе. [Code signing policy](SIGNING.md) · [Обработка данных](PRIVACY.md)

| Система | Скачать | Как установить |
| --- | --- | --- |
| Windows 10/11 x64 | [Установщик EXE](../../releases/download/v0.1.2-beta/Athilia-Launcher-Setup-0.1.2-beta.exe) | Закройте лаунчер и запустите установщик. Нужен WebView2 Runtime. |
| Debian 12 / Ubuntu 24.04 x64 | [Пакет DEB](../../releases/download/v0.1.2-beta/Athilia-Launcher-0.1.2-beta-Debian-amd64.deb) | `sudo apt install ./Athilia-Launcher-0.1.2-beta-Debian-amd64.deb` |
| Arch Linux x86_64 | [Пакет для pacman](../../releases/download/v0.1.2-beta/Athilia-Launcher-0.1.2-beta-Arch-x86_64.pkg.tar.zst) | `sudo pacman -U ./Athilia-Launcher-0.1.2-beta-Arch-x86_64.pkg.tar.zst` |

В Linux выполняйте команду из папки загрузок. Сверить файлы можно по [SHA256SUMS](../../releases/download/v0.1.2-beta/SHA256SUMS): в Linux используйте `sha256sum имя_файла`, в PowerShell — `Get-FileHash имя_файла`.

Для [первого входа](#первый-вход) понадобятся интернет, аккаунт Athilia и доступ к Telegram. Интерфейс встроен в лаунчер. Для самостоятельной сборки не нужны Python, npm, аккаунт Athilia или ключи разработчиков.

Автообновление включено по умолчанию. Отключить его можно в «Настройках → Запуск». Свои моды можно добавить в `mods` любой сборки. Выбирайте уникальные имена файлов: лаунчер обновляет файлы с именами из каталога Athilia.

## Собрать и запустить

Скачайте архив исходников, распакуйте его и откройте терминал в каталоге с `Cargo.toml`. Используйте актуальную стабильную версию Rust с Cargo и поддержкой Rust 2024. Проверьте её командой `rustc --version`.

### Arch Linux

Если Rust уже установлен через rustup, уберите `rust` из команды:

```sh
sudo pacman -S --needed base-devel rust gtk3 webkit2gtk-4.1 dbus libsecret \
  xdotool openssl pkgconf libarchive util-linux desktop-file-utils xdg-utils hicolor-icon-theme
```

Для сохранения входа нужен работающий Secret Service, например GNOME Keyring. Одной библиотеки `libsecret` для этого недостаточно.

### Debian и Ubuntu

```sh
sudo apt update
sudo apt install build-essential pkg-config libgtk-3-dev libwebkit2gtk-4.1-dev \
  libdbus-1-dev libssl-dev libxdo-dev libsecret-1-0 libarchive-tools xdg-utils
```

Установите [Rust через rustup](https://rustup.rs/), если в дистрибутиве нет актуальной версии.

### Linux: запуск из исходников

Выполняйте команды от обычного пользователя. При первой сборке Cargo скачает зависимости. Флаг `--locked` сохраняет версии из `Cargo.lock`.

```sh
cargo test --locked
cargo build --release --locked
./target/release/athilia-launcher --smoke-test
./target/release/athilia-launcher
```

Для установки через pacman можно сразу собрать пакет вместо ручного запуска:

```sh
sh packaging/build-arch.sh
sudo pacman -U ./dist/Athilia-Launcher-0.1.2-beta-Arch-x86_64.pkg.tar.zst
```

Для сборки `.deb` в контейнере Debian 12 установите Podman и выполните `sh packaging/build-linux.sh`. Пакет появится в `.build/installers/`.

### Windows x64

Установите Rust для MSVC, Visual Studio Build Tools с компонентами C++ и Windows SDK, а также Microsoft Edge WebView2 Runtime. В PowerShell выполните:

```powershell
cargo test --locked
cargo build --release --locked
.\target\release\athilia-launcher.exe --smoke-test
.\target\release\athilia-launcher.exe
```

Для сборки установщика дополнительно понадобится NSIS. Запустите `.\packaging\build-windows.ps1`. Результат появится в `.build\installers`.

## Первый вход

1. Введите никнейм и пароль от сервера Athilia. Подтвердите вход в Telegram.
2. Оставьте активной сборку Athilia и нажмите «Установить игру». Дождитесь загрузки Java и файлов Minecraft.
3. Нажмите «Запустить». Если игра запросит адрес сервера, укажите `play.athilia.fun`.

Для экспериментов с модами откройте «Библиотеку» и нажмите «Создать». У каждой сборки своя папка. Java, библиотеки и основные файлы игры общие. Каталог модов и Athilia Login доступны для Fabric, Quilt, Forge и NeoForge. В пользовательских сборках автоматически устанавливается только Athilia Login. В Vanilla моды отключены.

Поиск и загрузка дополнений идут через Athilia Core. В «Настройки → Источники» по умолчанию выбран Modrinth. Доступность CurseForge зависит от конфигурации Core. Во время игры можно менять шейдеры и ресурспаки. Перед изменением модов закройте Minecraft.

Чтобы удалить свою сборку, выберите её в списке, закройте список и нажмите «Удалить». Лаунчер переключится на Athilia. Миры и файлы останутся на диске. Если хотите убрать их вручную, откройте папку сборки до удаления и сохраните нужные миры.

## Данные и сетевые подключения

Лаунчер хранит данные в `$XDG_DATA_HOME/Athilia` (обычно `~/.local/share/Athilia`) на Linux и `%LOCALAPPDATA%\Athilia` на Windows. В `preferences.json` лежат настройки, в `accounts.json` — список аккаунтов, в `presets.json` — список сборок. В `minecraft/` и `presets/` могут быть ваши миры. Сделайте резервную копию перед очисткой этих папок.

Токены сохранённых сеансов хранятся в системном хранилище учётных данных. **Любой, кто работает под вашим пользователем ОС, может переключаться между сохранёнными аккаунтами.** На общем компьютере используйте отдельные профили ОС.

* Лаунчер отправляет данные входа по HTTPS на `service.athilia.fun/api/launcher`. Через этот же API он получает профиль, новости, каталог файлов и сведения об обновлениях. Онлайн запрашивает у `play.athilia.fun`.
* Minecraft и Java загружаются с серверов Mojang. Выбранный загрузчик может обращаться к собственным серверам и репозиториям библиотек.
* Встроенный браузер получает интерфейс с локального адреса `127.0.0.1`.

Лаунчер проверяет подпись Ed25519 каталога Athilia встроенным открытым ключом, а файлы из каталога сверяет по размеру и SHA-256. Подпись подтверждает происхождение каталога. Она не гарантирует безопасность кода внутри мода. Устанавливайте моды только из источников, которым доверяете.

## Где проверить код

| Что интересует | Исходники |
| --- | --- |
| Запуск приложения, настройки и команды интерфейса | [main.rs](native/main.rs), [shell.rs](native/shell.rs), [window.rs](native/window.rs) |
| Вход, сохранение аккаунтов и проверка подписи | [remote.rs](native/remote.rs), [accounts.rs](native/accounts.rs) |
| Установка игры, запуск Java и выдача билета | [game.rs](native/game.rs), [lyceris](vendor/lyceris/) |
| Загрузки, обновления, кэш и сборки | [content.rs](native/content.rs), [cache.rs](native/cache.rs), [presets.rs](native/presets.rs) |
| Интерфейс и связь с Rust | [frontend](src/launcher/frontend/), [desktop.js](native/desktop.js) |
| Создание пакетов | [packaging](packaging/) |

`cargo test --locked` запускает тесты Rust. `--smoke-test` проверяет наличие основных файлов интерфейса внутри программы. Для тестов интерфейса нужен Node.js 22.18 или новее:

```sh
node --test tests/launch.test.mjs tests/market.test.mjs tests/panels.test.mjs
```

При отправке отчёта об ошибке укажите ОС, версию лаунчера и шаги для повторения. Не публикуйте пароли, коды подтверждения, токены или содержимое папки данных целиком.

## Лицензия

Код лаунчера распространяется по [GPL-3.0-only](LICENSE). У [lyceris](vendor/lyceris/LICENSE), [Lucide](src/launcher/frontend/assets/lucide-LICENSE.txt) и [шрифтов](src/launcher/frontend/assets/fonts/) свои лицензии. Игровые файлы Minecraft в репозиторий не входят.
