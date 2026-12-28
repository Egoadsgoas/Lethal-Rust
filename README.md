# Lethal Rust

[English](README.md) · [Русский](README.ru.md)

**`Windows x64`** · **`Development preview`** · **`MIT — independently authored code only`**

<p align="center">
  <a href="docs/media/Lethal-Rust-Public-Showcase.mp4">
    <img src="docs/media/main-menu.jpg" alt="LETHAL RUST | Main menu" width="900">
  </a>
</p>

<h1 align="center"><a href="https://github.com/Egoadsgoas/Lethal-Rust/releases/tag/v0.1.0-alpha.1">⬇ DOWNLOAD GAME CLIENT AND LAUNCHER — WINDOWS ALPHA</a></h1>

<p align="center"><strong>Windows x64 development preview. Compatible installed game AND a separately authorized prepared resource export are required; original game files are not included.</strong><br><a href="https://github.com/Egoadsgoas/Lethal-Rust/archive/refs/heads/main.zip">Source ZIP</a> • <a href="BUILDING.md">Build guide</a> • <a href="launcher/windows-alpha/README.md">Bilingual launcher / folder selection</a></p>

> **A note from the maintainer:** I have become exhausted working on this project and am opening the source so the community can continue and improve the port. Thank you to everyone who decides to help.

An experimental native Rust client and migration framework for a cooperative industrial-horror game. The work continues an existing port: a native rendering and simulation foundation, a local-data launcher and a small, deliberately scoped compatibility bridge. It is not an official release of the original game, a finished content-complete port, or a Unity runtime replacement.

The repository contains independently authored source, dependency notices and sixteen explicitly selected rendered demonstration media files. **It does not distribute the original game, its copyrighted assets, music, voice recordings, extracted shaders, executable, DLLs, mods, or user saves.** Use only materials you own or are authorised to use. The project is AI-assisted; we do not claim exclusively human authorship.

## Development showcase

[![Watch the actual native gameplay showcase](docs/media/ship-interior.jpg)](docs/media/Lethal-Rust-Public-Showcase.mp4)

[**Watch / download the demonstration (MP4)**](docs/media/Lethal-Rust-Public-Showcase.mp4) · 1:42.47 · 1920 × 1080 · 60 FPS · 52.4 MB

Actual footage edited from two private native sessions with authorised local materials. The public edit uses an **original score and 19 independently created procedural UI sounds**, not the original game's soundtrack or extracted effects. This is a development demonstration, not proof that every feature works in the clean public-source build.

### Gameplay in motion

Short loops of the actual development trailer, not staged renders.

| Menu and localization | Ship interior and movement |
| :---: | :---: |
| [![Menu and localization](docs/media/menu-settings.gif)](docs/media/menu-settings.gif) | [![Ship interior and movement](docs/media/ship-interior-motion.gif)](docs/media/ship-interior-motion.gif) |

| Physical terminal — shop and controls | Native ship landing |
| :---: | :---: |
| [![Physical terminal — shop and controls](docs/media/physical-terminal-motion.gif)](docs/media/physical-terminal-motion.gif) | [![Native ship landing](docs/media/ship-landing-motion.gif)](docs/media/ship-landing-motion.gif) |

| Live accelerated dropship | Player movement and equipped item |
| :---: | :---: |
| [![Live accelerated dropship](docs/media/dropship-delivery.gif)](docs/media/dropship-delivery.gif) | [![Player movement and equipped item](docs/media/player-inventory-motion.gif)](docs/media/player-inventory-motion.gif) |

| Factory scrap in the verified run | Company counter and actual sale |
| :---: | :---: |
| [![Factory scrap in the verified run](docs/media/factory-scrap-motion.gif)](docs/media/factory-scrap-motion.gif) | [![Company counter and actual sale](docs/media/company-sale-motion.gif)](docs/media/company-sale-motion.gif) |

### Real gameplay screenshots

| English Settings | Physical terminal |
| :---: | :---: |
| [![English settings on the actual client](docs/media/settings-en.jpg)](docs/media/settings-en.jpg) | [![Physical terminal on the ship](docs/media/physical-terminal.jpg)](docs/media/physical-terminal.jpg) |
| High graphics preset and 1920 × 1080 controls | Actual terminal interaction, first-party bridge prototype |

| Delivered flashlight | Company sale |
| :---: | :---: |
| [![Delivered flashlight equipped on Experimentation](docs/media/delivered-flashlight.jpg)](docs/media/delivered-flashlight.jpg) | [![Company counter during the physical sale hook](docs/media/company-sale-hook.jpg)](docs/media/company-sale-hook.jpg) |
| A real acquired item outdoors | The earned Apparatus at the Company counter |

The footage shows RU/EN menus, Balanced rendering at 85% scene scale, physical terminal purchase of two flashlights (30 credits remaining), kilogram-based HUD, landing and the accelerated three-second dropship flight phase. A second continuous run carries an actual Apparatus through Factory, returns to orbit, sells it on Gordion for 42 credits (60 → 102), and returns to a saved orbit. No near-item checkpoint was used in that run.

[Media provenance, timestamps and verification](docs/media/SHOWCASE.md). The visible frames are rendered gameplay, not redistributable game asset files. The project MIT source-code grant does not license the underlying third-party game or automatically grant rights to the demonstration media.

## What's verified — and what isn't

