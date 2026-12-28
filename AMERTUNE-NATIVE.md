# amertune native

Tequila 0.7.1 (commit 2dc2158, https://github.com/recompdev/tequila, GPL-3.0-or-later) with as few changes as possible.
Its licence, `ATTRIBUTION.md` and the credits in the sources stay: Tequila, Darner, Hustler, LarpSandwich.

Changed by amertune from 26 to 27 December 2026. Everything here is GPL-3.0-or-later like the original, except where a file or `ATTRIBUTION.md` says otherwise.
The main changes against v0.7.1 (all of them: `git diff 2dc2158`):

| What | Where | Why |
|---|---|---|
| Only the native version starts; exit code 3 where it cannot | `apps/larp/src/native.rs` | The classic version is amertune's own program |
| The game's program is `native\amertune-native-game.exe` | `apps/larp/src/native.rs` | No driver profile of another program applies to it |
| The driver's profile is read at the start and written only by `nv-profile` | `render/driver_profile.rs` | It belongs to the player |
| The page the starter shares with the preparation has the same layout on both sides (v0.7.1: 5 numbers against 7), so "everything is prepared" is heard, `prepared.txt` is written and a request to stop arrives | `native/prepare.rs` (`Sheet`) | |
| The distance of the objects' detail follows the frame rate (from AURA, as amertune runs it) until the player chooses one; `LARP_DYN_LOD` has other numbers, 0 turns it off | `engine/draw_distance.rs` (`by_rate`) | |
| The name in the menu and in the preparation window | `panels/f1/look.rs`, `native/window.rs` | |
| amertune's settings in the game's own Settings screen (`LARP_NATIVE_SETTINGS=0` leaves them out), from amertune's classic version, after rdtg's Native Settings 0.2.1 (GPL-3.0), CNF and fxceless/bbc-mods | `native_settings/`, `panels/f1/screen.rs` | One menu, the game's |
| amertune's defaults where the player chose nothing: vignette, aim and speed vignette, dark edges and depth of field off, DLSS model M on every card, bound samplers at least 8x, render thread priority off | `larp-game/src/settings.rs` (`AMERTUNES`), `settings/mod.rs`, `render/dlss.rs`, `render/samplers.rs` | As amertune's classic version |
| `native-setup`, `native-status --json`, `native-clean` | `apps/larp/src/native/commands.rs` | A launcher can prepare without starting the game |
| Ten dated copies of the saves, made before the game begins (`LARP_SAVE_BACKUPS=0`: none), from amertune's classic version | `player/backup.rs` | |
| Five profiles with their title screen, saves and a lock shared with amertune's classic version | `player/` | The same saves in both versions |
| Vehicle camera (fp-drivecam by reqlay, MIT), first person in the camera button's cycle, precise aim, three fields of view | `crates/fp-drivecam`, `engine/`, `tequila-input/src/precise_aim.rs` | As amertune's classic version |
| The player's music station, achievements' notice and sound, Discord status, counters, leaving from the pause menu, the pause in another window, the memory warning | `radio/`, `panels/`, `discord.rs`, `pause_exit.rs`, `away.rs`, `memwatch.rs` | As amertune's classic version |
| The player's station goes on in a vehicle left with its radio on, fainter with the distance (`LARP_RADIO_TRACE=1` logs it) | `radio/left.rs`, `radio/music.rs`, `crates/fp-drivecam` | As amertune's classic version |
| amertune's own frame generator and the FSR vehicle mask | `render/mvfg.rs`, `shaders/mvfg.hlsl` | As amertune's classic version |
| The benchmark | `bench/` | |
| amertune's name, icon and looks, texts in 12 languages; Tequila's logo and the Unbounded fonts taken out of the overlay | `crates/larp-gpu/src/overlay`, `locales/` | |
| Memory goes back sooner after the loading | `system/trim.rs` | |
| The F10 has amertune's tabs only (`panels/f1/ours.rs`); every other setting keeps its default and is read from the files | `panels/f1/ours.rs` | |

Left as it is on purpose: everything that goes into the identity of `render.pack` and of the pipelines. What is built as `tequila_native.dll` and
`tequila-native.exe` is carried, and written on the player's disk, as `amertune_native.dll` and `amertune-native-maker.exe`. The starter is Tequila's `tequila.exe`, copied as `amertune-native.exe`.
Files made from the player's game (`render.pack`, `render.pipelines`, the game's program) are never distributed.

## Building

Rust 1.98.1 (`rust-toolchain.toml`) for `x86_64-pc-windows-msvc`, the Windows SDK (`dxc.exe`, `rc.exe`) and Microsoft's `D3D12Core.dll` of the Agility SDK 1.620.2.

1. In `native`: `cargo build --release --locked -p tequila-game --lib`, then the same with `--bin tequila-native`.
2. Put `tequila_native.dll` and `tequila-native.exe` into one folder; `TEQUILA_NATIVE_DIR` names it, `TEQUILA_NATIVE_D3D12` names `D3D12Core.dll`.
3. In the root: `cargo build --release --locked -p larp --features native-pack`. The result is `tequila.exe`, released as `amertune-native-<processor family>.exe`.

The released files are built with `CARGO_PROFILE_RELEASE_LTO=thin`, `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16`, `-C target-cpu=` `alderlake`, `x86-64-v2`, `x86-64-v3`,
`x86-64-v4` or `znver4`, and, for the library of step 1, `-C profile-use=` with a profile recorded in play. The profile only makes it faster: it builds and works without.
