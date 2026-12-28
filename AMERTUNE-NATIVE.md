# amertune native

Tequila 0.7.1 (commit 2dc2158, https://github.com/recompdev/tequila, GPL-3.0-or-later) with as few changes as possible.
Its licence, `ATTRIBUTION.md` and the credits in the sources stay: Tequila, Darner, Hustler, LarpSandwich.

Changed by amertune from 26 to 28 December 2026. Everything here is GPL-3.0-or-later like the original, except where a file or `ATTRIBUTION.md` says otherwise.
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
| Five profiles with their title screen, saves and a lock shared with amertune's classic version | `player/` | The same saves in both versions. The profiles are there with the title's first picture, without classic's wait |
| Vehicle camera (fp-drivecam by reqlay, MIT), first person in the camera button's cycle, precise aim, three fields of view | `crates/fp-drivecam`, `engine/`, `tequila-input/src/precise_aim.rs` | As amertune's classic version |
| The player's music station, achievements' notice and sound, Discord status, counters, leaving from the pause menu, the pause in another window, the memory warning | `radio/`, `panels/`, `discord.rs`, `pause_exit.rs`, `away.rs`, `memwatch.rs` | As amertune's classic version |
| The player's station goes on in a vehicle left with its radio on, fainter with the distance (`LARP_RADIO_TRACE=1` logs it) | `radio/left.rs`, `radio/music.rs`, `crates/fp-drivecam` | As amertune's classic version |
| 68 of the game's programs in Tequila 0.8.1's lighter form, only where the player's pack binds the same; amertune's own programs stay (`LARP_PC_NATIVE_SHADERS=0`: the pack's) | `render/lighter.rs`, `shaders/native_overrides` | They are in the program, so `render.pack` stays; only the pipelines with one of them are compiled again |
| The keys 1 to 6 take a weapon in hand on foot, by the game's own function, the same key again the next of its kind; lines `Weapon1` to `Weapon6` of `bindings.ini`, on the game's Settings page and in F10 (truekeys and Night6767, by way of amertune's classic version) | `tequila-input/src/weaponkeys.rs`, `native_actions.rs` | A digit an older file already uses keeps its use; a weapon's digit is never the pad's cross as well |
| The map and the change of view have a key each (`Map`, `M`; `View`, `V`), as in classic: the map by the game's own function for its screens (its control `INPUT_MAP` where that is refused), and off the map again by the same key, the view by the pad's View button, held as long as the key is | `tequila-input/src/mnk.rs`, `actions.rs`, `trainer/map.rs` | A `bindings.ini` from before that had both on one line (`V, M`, or `M` on Menu) is read that way too |
| A key given to a control that another one has is swapped: the other gets the key given up for it, or none. Controls never asked at once (on foot, at the wheel, in the pilot's seat, under water, in menus) keep sharing one | `tequila-pc/src/panels/f1/base/mouse.rs` | On the game's Settings page and in F10 |
| The MFG Unlocker's panel opens with Insert, no longer with Backspace, which goes back in the game's menus: `ToggleKey=45` is written into `RTX40MFG-UI.ini` beside the program that runs, only where the file has no `ToggleKey` | `tequila-pc/src/render/unlock.rs` | A key the player chose stays. As in classic |
| The usual keys go by their place on the player's keyboard: Z Q S D and cover on A with AZERTY, Y and Z changed with QWERTZ. Only where nobody chose a key: a new `bindings.ini` (without keys in classic's `controls.ini`), the reset, a layout taken on the settings' page | `tequila-input/src/letters.rs`, `controls_ini.rs`, `layouts.rs` | M, V, G and the digits are read as printed. Dvorak and BEPO stay as on a US keyboard |
| amertune's name and version in the pause menu, in the place of the game's version and the word before it (`LARP_VERSION_LINE=0` leaves that) | `version_line.rs` | As amertune's classic version |
| The mouse in the menus: what it points at is selected, lists and plain buttons, in the game's settings too; a click is the pad's A, a right click B | `tequila-input/src/mouselook.rs`, `menumouse.rs` | As amertune's classic version |
| First person has no key of its own any more (F7 before): its setting, the camera button's cycle and the pad's combinations stay | `system/window.rs`, `panels/` | As in classic |
| amertune's own frame generator and the FSR vehicle mask | `render/mvfg.rs`, `shaders/mvfg.hlsl` | As amertune's classic version |
| No driver's sleep before a tick where a player's MFG Unlocker has Streamline make the pictures (`LARP_SL_REFLEX_SLEEP=1`: as before) | `render/reflex.rs` | As amertune's classic version, after VODKA 0.8.0. On an RTX 3060 with three times the pictures the frames come evenly |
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
