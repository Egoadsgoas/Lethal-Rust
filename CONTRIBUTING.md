# Contributing / Участие в разработке

[English](README.md) · [Русский](README.ru.md) · [Build guide](BUILDING.md)

Help improve independently authored code, not reproduce or redistribute original game assets. The development branch is a preview; prefer small verifiable changes over claims of completed gameplay.

## Where to work

| Area | Source paths |
|---|---|
| Render, settings, HUD, terminal | `renderer/src/`, `menu/src/` |
| Movement and physics | `movement/src/`, `physics/src/`, `ship-walk/src/` |
| Procedural geometry, scrap and mission flow | `dungeon-port/src/`, `factory-scrap-handoff/src/`, `scrap-port/src/`, `mission-session/src/` |
| Economy and persistence | `company-sale/src/`, `progress-save/src/` |
| Networking and trusted managed boundary | `replication/src/`, `mod-bridge/src/`, `mod-bridge/managed/` |
| Private-data validation and launch | `launcher/src/` |

1. Read the relevant module contracts and existing tests before changing behaviour. Keep authority, item identity, checksums and runtime validation in the native owner.
2. Keep new source data, examples and fixtures independently created or explicitly licensed for redistribution. For private local integration tests, provide the fixture through a separate authorised runtime root; record what was actually tested.
3. Build and test using external caches as described in [BUILDING.md](BUILDING.md). Use scoped tests for your change. Do not mark an unimplemented path as passed, synthesize missing input to avoid a failing test, or present a catalogue as live functionality.
4. Describe the affected system, exact command, toolchain, expected and actual output, and remaining limitations. Avoid user names, private paths, credentials, personal save data, raw game dumps and private logs/screenshots.
5. Update these docs only with supported evidence. Changes to package format, imported asset paths, dependency licenses or capability boundaries need specific review.

## Asset and license boundary

[Asset pipeline](docs/ASSET_PIPELINE.md) explains the private import manifest. Do not commit extracted game assets, original music/voice, animations, binaries, proprietary shader translations, third-party SDK/runtime distributions, generated Cargo output, or user saves. Original or third-party rights are not transferred by the project's MIT license. Preserve upstream license and notice texts; do not strip attribution. Include an independent origin/license record for each new redistributable asset.

Для русскоязычных участников: пишите описание результата на русском или английском, указывайте реально пройденные тесты, не помещайте приватные материалы и извлечённый контент в репозиторий. Не обещайте совместимость с игрой, когда проверена только отдельная система.
