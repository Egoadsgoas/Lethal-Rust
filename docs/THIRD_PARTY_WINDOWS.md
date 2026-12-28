# Third-party Windows dependency audit

**Scope:** source-only review documentation for `x86_64-pc-windows-gnu`. No dependency source, binaries, assets, fonts, media, SDKs or .NET runtime were bundled. This is a dependency-license audit, not a public redistribution certificate. See [BUILDING.md](../BUILDING.md) for the separate clean-source compilation result.

## Resolved Cargo graphs

Offline locked metadata and dependency-edge inspection (normal + build, no dev edge) used the actual manifests below. No executable build or link inspection was performed.

- Renderer: `renderer/Cargo.toml`, features `live-client,factory-postgen`. Metadata has 172 nodes, normal/build tree has 170 package versions including project crates. 144 exact registry crate versions are selected: 126 reachable through a target-normal route, 18 host/build-only. 164 other external versions in its lockfile are not included in this graph. Filtered metadata still has 2 extra registry entries not in the normal/build tree; their texts were not copied.
- Launcher: `launcher/Cargo.toml`, no optional feature selection. 11 exact registry crate versions; all are also in the renderer's selected list. Launcher has 6 target-normal and 5 host/proc-macro candidate dependency versions. The actual manifest directly pins serde 1.0.230 (derive) and serde_json 1.0.157.
- Total union: **144** exact external crate versions from the two graphs. Each downloaded registry archive available locally matched the SHA-256 in the selected Cargo.lock. Its archived Cargo.toml package name/version and license/license-file fields matched offline Cargo metadata.
- Renderer lock SHA-256: `1c045b911dd55db799229632bd08f1c02ee27f846dab7f282021bc8917cbb81b`.
- Launcher lock SHA-256: `e25225f14903c9590f373ab1f4f17bd79fcad0f6dd8bde216b1aaafd465fcb96`.

Commands:

```text
cargo metadata --manifest-path renderer/Cargo.toml --offline --locked --format-version 1 --filter-platform x86_64-pc-windows-gnu --features live-client,factory-postgen
cargo tree --manifest-path renderer/Cargo.toml --offline --locked --target x86_64-pc-windows-gnu --edges normal,build --features live-client,factory-postgen
cargo metadata --manifest-path launcher/Cargo.toml --offline --locked --format-version 1 --filter-platform x86_64-pc-windows-gnu
cargo tree --manifest-path launcher/Cargo.toml --offline --locked --target x86_64-pc-windows-gnu --edges normal,build
```

Target-normal reachability is only a likely linked-component candidate set; it does not establish whether a specific symbol, import library, proc-macro expansion or runtime DLL actually appears in a shipped binary. Host/build-only packages are separately labeled and included here for reproducible-build notice coverage. Optional `terminal-host`, separate tools, other operating systems/architectures, and dev-only dependency graphs are outside this audit.

## License evidence

- Recognizable full text covering an available declared license alternative: **143/144**. For the two observed AND expressions, both required kinds of standard license text are present (dpi: Apache-2.0 AND MIT; unicode-ident: MIT/Apache alternative AND Unicode-3.0).
- Per-file checksums and provenance are in [licenses/manifest.json](../licenses/manifest.json). Archive-supplied notice files (including nested notices and short pointers) are kept byte-identical. Where archival license texts were absent or merely relative paths, upstream licenses were recovered from exact repo commit IDs in the archived Cargo VCS metadata; their URLs are recorded alongside each file. Only explicit license/notice files were fetched, not source code or game resources. The hexf-parse crate declares CC0-1.0 in the exact locked manifest; Creative Commons' official CC0 1.0 standard legalcode text was retrieved and is separately labeled (no repository-specific copyright notice was fabricated).
- SPDX `OR` denotes alternatives, not an instruction to relicense anything. Some dual-licensed packages provide a full MIT text and a shorter Apache notice referring to the official license; these files were preserved as supplied. No license selection for redistribution is made on the user's behalf. Review any chosen alternative and mandatory notices before publishing.
- Verified full-text candidates do **not** substitute for review of upstream notices, patent terms, linked compiler/standard-library/runtime requirements or redistributor obligations. The public source snapshot intentionally omits copyrighted game material and compiled artifacts. Project MIT licensing applies only to independently authored contributions with adequate rights.

### Outstanding blocker(s)

