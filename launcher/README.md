# Lethal Rust launcher / локальный лаунчер

This standalone launcher is a **review-stage Windows x64 tool**, not a game distribution. It does not contain an original-game executable, game assets, music, voice, mods, runtime SDK, or an automated original-game exporter. It does not install Steam, impersonate another application, authenticate a Steam account, or certify legal entitlement. The compatibility fingerprint is only a comparison of exact local file names, byte lengths and SHA-256 hashes. The currently admitted local v81 fingerprint must not be presented as matching every Steam v81/hotfix installation.

## Build the standalone launcher

Use a Windows x64 Rust toolchain (the review build used `x86_64-pc-windows-gnu`) and the locked dependencies. **Set the target directory outside the public source repository.**

```powershell
cargo test --manifest-path launcher/Cargo.toml --release --locked --offline --target-dir "<private-build-cache>"
cargo build --manifest-path launcher/Cargo.toml --release --locked --offline --target-dir "<private-build-cache>"
```

The launcher uses Windows CryptoAPI Next Generation (CNG) SHA-256 and the ordinary Steam registry. It does not require Python or .NET to run.

## 1. Discover the installation without changing it / Проверка установленной игры

```powershell
launcher.exe doctor --json
launcher.exe doctor --game-root "<your authorised local installation>" --json
```

The doctor reads the Windows Steam registry and the ordinary `steamapps/libraryfolders.vdf` and `appmanifest_1966720.acf`. It validates the app id, installed state, install directory, and exact file fingerprints before preparing anything. A manually selected path is not a license attestation. Unknown game builds are rejected, even when their version labels appear similar. There is no request to switch Steam branches.

Return codes: `0` means exactly one compatible local source was found; `2` means missing, ambiguous or unsupported data. No installation, download, extraction, game process, or user-save write is performed by doctor.

## 2. Bring your own already-exported local data / Подготовка локальных данных

There is no complete audited automatic export pipeline in this release-preparation snapshot. A compatible source installation alone is not playable. Supply an export you already own or are authorised to use locally, with a matching manifest. No non-authorised resource is supplied by the launcher. It copies only explicitly listed allowlisted data files, hashes input and copied bytes, refuses paths outside the named export, executables/DLLs, archives, audio/voice, reparse points, unexpected files in immutable cache and a payload size of 4 GB or more.

Example manifest shape (replace placeholders with actual relative paths, lengths and SHA-256 checksums of the admitted local export; one valid file is **not** a game):

```json
{
  "schema": 1,
  "source_profile": "v81-local-fingerprint-874a3f9e68a6",
  "files": [
    { "path": "assets/ship-visible-interior-fixture/manifest.json", "bytes": 123, "sha256": "<64 hexadecimal characters>" }
  ]
}
```

```powershell
launcher.exe prepare --game-root "<your authorised local installation>" --export-root "<existing local export>" --manifest "<existing local export>\lre-local-export.json" --confirm-local
```

An explicit, separate `--cache-root "<private cache directory>"` may be supplied. The default is `%LOCALAPPDATA%\LethalRust\PrivateCache`. Preparation never writes the game directory, export directory or a source repository. A new cache must be empty, or contain the launcher's exact private ownership marker. Imported data goes in a subdirectory named by the source fingerprint. Writes are staged and atomically committed; a failed preparation may leave an incomplete `.import-*` directory for inspection, not a playable cache. A different export won't overwrite an already prepared cache or existing saves. `runtime-manifest.json` and `prepared.json` record the exact input hashes and counts.

Before play, required first-party client data and the entire immutable manifest must still verify. The client also checks its runtime requirements. A successful import does **not** assert all maps, enemies, features or media work.

## 3. Play with a verified first-party client / Запуск

```powershell
launcher.exe play --game-root "<your authorised local installation>" --client "<trusted build>\lre_ship_client.exe" --client-sha256 "<independently verified build SHA256>" --lang ru --preset medium --dry-run
```

`--dry-run` does not start a process or change settings. Without it, the launcher starts the exact user-selected, hash-verified Windows x64 client using separate native command arguments and an explicit private `--root`. Use a trusted build checksum obtained separately from the executable, not an arbitrary untrusted binary paired with its own hash. This launcher does not itself produce a verified public game-client binary.

Languages are `ru` and `en`. Without explicit selections, the native client keeps the existing system/profile choices. Graphics presets write the native version 2 profile (`user-settings/native-menu-v3.json`) only when explicitly selected: `low` (native preset Low: 75% render scale), `medium` (Balanced: 85%), `ultra` (Ultra: 150%). This is not a benchmark promise. Older/damaged profiles are not silently overwritten. The game's own Settings remain editable.

For maintainers using a **disposable prepared private cache only**, an explicit `play --qa-hidden-menu` performs the built-in hidden native menu smoke test (its intended initial test resolution is 960×540; normal launch remains 1280×720), with audio device disabled, no launcher preset/profile write and a 60-second timeout affecting only the launched test process. Omit `--preset`. The client may write isolated QA reports and temporary settings within that test cache; this is not normal play and should never target a player's existing data directory. No arbitrary client arguments are forwarded.

The launcher **does not enable the .NET bridge**. A future first-party portable bridge needs a separately verified Microsoft.NETCore.App **10.0.16 x64** runtime and pinned assemblies. Doctor checks for exact runtime filenames but does not certify their authenticity. If actually needed and absent, install the official matching Windows x64 .NET Runtime manually from [Microsoft's .NET 10 download page](https://dotnet.microsoft.com/en-us/download/dotnet/10.0), if that version is available. The launcher never installs anything.

## Optional user-supplied audio

Do not put original soundtracks, voices, audio archives or extracted copyrighted audio into a public package or the export manifest. The launcher never extracts or copies them. The runtime can accept a user-supplied, lawfully usable local track **placed manually** inside the private prepared cache's flat `user-media` folder, independently of the immutable data manifest. The user must have rights to use the chosen recording. For a supported custom menu track, its native optional configuration is:

- `user-media/events.json`: `{"schema":1,"output":true,"master":0.5}`
- `user-media/menu-music.json`: `{"schema":1,"licensed_by_user":true,"file":"menu.wav","sha256":"<lower-case 64 hex checksum>","volume":0.5}`
- `menu.wav`: explicitly provided stereo 48 kHz PCM16 WAV, at most 8 MiB.

No audio is automatically provided; missing local audio is not replaced with the protected original.

## Verification scope

The launcher has CPU-only tests for SHA-256, modern/legacy KeyValues parsing, quotes/escapes, corrupt application manifests, Windows path/stream/device aliases, corrupted private data, audio/file-type rejection, option validation and exact native preset values. A synthetic one-file JSON import exercises commit and rejection of changed or unlisted immutable files. The real Steam installation discovery is read-only. Source compatibility is not a demonstration of a complete runnable port, Steam multiplayer, third-party DLL compatibility or redistributable game assets.
