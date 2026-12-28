# Building and local verification

[English README](README.md) · [Русский README](README.ru.md) · [Launcher guide](launcher/README.md)

## 1. Windows x64, native client (default)

The clean source-only Windows release compilation was checked using `x86_64-pc-windows-gnu`, wgpu 26.0.1 and Rapier3D 0.22. It needs a compatible Windows GNU Rust/linker toolchain, GPU drivers supporting a selected wgpu backend, and the locked Cargo packages already in the local cache for offline builds. Provision these tools yourself; this repo includes no compiler, MinGW SDK or bundled runtime.

Run from the repository root in PowerShell. Use absolute build and runtime paths outside this repository. Do not mix the Cargo cache with your game installation, local export, or saves.

```powershell
$target = "x86_64-pc-windows-gnu"
$build = "<absolute private build-cache directory>"

cargo build --manifest-path renderer/Cargo.toml --release --offline --locked --target $target --target-dir $build --features live-client,factory-postgen --bin lre_ship_client
cargo test --manifest-path launcher/Cargo.toml --release --offline --locked --target $target --target-dir $build
cargo build --manifest-path launcher/Cargo.toml --release --offline --locked --target $target --target-dir $build

$client = Join-Path $build "$target/release/lre_ship_client.exe"
$launcher = Join-Path $build "$target/release/lethal-rust-launcher.exe"
```

These commands assume your selected Cargo toolchain can target Windows GNU. If Cargo reports missing locked packages in offline mode, populate the authorized dependency cache separately rather than silently changing the lockfile. The launcher may be named `launcher.exe` when copied into a reviewed test artifact directory.

### Verified development artifacts

These are exact measurements of the local review artifacts, not downloads, a claim of bitwise reproducibility on every toolchain, or permission to redistribute:

| Artifact | Exact bytes | SHA-256 |
|---|---:|---|
| `lre_ship_client.exe` (native no-CoreCLR) | 33,227,280 | `921d1fc293792994f38f63835a7d461acdc74cec22d255352c43c53318d709ec` |
| `launcher.exe` | 1,316,352 | `80371efb677baf1c62b683fa0ed412021344c8ae4923bbb73d286944286be6b9` |

No executable is shipped in this repository. A locally compiled binary can legitimately have a different hash; use the independently verified hash for the build you intend to launch.

## 2. Local authorized runtime data

The earlier code-only snapshot's original compile-time resource dependencies were replaced or gated. The default Rust client now compiles without original shader bytecode, original canvas data, Jeb media/model blobs, weather dumps, protected audio or bundled .NET output. The public renderer has an independently authored tone/post-processing fallback instead of the withheld original shader translation. It must not be described as original shader parity.

A successful compilation is not enough to play. Use a matching existing export that you own or are authorised to use locally, with the exact source-profile and per-file manifest required by the launcher. No automatic original-game exporter is provided. The launcher performs a read-only installation check, copies only allowed non-audio data into a private cache, verifies a trusted client hash and starts it using an explicit cache root. It does not modify the installation, change Steam branches, emulate Steam identity or install .NET.

```powershell
$game = "<authorised installed game directory>"
$export = "<existing authorised matching local export>"
$cache = "<separate private cache directory>"
& $launcher doctor --game-root $game --json
& $launcher prepare --game-root $game --export-root $export --manifest (Join-Path $export "lre-local-export.json") --cache-root $cache --confirm-local
$clientSha = (Get-FileHash -LiteralPath $client -Algorithm SHA256).Hash
& $launcher play --game-root $game --client $client --client-sha256 $clientSha --cache-root $cache --lang en --preset medium --dry-run
```

When the dry run has been checked and the client is trusted, repeat the last command without `--dry-run`. For a third-party build, do not treat a hash computed from an unknown executable as an independent trust decision.

The actual admitted profile is `v81-local-fingerprint-874a3f9e68a6`; the tested Steam build 22825947 failed its fingerprint. Do not bypass this gate or assume all v81/hotfix installations match. In the verified real preparation, 3,942 non-audio files (788,598,642 bytes) passed. This is the runtime-data size of that private export, not the size of the source repository or a complete-ready game installer.

The launcher passed 10/10 tests. With the verified local prepared data and final matching client, the hidden native startup/menu RU/EN and resolution retest passed at its intended initial 960 × 540. Normal launch is 1280 × 720 before profile settings. On a **disposable private cache only**, maintainers can substitute the launcher's `--qa-hidden-menu` for `--dry-run` and omit `--preset`; the hidden test disables the audio device. Do not target a player's existing cache/saves. A menu smoke test is not a continuous game/monster/co-op test.

Original music, voice recordings and soundtrack extraction are deliberately absent. Optional, lawfully usable local user audio is documented in [launcher/README.md](launcher/README.md); audio isn't silently replaced with the protected original. Keep any media out of repository commits and exported manifests.

## 3. Optional first-party managed fixture (not general mod support)

CoreCLR is **not required** for the default build and the launcher does not enable it. The optional Rust feature `terminal-host` was checked with authored managed outputs:

