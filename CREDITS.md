# Credits

AMER is built on top of the work of upstream developers and community contributors. Full credit goes to the projects and authors below.

## Upstream

- **[larpcity/larp](https://github.com/larpcity/larp)** (GNU GPL v3.0)
  Core runtime, DirectX 12 backend, and shader translator. Original commit authorship is preserved in Git history.

## Community Projects

- **[skuza-oss/vodka](https://github.com/skuza-oss/vodka)** (GNU GPL v3.0) — Runtime optimizations, shader fixes, and launcher UX inspiration; amertune ports its first-person field of view (`apps/larp/src/first_person_fov.rs`).
- **[flirsys/larp-fox](https://github.com/flirsys/larp-fox)** (GNU GPL v3.0) — Shader optimizations.
- **[CheatoOfficial/pascalvodka](https://github.com/CheatoOfficial/pascalvodka)**, **[cicicitroen/pascal-gtx10](https://github.com/cicicitroen/pascal-gtx10)**, **[DanShag/deVIant](https://github.com/DanShag/deVIant)**, **[paulotoddy234-coder/larp-pascal-gtx1050ti](https://github.com/paulotoddy234-coder/larp-pascal-gtx1050ti)**, and **[cgz12345/larp-nomesh-patch](https://github.com/cgz12345/larp-nomesh-patch)** (GNU GPL v3.0) — No-RT and legacy GTX GPU compatibility work (including contributors `beloooo` and `avatarmanz`).
- **meshemu** — Mesh-shader compatibility layer by **JamieTheAnything** and **JimmyMcThiccus** (GNU GPL v3.0), bundling Microsoft DirectX Shader Compiler (`dxcompiler.dll`, LLVM/MIT/Microsoft licenses included alongside the binary).

## amertune

amertune is a project of its own, born from [AMER](https://github.com/MorizBrasco/amer), by **41437** and **Claude** ([41437y/amertune](https://github.com/41437y/amertune)), GNU GPL v3.0 or later. It adds first-person aiming, fields of view and camera cycling, the F12 counter, per-CPU builds and Amertune Launcher (`launcher-tune/`), and ports:

- **[nogueiraaaabb/aura](https://github.com/nogueiraaaabb/aura)** (GNU GPL v3.0 or later) — dynamic object detail distance (`LARP_DYN_LOD`), console instruction patching for CPUs without SSE4a / MONITORX / CLZERO (`crates/larp-loader/src/console_insn.rs`), and frame thread priority.
- **[rdtg/native-settings](https://git.gtahub.st/rdtg/native-settings)** 0.2.1 (GNU GPL v3.0), after LARP and [fxceless/bbc-mods](https://github.com/fxceless/bbc-mods) — the F10 menu's tabs in the game's own Settings screen: its widgets and hooks (`crates/larp-hle/src/native_settings/`).
- **[MorizBrasco/amer](https://github.com/MorizBrasco/amer)** 6.0.0 (GNU GPL v3.0 or later) — the shader translator, taken whole (`crates/larp-shader/`, its `NOTICE` kept as is); the texture and mip lock fast paths (`mips.rs`, `texevents.rs`), the driver cache trimmed only under memory pressure (`drivercache.rs`), the 8 ms pipeline wait budget with no pipeline built on the draw thread (`LARP_PIPELINE_WAIT_MS`), the heap pass gate (`draw.rs`), pooled render targets cleared before use (`LARP_CLEAR_POOLED_RT`), the committed resource guard for AMD and Intel (`host.rs`) and the profile flush used for PGO builds.
  - amertune's modifications to AMER 6.0.0's shader translator (2026-12-22, 41437): the sun's shadow tiles (`by_hash/code.rs`), cube-map arrays (`by_hash/cube_arrays.rs`, `lower.rs`), the road material's normal gradients (`bitcode/opt.rs`, its tests left out) and the multiply mode default (`bitcode.rs`).
- **[MorizBrasco/amer](https://github.com/MorizBrasco/amer)** 6.0.2 (GNU GPL v3.0 or later) — the card's spare empty heaps released once idle while its memory is nearly full (`crates/larp-gpu/src/heaps.rs`), and texture moves that would find no room skipped or put off (`crates/larp-gpu/src/mips.rs`, `crates/larp-gpu/d3d12ma/shim.cpp`).
  - amertune's modifications (2026-12-24, 41437): these parts only; the room for a move is judged on the fuller heaps alone, without the allocator's statistics.
- **[larp-more-better](https://github.com/larp-more-better/larp-more-better)** v0.8.0 (GNU GPL v3.0 or later) — the 16-bit depth bias scaled for the headlights' shadows (`LARP_D16_BIAS`, `crates/larp-gpu/src/pipeline/host.rs`) and the far lamps' cube-map arrays (`LARP_CUBE_ARRAYS`).
- **[muerteniss/pascalvodka](https://github.com/muerteniss/VODKA-0.9.7-MOD-1080Ti-ryzen-55600g)** 0.9.16 (GNU GPL v3.0) — the shared alias pool on 11 GB cards.
- **[Geovannisz/Spotify-Radio-Bridge](https://github.com/Geovannisz/Spotify-Radio-Bridge)** (GNU GPL v3.0) — the idea of the player's own music on the game's radio, and the research on the game's table of stations, for the music station (`crates/larp-hle/src/radio.rs`).
- **[michaelpopi1/GTA-VI-Rich-Presence](https://github.com/michaelpopi1/GTA-VI-Rich-Presence)** v1.1.1 (GNU GPL v3.0) — reading the mission in progress and the story completion from the newest save's header, for the Discord status (`crates/larp-hle/src/discord.rs`).
- **[VODKA](https://github.com/skuza-oss/vodka)** v0.9.0 (GNU GPL v3.0 or later) — the road material's normals sampled with explicit gradients against dark speckles under headlights (`crates/larp-shader/src/emit/bitcode/opt.rs`, from #1566 by rison1337); the barrier before the distant windows' indirect draws (`LARP_WINDOW_FENCE`, `crates/larp-gpu/src/draw.rs`, from #4360 by BUZZARDGTA, barrier design by Obuk0); the secondary sampler LOD bias off by default against moiré (`LARP_SECONDARY_BIAS`, from #3853 by PowerGame2002); the local shadow average (`shaders/replace/b1eb5db361c10621`, `c07823591d4c66c0`, from #4057 by Zedjones) and the specular decoding (`f0c91b4d2578f5bf`, from #4684 by fromthemoonx) of the replacement shaders; per-thread waitable frame timers (`LARP_FRAME_WAITABLE_TIMER`, `crates/larp-gpu/src/frame.rs`).
- **[VODKA](https://github.com/skuza-oss/vodka)** v0.8.0 (GNU GPL v3.0 or later) — Streamline's Reflex sleep skipped while DLSS Frame Generation runs through an unlocker (`LARP_SL_REFLEX_SLEEP`, `crates/larp-gpu/src/reflex.rs`); the AMD shader compiler guard (`LARP_COMPILER_GUARD`, `crates/larp-gpu/src/pipeline/compiler_guard.rs`, `d3d12ma/seh_guard.c`), itself from iceboerg00/larp-amd and VGLALALA/vodka-rdna.
- **[larp-more-better](https://github.com/larp-more-better/larp-more-better)** v0.7.0 (GNU GPL v3.0 or later) — the offline achievements (`crates/larp-hle/src/achievements*`), their notices drawn here by the overlay, and the pause menu's Exit Game (`native_pause`, `scriptevents`).
- **[VODKA](https://github.com/skuza-oss/vodka)** v0.6.3 (GNU GPL v3.0 or later), after larp #2563, as **GIMZZY larp** carries them — the crowd and traffic density detours (`apps/larp/src/hooks.rs` `population`); the regulator that drives them (`LARP_DENSITY=auto`) is amertune's.
- **GIMZZY larp** V4.8 (GNU GPL v3.0 or later) — kept textures dropped while the card is over its memory target (`LARP_KEPT_OVER_DROP`, `crates/larp-gpu/src/mips.rs`).
- **GimzzyLarp** #112 (GNU GPL v3.0 or later), after frizzynero's Whiskey 0.1.1 by way of VODKA — the sun's shadow tiles without black squares (`crates/larp-shader/src/emit/by_hash/code.rs`, program `2f03a2df10503cef`).
- **GimzzyLarp** #155 (GNU GPL v3.0 or later), after Palmline by DismalWraps — the card's memory reserved for the game on cards under 10 GiB (`LARP_VRAM_RESERVE`) and the PC's commit room kept free (`LARP_COMMIT_ROOM`), `crates/larp-gpu/src/cardmem/small.rs`.
- **[nogueiraaaabb/aura](https://github.com/nogueiraaaabb/aura)** v17 (GNU GPL v3.0 or later) — a script's small read through an empty reference gives 0 instead of ending the game (`crates/larp-loader/src/script_guard.rs`); the launcher's PC check follows the idea of AURA 1.1.5's requirements checker.
- **[VODKA](https://github.com/skuza-oss/vodka)** v0.9.1 (GNU GPL v3.0 or later), after the LinkoArts fork of larp and clancy-larp by ka1qux — an entity search without a model finds nothing instead of ending the game (`crates/larp-loader/src/script_guard.rs`).
  - amertune's modifications (2026-12-24, 41437): the entity search only, with its own switch and log line, beside the guard from AURA.
- **[VODKA](https://github.com/skuza-oss/vodka)** v0.8.0 (GNU GPL v3.0 or later) — a ray query's hit read only once a triangle is committed (#2060 by FrancescoGrazioso, from vodka-rdna; #3699 by Vados2343), here in amertune's own replacement shaders for AMD cards (`shaders/replace-amd`).
- **PengVIn** ([Radicle `rad:z2K8fticzSEZb5PF9YDFk2GHY3V3b`](https://radicle.network/nodes/iris.radicle.network/rad%3Az2K8fticzSEZb5PF9YDFk2GHY3V3b), GNU GPL v3.0) — fast whole-buffer decompression through libdeflate with zlib as fallback (`crates/larp-hle/src/modules/dstorage.rs`), and the vignette and depth-of-field removal (`apps/larp/src/title_look.rs`).

- **Tequila** by **recompdev** and **Xmarc** (GNU GPL v3.0 or later), after **Darner** by TrustNo1 — in classic mode too, the button icons that change while the game runs (`crates/larp-game/src/prompts*`, `crates/larp-formats/src/abc.rs`, `gfx.rs`) and the reading of the control that has the right stick, for the mouse in minigames (`crates/larp-hle/src/minigame.rs`, `is_true_cinematic_camera_active` in `vehicle.rs`), the title's own keyboard and mouse actions (`crates/larp-hle/src/pcactions.rs`) and the mouse in the menus (`crates/larp-hle/src/menumouse.rs`).
  - amertune's modifications (2026-12-27, 41437): the icons follow the player's choice instead of the last device used, without the key caps' foot and driving layouts.
  - amertune's modifications (2026-12-28, 41437): the actions wake at the first use of the keyboard or mouse, their keys are `controls.ini`'s; in the menus the mouse is let go only once it moves.
- **[truekeys](https://github.com/FiveNine/truekeys)** v0.6.3 by FiveNine (GNU GPL v3.0), weapon research and first version by Night6767 — the weapon keys 1 to 6 (`crates/larp-hle/src/weaponkeys.rs`).
  - amertune's modifications (2026-12-28, 41437): the weapon in hand is read at each press, nothing of the title's is hooked for it.
- **[fp-drivecam](https://github.com/reqlay/fp-drivecam)** v0.6.1 by reqlay (MIT, `crates/fp-drivecam/LICENSE`) — the vehicle camera option (`vehicle_drivecam`), in `crates/fp-drivecam`; found through Villain-FPS (Villain-GH).
- **[Villain-FPS](https://github.com/Villain-GH/Villain-FPS)** v1.2.16 by Villain (GNU GPL v3.0 or later) — first person as the 4th step of the title's camera cycle and in the camera menu (`crates/larp-hle/src/fp_view.rs`, after PengVIn), phone calls kept in focus (`crates/larp-hle/src/phone_focus.rs`), and first person in a vehicle darkened with speed (`crates/larp-hle/src/vehicle_exposure.rs`).
- **[AURA](https://github.com/nogueiraaaabb/aura)** 1.1.6 (GNU GPL v3.0 or later) — the idea of an even pace below the frame cap (`LARP_EVEN_PACE`, `crates/larp-gpu/src/evenpace.rs`).
  - amertune's modifications (2026-12-28, 41437): AMD cards only, held before the present, and another length to hold to.
- **Achievement sound** (`assets/sounds/achievement.wav`) — made for amertune with Morphic, GNU GPL v3.0.
- **Profile pictures** (`assets/profiles/`) — unofficial fan art of the game's characters: descriptions written with ChatGPT (OpenAI), images generated from them with Gemini (Google), put together for amertune by 41437; no game file in them. The characters belong to Rockstar Games, which has no part in this project and does not endorse it.

## Native mode

The native mode's programs (`amertune-native-*.exe`) are built on **Tequila** by **recompdev** and **Xmarc** (GNU GPL v3.0 or later), with work from **Hustler** by CoinTosser, **Darner** by TrustNo1 and many others. Since 1.5.2 they also have 68 lighter shaders from **Tequila** v0.8.1 (GNU GPL v3.0 or later; their HLSL sources are in that branch) and the weapon keys after **truekeys** v0.6.3 by FiveNine and Night6767 (GNU GPL v3.0). Their source code is in [this repository's `native` branch](https://github.com/41437y/amertune/tree/native), and their full credits are in [ATTRIBUTION-native.md](ATTRIBUTION-native.md).

## Third-Party Libraries

- **SDL3** (`SDL3.dll`) — zlib License (https://libsdl.org/)
- **[libdeflater](https://github.com/adamkewley/libdeflater)** / **libdeflate** — Apache License 2.0 (libdeflater), MIT (libdeflate)
- **DirectX 12 Agility SDK** (`D3D12Core.dll`) — Microsoft Corporation
- **NVIDIA DLSS / AMD FSR / Intel XeSS** — Proprietary vendor libraries owned by NVIDIA, AMD, and Intel; downloaded on demand by the launcher with SHA-256 verification and not redistributed in release archives.
- **[dashdogy/MFG-Unlocker](https://github.com/dashdogy/MFG-Unlocker)** (MIT License) — Optional Multi-Frame Generation unlocker; downloaded on demand with SHA-256 verification and not redistributed in release archives.

If any attribution was missed, please open an issue on [41437y/amertune](https://github.com/41437y/amertune) and it will be added right away.
