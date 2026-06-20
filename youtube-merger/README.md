# YouTube Merger

Tauri-приложение: скачать два YouTube-видео, объединить, загрузить на канал.

## Установка

```bash
cd youtube-merger
npm run setup
```

## Запуск

```bash
npm run tauri dev
```

## Сборка

Сборка **unsigned** (без code signing).

### macOS

```bash
npm run build:macos
```

Если Node.js ещё не установлен — можно сразу:

```bash
bash scripts/build-macos.sh
```

Скрипт поставит Node через Homebrew (если есть brew), Rust, sidecars и соберёт приложение.

### Windows

Двойной клик `build-windows.cmd` или:

```powershell
npm run build:windows
```

`build-windows.cmd` **не требует** заранее установленный Node/npm — скрипт попробует `winget install OpenJS.NodeJS.LTS`, затем Rust и сборку.

### Linux

```bash
npm run setup
npm run build
```

Node.js 18+ нужен заранее (`https://nodejs.org` или пакет дистрибутива).

Артефакты: `src-tauri/target/release/bundle/`.

### Gatekeeper / SmartScreen (unsigned)

macOS: ПКМ → Открыть, или `xattr -cr "/path/to/YouTube Merger.app"`.

Windows: «Подробнее» → «Выполнить в любом случае».

## Логи

| Лог | Когда | Путь |
|-----|-------|------|
| Сборка | `build:macos` / `build:windows` | `build-logs/latest.log` |
| Runtime | probe, merge, yt-dlp | Linux/macOS: `/tmp/youtube-merger/merger.log`, Windows: `%TEMP%\youtube-merger\merger.log` |

При ошибке сборки или работы приложения приложи `build-logs/latest.log` и/или `merger.log`.

## Runtime-зависимости собранного приложения

- **Node.js** в PATH — yt-dlp решает JS-challenge YouTube (18+)
- **Chrome** залогинен в YouTube — для cookies на age-restricted видео

## Использование

### 1. Скачивание и объединение

- Вставь две ссылки на YouTube.
- Для видео 18+: нажми «YouTube login» и войди в Chrome.
- Выбери папку для сохранения.
- Нажми «Объединить».

Client Secret для этого блока **не нужен**.

### 2. Загрузка на YouTube

- Раскрой инструкцию и получи Client ID / Client Secret в Google Cloud Console (Desktop app, YouTube Data API v3).
- Сохрани credentials, войди через Google.
- Файл подставится автоматически после объединения (или выбери вручную).
- Нажми «Загрузить».

Credentials и токены хранятся в keychain ОС.