- **nalgebra-macros 0.2.2**: Host/build-only procedural macro; not asserted to be a shipped target runtime crate and absent from the launcher graph. Locked archive contains only `../LICENSE` pointer and no archived VCS commit. Its crates.io publication timestamp and checksum were independently verified. Whole-package Git blob hash comparisons found only 1/6 matching files at the latest repository commit before publication (48c8f6a5053fac48e305f5e5e0004a332811d092), 0/6 at v0.32.5, 1/6 at v0.33.1 and 1/6 at v0.33.2. No matching exact macros version tag was identified. Although the root LICENSE blob is identical in those examined trees, no exact package provenance was established; a license from an unrelated release was not substituted.

A public executable must not be presented as redistribution-ready until the missing exact package-specific license evidence is resolved and an actual binary/component audit confirms all needed license/notices. Audit the selected Rust toolchain/MinGW and any redistributed system runtime separately; Windows system DLL calls (including advapi32 and bcrypt) do not by themselves mean those DLLs are bundled. Do not copy the Microsoft .NET runtime, Unity, Steam components, game assets, fonts, audio, extracted graphics, proprietary binaries or third-party SDK payloads into a public package without an independent rights and distribution review.

## Dependency inventory

| Crate | Version | Declared license (exact) | Renderer role | Launcher role | Text evidence |
|---|---|---|---|---|---|
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/adler2-2.0.1/) |
| allocator-api2 | 0.2.22 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/allocator-api2-0.2.22/) |
| approx | 0.5.1 | Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/approx-0.5.1/) |
| arrayvec | 0.7.9 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/arrayvec-0.7.9/) |
| ash | 0.38.0+1.3.281 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/ash-0.38.0+1.3.281/) |
| autocfg | 1.5.2 | Apache-2.0 OR MIT | host/build | — | [verified text(s)](../licenses/crates/autocfg-1.5.2/) |
| bit-set | 0.8.0 | Apache-2.0 OR MIT | target-normal | — | [verified text(s)](../licenses/crates/bit-set-0.8.0/) |
| bit-vec | 0.7.0 | MIT/Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/bit-vec-0.7.0/) |
| bit-vec | 0.8.0 | Apache-2.0 OR MIT | target-normal | — | [verified text(s)](../licenses/crates/bit-vec-0.8.0/) |
| bitflags | 2.13.2 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/bitflags-2.13.2/) |
| bytemuck | 1.25.2 | Zlib OR Apache-2.0 OR MIT | target-normal | — | [verified text(s)](../licenses/crates/bytemuck-1.25.2/) |
| bytemuck_derive | 1.12.1 | Zlib OR Apache-2.0 OR MIT | host/build | — | [verified text(s)](../licenses/crates/bytemuck_derive-1.12.1/) |
| byteorder | 1.5.1 | Unlicense OR MIT | target-normal | — | [verified text(s)](../licenses/crates/byteorder-1.5.1/) |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/cfg-if-1.0.5/) |
| cfg_aliases | 0.2.2 | MIT | host/build | — | [verified text(s)](../licenses/crates/cfg_aliases-0.2.2/) |
| codespan-reporting | 0.12.0 | Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/codespan-reporting-0.12.0/) |
| core_maths | 0.1.1 | MIT | target-normal | — | [verified text(s)](../licenses/crates/core_maths-0.1.1/) |
| cpal | 0.16.0 | Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/cpal-0.16.0/) |
| crc32fast | 1.5.6 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/crc32fast-1.5.6/) |
| crossbeam | 0.8.5 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/crossbeam-0.8.5/) |
| crossbeam-channel | 0.5.17 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/crossbeam-channel-0.5.17/) |
| crossbeam-deque | 0.8.8 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/crossbeam-deque-0.8.8/) |
| crossbeam-epoch | 0.9.21 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/crossbeam-epoch-0.9.21/) |
| crossbeam-queue | 0.3.14 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/crossbeam-queue-0.3.14/) |
| crossbeam-utils | 0.8.23 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/crossbeam-utils-0.8.23/) |
| cursor-icon | 1.2.0 | MIT OR Apache-2.0 OR Zlib | target-normal | — | [verified text(s)](../licenses/crates/cursor-icon-1.2.0/) |
| dasp_sample | 0.11.0 | MIT OR Apache-2.0 | target-normal | — | [verified text(s); pinned upstream](../licenses/crates/dasp_sample-0.11.0/) |
| document-features | 0.2.12 | MIT OR Apache-2.0 | host/build | — | [verified text(s)](../licenses/crates/document-features-0.2.12/) |
| downcast-rs | 1.2.1 | MIT/Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/downcast-rs-1.2.1/) |
| dpi | 0.1.2 | Apache-2.0 AND MIT | target-normal | — | [verified text(s)](../licenses/crates/dpi-0.1.2/) |
| either | 1.19.0 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/either-1.19.0/) |
| ena | 0.14.4 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/ena-0.14.4/) |
| equivalent | 1.0.3 | Apache-2.0 OR MIT | target-normal | — | [verified text(s)](../licenses/crates/equivalent-1.0.3/) |
| fdeflate | 0.3.7 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/fdeflate-0.3.7/) |
| flate2 | 1.1.11 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/flate2-1.1.11/) |
| foldhash | 0.1.5 | Zlib | target-normal | — | [verified text(s)](../licenses/crates/foldhash-0.1.5/) |
| foldhash | 0.2.0 | Zlib | target-normal | — | [verified text(s)](../licenses/crates/foldhash-0.2.0/) |
| fontdue | 0.9.5 | MIT OR Apache-2.0 OR Zlib | target-normal | — | [verified text(s)](../licenses/crates/fontdue-0.9.5/) |
| glam | 0.30.10 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/glam-0.30.10/) |
| gpu-alloc | 0.6.2 | MIT OR Apache-2.0 | target-normal | — | [verified text(s); pinned upstream](../licenses/crates/gpu-alloc-0.6.2/) |
| gpu-alloc-types | 0.3.1 | MIT OR Apache-2.0 | target-normal | — | [verified text(s); pinned upstream](../licenses/crates/gpu-alloc-types-0.3.1/) |
| gpu-allocator | 0.27.0 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/gpu-allocator-0.27.0/) |
| gpu-descriptor | 0.3.2 | MIT OR Apache-2.0 | target-normal | — | [verified text(s); pinned upstream](../licenses/crates/gpu-descriptor-0.3.2/) |
| gpu-descriptor-types | 0.2.0 | MIT OR Apache-2.0 | target-normal | — | [verified text(s); pinned upstream](../licenses/crates/gpu-descriptor-types-0.2.0/) |
| half | 2.7.1 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/half-2.7.1/) |
| hash32 | 0.3.1 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/hash32-0.3.1/) |
| hashbrown | 0.15.5 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/hashbrown-0.15.5/) |
| hashbrown | 0.16.1 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/hashbrown-0.16.1/) |
| hashbrown | 0.17.2 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/hashbrown-0.17.2/) |
| heapless | 0.8.0 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/heapless-0.8.0/) |
| hexf-parse | 0.2.1 | CC0-1.0 | target-normal | — | [verified text(s); official standard](../licenses/crates/hexf-parse-0.2.1/) |
| indexmap | 2.15.0 | Apache-2.0 OR MIT | target-normal | — | [verified text(s)](../licenses/crates/indexmap-2.15.0/) |
| itoa | 1.0.19 | MIT OR Apache-2.0 | target-normal | target-normal | [verified text(s)](../licenses/crates/itoa-1.0.19/) |
| libloading | 0.8.9 | ISC | target-normal | — | [verified text(s)](../licenses/crates/libloading-0.8.9/) |
| libm | 0.2.16 | MIT | target-normal | — | [verified text(s)](../licenses/crates/libm-0.2.16/) |
| litrs | 1.1.0 | MIT OR Apache-2.0 | host/build | — | [verified text(s)](../licenses/crates/litrs-1.1.0/) |
| lock_api | 0.4.14 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/lock_api-0.4.14/) |
| log | 0.4.35 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/log-0.4.35/) |
| matrixmultiply | 0.3.11 | MIT/Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/matrixmultiply-0.3.11/) |
| memchr | 2.8.4 | Unlicense OR MIT | target-normal | target-normal | [verified text(s)](../licenses/crates/memchr-2.8.4/) |
| miniz_oxide | 0.8.9 | MIT OR Zlib OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/miniz_oxide-0.8.9/) |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/miniz_oxide-0.9.1/) |
| naga | 26.0.0 | MIT OR Apache-2.0 | target-normal | — | [verified text(s); pinned upstream](../licenses/crates/naga-26.0.0/) |
| nalgebra | 0.33.3 | Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/nalgebra-0.33.3/) |
| nalgebra-macros | 0.2.2 | Apache-2.0 | host/build | — | [INCOMPLETE](../licenses/crates/nalgebra-macros-0.2.2/) |
| num-complex | 0.4.6 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/num-complex-0.4.6/) |
| num-derive | 0.4.2 | MIT OR Apache-2.0 | host/build | — | [verified text(s)](../licenses/crates/num-derive-0.4.2/) |
| num-integer | 0.1.47 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/num-integer-0.1.47/) |
| num-rational | 0.4.2 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/num-rational-0.4.2/) |
| num-traits | 0.2.19 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/num-traits-0.2.19/) |
| once_cell | 1.21.4 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/once_cell-1.21.4/) |
| ordered-float | 4.6.0 | MIT | target-normal | — | [verified text(s)](../licenses/crates/ordered-float-4.6.0/) |
| ordered-float | 5.0.0 | MIT | target-normal | — | [verified text(s)](../licenses/crates/ordered-float-5.0.0/) |
| parking_lot | 0.12.5 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/parking_lot-0.12.5/) |
| parking_lot_core | 0.9.12 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/parking_lot_core-0.9.12/) |
| parry3d | 0.17.6 | Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/parry3d-0.17.6/) |
| paste | 1.0.15 | MIT OR Apache-2.0 | host/build | — | [verified text(s)](../licenses/crates/paste-1.0.15/) |
| pin-project-lite | 0.2.19 | Apache-2.0 OR MIT | target-normal | — | [verified text(s)](../licenses/crates/pin-project-lite-0.2.19/) |
| png | 0.18.1 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/png-0.18.1/) |
| pollster | 0.4.0 | Apache-2.0/MIT | target-normal | — | [verified text(s)](../licenses/crates/pollster-0.4.0/) |
| presser | 0.3.1 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/presser-0.3.1/) |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 | host/build | host/build | [verified text(s)](../licenses/crates/proc-macro2-1.0.107/) |
| profiling | 1.0.18 | MIT OR Apache-2.0 | target-normal | — | [verified text(s); pinned upstream](../licenses/crates/profiling-1.0.18/) |
| quote | 1.0.47 | MIT OR Apache-2.0 | host/build | host/build | [verified text(s)](../licenses/crates/quote-1.0.47/) |
| range-alloc | 0.1.5 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/range-alloc-0.1.5/) |
| rapier3d | 0.22.0 | Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/rapier3d-0.22.0/) |
| raw-window-handle | 0.6.2 | MIT OR Apache-2.0 OR Zlib | target-normal | — | [verified text(s)](../licenses/crates/raw-window-handle-0.6.2/) |
| rawpointer | 0.2.1 | MIT/Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/rawpointer-0.2.1/) |
| renderdoc-sys | 1.1.0 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/renderdoc-sys-1.1.0/) |
| robust | 1.2.0 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/robust-1.2.0/) |
| rstar | 0.12.2 | MIT OR Apache-2.0 | target-normal | — | [verified text(s); pinned upstream](../licenses/crates/rstar-0.12.2/) |
| rustc-hash | 1.1.0 | Apache-2.0/MIT | target-normal | — | [verified text(s)](../licenses/crates/rustc-hash-1.1.0/) |
| rustc-hash | 2.1.5 | Apache-2.0 OR MIT | target-normal | — | [verified text(s)](../licenses/crates/rustc-hash-2.1.5/) |
| safe_arch | 0.7.4 | Zlib OR Apache-2.0 OR MIT | target-normal | — | [verified text(s)](../licenses/crates/safe_arch-0.7.4/) |
| scopeguard | 1.2.0 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/scopeguard-1.2.0/) |
| serde | 1.0.230 | MIT OR Apache-2.0 | target-normal | target-normal | [verified text(s)](../licenses/crates/serde-1.0.230/) |
| serde_core | 1.0.230 | MIT OR Apache-2.0 | target-normal | target-normal | [verified text(s)](../licenses/crates/serde_core-1.0.230/) |
| serde_derive | 1.0.230 | MIT OR Apache-2.0 | host/build | host/build | [verified text(s)](../licenses/crates/serde_derive-1.0.230/) |
| serde_json | 1.0.157 | MIT OR Apache-2.0 | target-normal | target-normal | [verified text(s)](../licenses/crates/serde_json-1.0.157/) |
| simba | 0.9.1 | Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/simba-0.9.1/) |
| simd-adler32 | 0.3.10 | MIT | target-normal | — | [verified text(s)](../licenses/crates/simd-adler32-0.3.10/) |
| slab | 0.4.12 | MIT | target-normal | — | [verified text(s)](../licenses/crates/slab-0.4.12/) |
| smallvec | 1.16.7 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/smallvec-1.16.7/) |
| smol_str | 0.2.2 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/smol_str-0.2.2/) |
| spade | 2.15.1 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/spade-2.15.1/) |
| spirv | 0.3.0+sdk-1.3.268.0 | Apache-2.0 | target-normal | — | [verified text(s); pinned upstream](../licenses/crates/spirv-0.3.0+sdk-1.3.268.0/) |
| stable_deref_trait | 1.2.1 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/stable_deref_trait-1.2.1/) |
| static_assertions | 1.1.0 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/static_assertions-1.1.0/) |
| syn | 2.0.119 | MIT OR Apache-2.0 | host/build | — | [verified text(s)](../licenses/crates/syn-2.0.119/) |
| syn | 3.0.10 | MIT OR Apache-2.0 | host/build | host/build | [verified text(s)](../licenses/crates/syn-3.0.10/) |
| thiserror | 1.0.69 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/thiserror-1.0.69/) |
| thiserror | 2.0.21 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/thiserror-2.0.21/) |
| thiserror-impl | 1.0.69 | MIT OR Apache-2.0 | host/build | — | [verified text(s)](../licenses/crates/thiserror-impl-1.0.69/) |
| thiserror-impl | 2.0.21 | MIT OR Apache-2.0 | host/build | — | [verified text(s)](../licenses/crates/thiserror-impl-2.0.21/) |
| tracing | 0.1.45 | MIT | target-normal | — | [verified text(s)](../licenses/crates/tracing-0.1.45/) |
| tracing-core | 0.1.37 | MIT | target-normal | — | [verified text(s)](../licenses/crates/tracing-core-0.1.37/) |
| ttf-parser | 0.25.1 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/ttf-parser-0.25.1/) |
| typenum | 1.20.1 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/typenum-1.20.1/) |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | host/build, target-normal | host/build | [verified text(s)](../licenses/crates/unicode-ident-1.0.27/) |
| unicode-segmentation | 1.14.0 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/unicode-segmentation-1.14.0/) |
| unicode-width | 0.2.3 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/unicode-width-0.2.3/) |
| wgpu | 26.0.1 | MIT OR Apache-2.0 | target-normal | — | [verified text(s); pinned upstream](../licenses/crates/wgpu-26.0.1/) |
| wgpu-core | 26.0.1 | MIT OR Apache-2.0 | target-normal | — | [verified text(s); pinned upstream](../licenses/crates/wgpu-core-26.0.1/) |
| wgpu-core-deps-windows-linux-android | 26.0.0 | MIT OR Apache-2.0 | target-normal | — | [verified text(s); pinned upstream](../licenses/crates/wgpu-core-deps-windows-linux-android-26.0.0/) |
| wgpu-hal | 26.0.6 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/wgpu-hal-26.0.6/) |
| wgpu-types | 26.0.0 | MIT OR Apache-2.0 | target-normal | — | [verified text(s); pinned upstream](../licenses/crates/wgpu-types-26.0.0/) |
| wide | 0.7.33 | Zlib OR Apache-2.0 OR MIT | target-normal | — | [verified text(s)](../licenses/crates/wide-0.7.33/) |
| windows | 0.54.0 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/windows-0.54.0/) |
| windows | 0.58.0 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/windows-0.58.0/) |
| windows-core | 0.54.0 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/windows-core-0.54.0/) |
| windows-core | 0.58.0 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/windows-core-0.58.0/) |
| windows-implement | 0.58.0 | MIT OR Apache-2.0 | host/build | — | [verified text(s)](../licenses/crates/windows-implement-0.58.0/) |
| windows-interface | 0.58.0 | MIT OR Apache-2.0 | host/build | — | [verified text(s)](../licenses/crates/windows-interface-0.58.0/) |
| windows-link | 0.2.1 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/windows-link-0.2.1/) |
| windows-result | 0.1.2 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/windows-result-0.1.2/) |
| windows-result | 0.2.0 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/windows-result-0.2.0/) |
| windows-strings | 0.1.0 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/windows-strings-0.1.0/) |
| windows-sys | 0.52.0 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/windows-sys-0.52.0/) |
| windows-targets | 0.52.6 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/windows-targets-0.52.6/) |
| windows_x86_64_gnu | 0.52.6 | MIT OR Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/windows_x86_64_gnu-0.52.6/) |
| winit | 0.30.13 | Apache-2.0 | target-normal | — | [verified text(s)](../licenses/crates/winit-0.30.13/) |
| zerocopy | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT | target-normal | — | [verified text(s)](../licenses/crates/zerocopy-0.8.66/) |
| zerocopy-derive | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT | host/build | — | [verified text(s)](../licenses/crates/zerocopy-derive-0.8.66/) |
| zmij | 1.0.23 | MIT | target-normal | target-normal | [verified text(s)](../licenses/crates/zmij-1.0.23/) |