| Area | Evidence and scope |
|---|---|
| Clean Windows x64 source | Release compilation with `live-client,factory-postgen`, without CoreCLR. Local launcher: 10/10 tests. One exact compatible local export (3,942 non-audio files, 788,598,642 bytes) passed preparation and a hidden native menu/resolution test in RU/EN. |
| Private native gameplay | One continuous Factory seed 139 → real pickup → ship → orbit → Gordion sale/save path. A separate local process verified the saved result. Cargo save schema 4 has a tested 256-item bound. Three item types have live private evidence: standard flashlight, Pro-flashlight, Apparatus. |
| Worlds | Experimentation, March, Assurance, Offense, Vow and Adamance plus Gordion were reached in private development builds. This is not a claim that every location or seed works in the current public build. |
| Rendering | Native wgpu lighting, shadows, graphics settings, resolution controls and optional retro-style presentation. Public-source post-processing uses an independently authored fallback, not the original game's grading shaders. No universal FPS or GPU promise. |
| Networking and mods | Local TCP order/credit replication prototype, first-party CoreCLR fixture and command-bus checks. Not full shared-world multiplayer, Steam invites, or existing Unity/BepInEx DLL compatibility. |
| Still incomplete | General live enemy AI/spawns, remaining maps and loot, full weather/wardrobe/bodycam, network missions and arbitrary third-party mods. Catalogue entries, previews and isolated tests are not equivalent to gameplay. |

The default public-source client does not require .NET. It contains no automatically supplied original soundtrack. Private, lawfully usable local data is required to attempt gameplay; a compatible installed game alone is insufficient.

## Build and run locally

1. Read [BUILDING.md](BUILDING.md) for the Windows GNU toolchain instructions, locked offline build commands and optional trusted managed fixture.
2. Use the [launcher instructions](launcher/README.md) to discover your authorised local installation, prepare an existing matching export and start a trusted client. No automatic original-game exporter is provided.
3. Keep the build cache, source-data export, runtime cache, saves and optional user media outside this repository.

Example invocation after building:

```powershell
$launcher = "<absolute path to your built launcher.exe>"
$client = "<absolute path to your built lre_ship_client.exe>"
$game = "<authorised installed game directory>"
$export = "<existing authorised matching local export>"
$cache = "<separate private cache directory>"
$clientSha = (Get-FileHash -LiteralPath $client -Algorithm SHA256).Hash

& $launcher doctor --game-root $game --json
& $launcher prepare --game-root $game --export-root $export --manifest (Join-Path $export "lre-local-export.json") --cache-root $cache --confirm-local
& $launcher play --game-root $game --client $client --client-sha256 $clientSha --cache-root $cache --lang en --preset medium --dry-run
# After checking the dry run, repeat the last command without --dry-run.
```

The example hashes a client that **you built and trust**, not an arbitrary downloaded executable. For another person's build, verify the expected checksum through an independent trusted channel first.

The currently admitted source profile is `v81-local-fingerprint-874a3f9e68a6`. The tested Steam build 22825947 did **not** match. Doctor rejects missing, ambiguous or different fingerprints; it does not change installed files, download game data, switch branches, bypass ownership checks or install .NET.

## Controls

| Input | Action (where the feature is present) |
|---|---|
| WASD / mouse | Move / look |
| Shift / Ctrl / Space | Sprint / crouch / jump |
| E (or F) | Interact; hold for physical levers and doors when prompted |
| G / LMB | Drop / contextual equipped-item use or counter placement |
| RMB | Scanner |
| 1–4 / wheel | Select a normal inventory slot |
| Tab | Toggle the utility flashlight slot |
| Esc | Exit terminal or open/close game menu |

Terminal interaction uses its physical screen. Type commands such as `store`, `buy flashlight 2`, `confirm`, `moons` or `route company`; use the displayed prompts. Menus are available in Russian and English. Exact available interactions depend on the loaded scene and admitted data.

## Architecture

- **Rendering:** `renderer/` — wgpu 26.0.1, Vulkan/DX12, native scene/HUD/terminal rendering and independent post-processing.
- **Physics and movement:** `physics/`, `movement/`, `ship-walk/` — Rapier3D 0.22, physical controller, item ownership and world interactions.
- **Mission and content lifecycle:** `dungeon-port/`, `factory-scrap-handoff/`, `scrap-port/`, `mission-session/`, `company-sale/`, `progress-save/` — scoped generation, item/round economy and Rust saves.
- **Local launcher:** `launcher/` — read-only compatibility doctor, manifest-checked private cache preparation and explicit hash-verified launch.
- **Compatibility experiments:** `mod-bridge/` — trusted first-party C# fixture, native ABI v1 observation/transaction and tick-bound command bus, separate terminal ABI 4. Optional CoreCLR 10.0.16 x64. No arbitrary plugin execution support or sandbox claim.
- **Replication and audio:** `replication/`, `audio-port/` — local networking and user-supplied media foundations.

See [CONTRIBUTING.md](CONTRIBUTING.md) for changes, tests and rights-safe fixture guidance.

## License and dependencies

[MIT](LICENSE) applies only to independently authored contributions for which the contributors have licensing rights. It does not extend to the underlying original game, protected or derived materials, trademarks, or third-party dependencies. Read [NOTICE](NOTICE), [third-party notices](THIRD_PARTY_NOTICES.md) and the [Windows dependency audit](docs/THIRD_PARTY_WINDOWS.md).

The selected Windows client/launcher dependency audit has exact license evidence for 143 of 144 registry crate versions; `nalgebra-macros 0.2.2` remains unresolved (host/build-only). Build verification is not a certification that an executable may be publicly redistributed. This remains a development preview with no published package.
