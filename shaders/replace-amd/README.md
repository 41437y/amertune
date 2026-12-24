# Replacement shaders for AMD cards

Each file here is the file of the same name in `../replace`, with one change: the ray query's `Committed*`
getters (other than `CommittedStatus` and `CommittedRayT`) are read only when
`CommittedStatus() == COMMITTED_TRIANGLE_HIT`. Without a committed triangle their values are undefined, and
the code gets zeros instead, which it already takes on a ray that was not traced. The translator does the
same for the programs it translates on AMD cards (`larp_shader::emit::set_host_committed_guard`).

The package has them compiled in `bin\shader-variants\amd`, and the base files of the same names in
`bin\shader-variants\standard`. The launcher puts those of the player's card in `bin\shader-replace`, which the
layer reads (`ShaderVariants` in `launcher-tune/AmertuneLauncher.cs`). The build does not compile this folder;
by hand, with dxc 1.10.2611.19 as for the package:

    dxc -nologo -T cs_6_6 -E main -HV 2021 -enable-16bit-types -O3 -Qstrip_reflect -Qstrip_debug
        -I ../replace -DLARP_VIEW_HEAP_SIZE=1000000u <hash>.compute.hlsl -Fo <hash>.compute.dxil

and with `-DLARP_VIEW_HEAP_SIZE=2097152u` for its `heap-2097152\` file. `a1b20bc47e3c9597`'s is compiled from the
source in `heap-2097152/`: the package's base file for that heap comes from an earlier version of the source
(without the ray's `TMin` kept from being negative), and only the change above sets the two apart.

A change to a base file must be made here too.
