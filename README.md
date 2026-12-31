# Rust Suite — Набор нативных приложений для Windows 11 и Android

**Rust Suite** — единая экосистема быстрых десктоп-приложений для Windows 11 (**Tauri v2 + Rust + Windows API**, без `sysinfo`) и нативного пульта управления на **Android (Kotlin + Jetpack Compose)** с общей системой из **22 тем (включая Liquid Glass)**, единой консолью запуска и собственным графическим установщиком.

> **Скачать готовый установщик (`RustSuite-Setup.exe`) и Android APK (`RustRemote.apk`):**
> [GitHub Releases → последняя версия](https://github.com/plages837/rust-suite/releases/latest)

## Скриншоты

| Rust Suite Hub (общая консоль) | Установщик RustSuite-Setup.exe |
| --- | --- |
| ![Rust Suite Hub](docs/screenshots/hub_v1.png) | ![Rust Suite Setup](docs/screenshots/installer_v1.png) |

| Rust Harness AI v4 | Rust Remote (ПК-сервер) |
| --- | --- |
| ![Rust Harness](docs/screenshots/harness_v4_main.png) | ![Rust Remote](docs/screenshots/remote_v1_desktop.png) |

| Проводник Rust | Диспетчер задач |
| --- | --- |
| ![Rust Explorer](docs/screenshots/explorer_v10_liquid_glass.png) | ![Task Manager](docs/screenshots/tm_v8_liquid_glass.png) |

## Состав проекта

| Приложение | Папка | Стек | Основные возможности |
| --- | --- | --- | --- |
| **Rust Suite Hub** | `apps/rust-suite-hub` | Rust + Tauri v2 (`#![deny(unsafe_code)]`) | Единый лаунчер, живые статусы PID/RAM, поиск (`Ctrl+K`), автозапуск Windows, общая консоль `suite>` (`status`, `open`, `stop`, `theme`, `apk`, `autostart`) |
| **Rust Suite Setup** | `installer` | Rust + Tauri v2 + `zip` + `rfd` | Однофайловый графический установщик со всеми встроенными приложениями, выбором компонентов, ярлыками на рабочий стол/Пуск, регистрацией в Windows и деинсталлятором `uninstall.ps1` |
| **Диспетчер задач** | `apps/task-manager` | Rust + Tauri v2 + WinAPI | Процессы с иконками, CPU/RAM, DXGI GPU, питание, TCP/UDP порты + CSV, потоки, GDI/USER, SHA-256 + VirusTotal, свойства WinAPI |
| **Проводник Rust** | `apps/rust-explorer` | Rust + Tauri v2 + WinAPI | Вкладки, поиск на Rust, архиватор ZIP/TAR/GZ, фото/видео плеер (субтитры, A–B), дубликаты, сравнение файлов, теги, CSV-таблицы |
| **Rust Taskbar** | `apps/rust-taskbar` | Rust + Tauri v2 + WinAPI | Кастомная панель задач / плавающий док, меню Пуск, трей, раскладка RU/EN, медиа, 22 темы с живой синхронизацией |
| **Rust Harness AI** | `apps/rust-harness` | Rust + Tokio + reqwest SSE (`#![deny(unsafe_code)]`) | ИИ-агент без лагов, кастомные провайдеры (OpenAI / Ollama / Anthropic), поисковый селектор моделей, разрешения (`Спрашивать / Авто / Только чтение`), встроенный браузер и выбор папок (`rfd`) |
| **Rust Remote (ПК)** | `apps/rust-remote` | Rust + Tokio + WinAPI | HTTP/1.1 API, UDP-автопоиск (`8766`), PIN-код, QR-код, веб-панель для телефона, раздача APK по Wi-Fi, питание/таймеры, тачпад и снимок экрана |
| **Rust Remote (Android)** | `apps/rust-remote-android` | Kotlin + Jetpack Compose + Material 3 | 4 вкладки: Питание, Приложения, Тачпад (+ экран ПК), Связь; автопоиск ПК в Wi-Fi |

## Быстрый старт

### Вариант 1: Установщик (Windows 11)
1. Скачайте `RustSuite-Setup.exe` со страницы [Releases](https://github.com/plages837/rust-suite/releases/latest).
2. Выберите нужные компоненты (включая `RustRemote.apk` для Android) и папку установки.
3. Запустите **Rust Suite Hub** — все приложения и общая консоль доступны из одного окна.

### Вариант 2: Сборка из исходников
Требуются: **Rust (stable)**, **Node.js + Tauri CLI v2**, и для Android — **JDK 17 + Android SDK 35 + Gradle 8.9**.

```powershell
# Сборка любого десктоп-приложения
cd apps/rust-suite-hub
npx tauri build --no-bundle

# Сборка Android APK
cd apps/rust-remote-android
gradle assembleDebug

# Пересборка единого установщика RustSuite-Setup.exe
powershell -ExecutionPolicy Bypass -File scripts/build-installer.ps1
```

## Синхронизация тем
Все приложения используют общий файл `%LOCALAPPDATA%\RustSuite\theme.json` с **22 темами** (включая `liquid-glass`, `liquid-dark`, `liquid-aurora`, `crystal-light`). Сменить тему можно из любого приложения или командой в консоли Hub:
```text
suite> theme liquid-glass
suite> theme crystal-light
```

## Лицензия
[MIT](LICENSE)