- Windows x64 .NET SDK 10 for local compilation; the project explicitly targets `net10.0` and runtime **Microsoft.NETCore.App 10.0.16**, with roll-forward disabled.
- The runtime host resolves official system Program Files and this exact installed x64 runtime. Install the matching official runtime manually if available. The project does not download, provide or silently install it.
- `mod-bridge/managed/Entry.cs` and `Terminal.cs` are first-party trusted fixtures. The `Release` configuration produces `Lre.Original.TrustedFixture`; `Terminal` produces `Lre.Original.Terminal`.
- The Rust bridge pins the exact local DLL, runtimeconfig and deps files at build time using `LRE_TRUSTED_MANAGED_OUTPUT`. Runtime loads only the expected first-party directory adjacent to the native executable. This is not arbitrary DLL loading, a security sandbox, UnityEngine emulation, or BepInEx/Harmony compatibility.

Build the managed files into a separate private folder (assuming the local SDK/reference packs are installed; the empty feed prevents NuGet downloads):

```powershell
$project = "mod-bridge/managed/Lre.Original.TrustedFixture.csproj"
$pins = Join-Path $build "managed-pin"
$emptyFeed = Join-Path $build "empty-managed-feed"
$packages = Join-Path $build "managed-packages"
New-Item -ItemType Directory -Force $emptyFeed, $packages | Out-Null

foreach ($config in @("Release", "Terminal")) {
    $obj = Join-Path $build "managed-obj/$config"
    $out = Join-Path $pins "$config/net10.0"
    dotnet restore $project --source $emptyFeed --packages $packages "-p:Configuration=$config" "-p:BaseIntermediateOutputPath=$obj/"
    if ($LASTEXITCODE -ne 0) { throw "Managed restore failed" }
    dotnet build $project --configuration $config --no-restore --output $out "-p:BaseIntermediateOutputPath=$obj/"
    if ($LASTEXITCODE -ne 0) { throw "Managed build failed" }
}
$env:LRE_TRUSTED_MANAGED_OUTPUT = $pins
cargo check --release --offline --locked --manifest-path renderer/Cargo.toml --target $target --target-dir $build --features terminal-host --bin lre_ship_client
```

The optional cargo check passed in the reviewed local environment. This is compile verification, not a certification of live managed multiplayer or third-party mods.

### Run the isolated terminal fixture test (optional)

Compile the exact test executable with the locally built pins. Stage only those three first-party output files beside that test executable in its expected private `trusted-host/managed/bin/Terminal/net10.0` directory. Do not copy any Unity DLL or external plugin.

```powershell
$messages = cargo test --release --offline --locked --manifest-path mod-bridge/Cargo.toml --target $target --target-dir $build --features terminal-host --test terminal_host --no-run --message-format json
if ($LASTEXITCODE -ne 0) { throw "Native fixture compilation failed" }
$testExe = ($messages | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object { $_.reason -eq "compiler-artifact" -and $_.target.name -eq "terminal_host" -and $_.executable } | Select-Object -Last 1).executable
if (!$testExe) { throw "No terminal test executable found" }
$dest = Join-Path (Split-Path -Parent $testExe) "trusted-host/managed/bin/Terminal/net10.0"
New-Item -ItemType Directory -Force $dest | Out-Null
foreach ($ext in @(".dll", ".runtimeconfig.json", ".deps.json")) {
    $name = "Lre.Original.Terminal$ext"
    Copy-Item -LiteralPath (Join-Path $pins "Terminal/net10.0/$name") -Destination $dest
}
& $testExe --exact isolated_first_party_terminal --nocapture
```

This tests a first-party terminal ABI 4 in separate subprocesses, including disabled/dirty-environment rejection and bounded preview commands. It does not grant real shop credit or prove external mods.

The native ABI v1 observation/transaction adapter and `command_bus::COMMAND_API` are separate from that terminal ABI. To explore the optional hosted proof, build `mod-bridge` with `hosted-check` and binary `lre-original-mod-bridge-check`, stage only the pinned `Release/net10.0` first-party files beside it in `trusted-host/managed/bin/Release/net10.0`, and set `LRE_QA_FIXTURE_ROOT` to an isolated, authorised prepared local-data root. The binary recognizes `--hosted-proof`, `--live-snapshot-proof`, and `--live-command-proof`. Run these only in a dedicated clean environment with no inherited `DOTNET_*`, `CORECLR_*`, `COMPLUS_*` or `COR_*` loader/profiler overrides. The command bus is capability-scoped and tick-bound; it is not a general mod host. These optional live checks were not certified for this clean public candidate.

## 4. Verification and redistribution requirements

- The private development footage and full earned Factory/Gordion loop were verified on a separate local candidate with actual authorised resources, not reproduced in the clean public startup test.
- The independent source-only client compiles now, but exact user asset import coverage and all gameplay systems remain incomplete; do not make a release-quality claim.
- The [Windows dependency audit](docs/THIRD_PARTY_WINDOWS.md) provides 143/144 exact license evidence. `nalgebra-macros 0.2.2` remains unresolved (host/build-only). A separate binary, toolchain, media rights and redistribution audit is required prior to publishing any executable.
- Keep generated build products, runtime inputs, original game files, media, private reports and user data outside the repository. See [CONTRIBUTING.md](CONTRIBUTING.md).
