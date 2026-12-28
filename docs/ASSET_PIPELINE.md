# Local asset pipeline / Локальные ресурсы

[README](../README.md) · [Русский README](../README.ru.md) · [Build guide](../BUILDING.md) · [Launcher guide](../launcher/README.md)

The public source does not include the original game resources. The launcher accepts **only a previously prepared, explicitly authorised local export**. There is no automatic original exporter or extraction of copyrighted music/voice. The provenance review did not clear any existing standalone runtime media for public redistribution: those materials remain source-bound, original-derived, or private. Independently authored code/shaders and this neutral synthetic example are included; no original media substitute is supplied. Any separately included public asset must have its own independently documented redistribution permission. The code license does not license assets.

## Runtime root and version

The admitted local installation profile is `v81-local-fingerprint-874a3f9e68a6` (exact file length/hash matching). The tested Steam build 22825947 was incompatible; version name alone is not sufficient. Run `doctor` first. Do not copy entire installations, guess missing resource contents, or bypass a mismatch.

The client receives its own private runtime root from the launcher. Keep the installation, existing export and cache in separate directories outside the source repository and Steam library. Required baseline **relative paths** checked by the launcher are:

| Purpose | Relative path |
|---|---|
| Ship geometry | `assets/ship-static-fixture/manifest.json`, `assets/ship-visible-interior-fixture/manifest.json` |
| Ship collisions | `assets/ship-collision-fixture/manifest.json` |
| Gameplay configuration | `assets/original-gameplay-serialized.json` |
| Camera and terminal display | `renderer/private-output/source-camera-6903.json`, `renderer/terminal-canvas.json` |
| Controls and interactions | `ship-walk/private-output/source-interaction.json` |
| Menu data and renderer contract | `menu/private/original-ui.json`, `menu/private/renderer-contract.json` |

These are names of required local input contracts, not supplied original data. Additional model, texture, animation, interior, prefab and configuration files are referenced by local manifests; the list above alone cannot make a playable cache. A 3,942-file, 788,598,642-byte non-audio export passed private preparation during review.

## Export manifest (schema 1)

Use case-sensitive relative names as expected by the local client, forward slashes, the exact source profile and per-file byte counts and SHA-256. The launcher validates names against its permitted prefixes and file types (`json`, `jsonl`, `obj`, `png`, `ttf`, `bin`, `skin`, `u16le`, `rgba`, `native-bc` where admitted by the path validator). A permitted extension is **not** a redistribution permission. The private import rejects executables, DLLs, archives, audio/voice, personal settings, reserved filenames, reparse points, duplicates and input outside the specified root. Files must be nonempty and at most 512 MiB each, and total payload must be strictly below 4,000,000,000 bytes.

A minimal **synthetic, non-playable** manifest example for a harmless two-byte JSON file containing exactly `{}` (no trailing newline or BOM):

```json
{
  "schema": 1,
  "source_profile": "v81-local-fingerprint-874a3f9e68a6",
  "files": [
    {
      "path": "assets/example.json",
      "bytes": 2,
      "sha256": "44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a"
    }
  ]
}
```

The exact tiny resource and its manifest are also available as the [synthetic example folder](examples/minimal-export/README.md). This demonstrates the format and digest only. It is not a game fixture, original geometry, or a recommendation to attempt play with an incomplete manifest.

Use the commands in [BUILDING.md](../BUILDING.md): `doctor`, then `prepare --export-root ... --manifest ... --confirm-local`, then `play --dry-run` with the exact trusted client checksum. Preparation writes a verified `runtime-manifest.json` and `prepared.json` to a separate private fingerprint cache, never to the install/export/repository.

## Independently authored public material

If contributing a genuinely original or redistributable asset, record relative path, format/version, SHA-256, origin and applicable license/permission, and put it through review before commit. Do not include an original game file, derived source shader, external font, mesh, music, voiceprint or personal image merely because it can be loaded. Test synthetic geometry or a generic author-created placeholder as such, never claim it is the original game's model or a completed game level.

Optional licensed user audio belongs in the **separate private cache**, not in this import or repository. See the [launcher audio section](../launcher/README.md#optional-user-supplied-audio); no stock soundtrack is copied.

По-русски: ресурсы для запуска находятся отдельно, в разрешённом локальном экспорте и приватном кэше. Манифест фиксирует версию, относительное имя, количество байтов и SHA-256 каждого файла. Пример выше содержит искусственный JSON, не данные игры. Совпадение отпечатка и успешная подготовка не доказывают право распространения или завершённость игрового контента.
