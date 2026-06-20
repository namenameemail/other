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

```bash
npm run tauri build
```

## Использование

### 1. Скачивание и объединение

- Вставь две ссылки на YouTube.
- Для видео 18+: включи cookies из браузера или нажми «Войти через yt-dlp OAuth».
- Выбери папку для сохранения.
- Нажми «Объединить».

Client Secret для этого блока **не нужен**.

### 2. Загрузка на YouTube

- Раскрой инструкцию и получи Client ID / Client Secret в Google Cloud Console (Desktop app, YouTube Data API v3).
- Сохрани credentials, войди через Google.
- Файл подставится автоматически после объединения (или выбери вручную).
- Нажми «Загрузить».

Credentials и токены хранятся в keychain ОС.
