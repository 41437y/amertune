# The sources of the programs beside this folder

From Tequila v0.8.1 (`shaders/native`, GPL-3.0-or-later; authors in `ATTRIBUTION.md` at the root), unchanged: the HLSL of the 68 programs in
`native_overrides` that amertune uses (`src/render/lighter.rs`), what they include, and Tequila's scripts and notes on how each is made.

`BUILD.md` has the command for each. Its paths are Tequila's: put these files into `shaders/native` of its source to run the scripts. It also lists
programs that are not here. Of its known gaps two are none here: `d3bf7d8dc468a3d7.pixel.hlsl` is in this folder, with the hash it names, and
`64ea0f3428db6a24` is not used. `3e6992c064c72c10.mesh` needed one more step by hand, which it describes. The step after dxc uses
`native/tools/meshes/asm.cpp`.
