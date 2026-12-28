# Lethal Rust — Windows x64 review alpha / Альфа-версия

## Быстрый запуск (RU)

1. Полностью распакуйте эту папку в обычное место, где Windows разрешает запуск приложений.
2. Запустите **Start Lethal Rust.cmd**. Лаунчер проверит SHA-256 обоих EXE, найдёт обычные библиотеки Steam и проверит точный отпечаток совместимого локального источника.
3. Если установка не обнаружена или несовместима, выберите собственную разрешённую папку игры. Введите полный путь либо **B** для штатного диалога выбора папки Windows. Не обходите проверку версии.
4. Если готовый приватный кэш уже существует в стандартном месте, он будет найден и повторно проверен. Иначе можно указать собственный кэш и **существующий разрешённый локальный экспорт** с его манифестом JSON. Для выбора папки или файла доступна кнопка-ответ **B / обзор**. Подтвердите частный импорт только своих разрешённых материалов.
5. Выберите **RU / EN** и **Low / Medium / Ultra**. Enter сохраняет текущие параметры; изменение графического пресета требует отдельного подтверждения.

**Важное ограничение:** в архиве находятся нативный клиент и лаунчер, а не оригинальные игровые данные. Для запуска необходимы совместимый точный локальный источник v81 и заранее подготовленный разрешённый экспорт с хешами манифеста. Автоматического извлечения всех данных из установленной игры пока нет. Если версия Steam другая, лаунчер откажет в запуске. Совпадение отпечатка подтверждает только совместимость файлов, не наличие лицензии. Не загружайте чужие ресурсы и не меняйте Steam AppID.

Профиль совместимости: `v81-local-fingerprint-874a3f9e68a6`.

Это локально проверенный **review alpha**, не готовый коммерческий релиз. Чистый Windows-клиент прошёл скрытый тест главного меню с подготовленным приватным кэшем. Полное прохождение игры, все существа, Steam-кооператив и совместимость сторонних DLL пока не сертифицированы. Музыка, озвучка, меши, текстуры, карты оригинальной игры, сторонние DLL и .NET runtime **не включены**. Дополнительный .NET-мост выключен. Без отдельно предоставленных разрешённых ресурсов приложение не выдаёт фиктивную готовность.

## Quick start (EN)

1. Extract the entire folder.
2. Double-click **Start Lethal Rust.cmd**. The helper validates both executable hashes, then discovers ordinary Steam libraries and checks the exact compatible local source fingerprint.
3. If no compatible installation is found, select your own authorised installation. Enter its full path or type **B** to open the standard Windows folder picker. Unsupported source data is rejected.
4. A compatible default prepared private cache is checked automatically. If it is absent, select an existing authorised private export and its JSON manifest (type **B** to browse). Confirm the local import explicitly.
5. Choose **RU / EN** and **Low / Medium / Ultra**. Press Enter to retain current choices; applying a named graphics preset requires explicit confirmation.

This archive contains a first-party native client and launcher, **not an original game data package**. An exact compatible source and an authorised, **already-exported local data manifest** are required. No audited one-click extraction pipeline is provided. A matching fingerprint is not a license attestation. An unsupported Steam build is rejected; there is no Steam AppID spoofing or DRM bypass.

The clean Windows client passed a hidden main-menu smoke with a prepared private cache. Full gameplay, all content, Steam co-op and third-party DLL compatibility are not certified. No original meshes, textures, maps, music, voice, third-party DLLs or .NET runtime are bundled. The optional managed bridge is disabled.

## Manual commands / Ручной запуск

If your Windows execution policy prevents running the PowerShell helper, **do not disable it**. In a normal Command Prompt opened in this folder, run the launcher directly:

```bat
launcher.exe doctor --json
launcher.exe doctor --game-root "C:\Path\To\Your\Authorised\Game" --json
```

When a compatible exact source and an already-authorised private export are available:

```bat
launcher.exe prepare --game-root "C:\Path\To\Your\Authorised\Game" --export-root "D:\Your\Private\Export" --manifest "D:\Your\Private\Export\lre-local-export.json" --confirm-local
```

Example manifest shape (replace placeholder values with actual export path, size and independently verified SHA256, and include every required local data file; the example is not a playable manifest):

```json
{
  "schema": 1,
  "source_profile": "v81-local-fingerprint-874a3f9e68a6",
  "files": [
    { "path": "assets/ship-visible-interior-fixture/manifest.json", "bytes": 123, "sha256": "<64 hexadecimal characters>" }
  ]
}
```

Check without creating a game process or profile:

```bat
launcher.exe play --game-root "C:\Path\To\Your\Authorised\Game" --client "%CD%\lre_ship_client.exe" --client-sha256 921D1FC293792994F38F63835A7D461ACDC74CEC22D255352C43C53318D709EC --dry-run
```

Remove `--dry-run` only when the verified private data is ready and you want to start the game. Optional `--lang ru` / `--lang en` and `--preset low` / `--preset medium` / `--preset ultra` select the existing native settings. Otherwise current choices remain. Add an absolute `--cache-root "D:\Your\Private\Cache"` if desired; the default is `%LOCALAPPDATA%\LethalRust\PrivateCache`. Preparation never overwrites an existing incompatible cache, game installation, or saved game.

The launcher verifies both the exact source fingerprint and the complete imported manifest. A successful import is not proof of complete gameplay. A local cache is private; never publish it or package it with these executables.

## Integrity / Контрольные суммы

Check the archive against the checksums in `SHA256SUMS.txt` obtained from the release. The wrapper validates the two exact client and launcher file hashes before invoking either executable.

- `launcher.exe` — Windows x64 first-party local-data launcher.
- `lre_ship_client.exe` — Windows x64 clean review client.
- `Start Lethal Rust.cmd` — conventional entry point.
- `Start-Lethal-Rust.ps1` — bilingual helper, standard Windows folder/file picker and safe argument passing.
- `README.md`, `SHA256SUMS.txt` — usage and integrity.

The actual local-data preparation and client runtime prerequisites are intentionally separate from public binaries.
