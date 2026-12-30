# How REA is built

The Rust edition of Scion-Orchard read the source of REA 7.1.0 and made a graph of it: 11,518 files, 68,804 pieces such as functions and types, and 231,907 links. A script wrote the numbers on this page from that graph.

| Part of REA | What it holds | Files | Imported by other parts | Phase of this Playbook |
| --- | --- | ---: | ---: | --- |
| The ways in | The connector (MCP server) and the commands | 243 | 39 | connect |
| The tool list | What each tool is called, takes and gives back | 156 | 283 | every phase |
| The work | The steps behind each tool | 589 | 460 | every phase |
| The readers and engines | One part for each kind of file, device or outside program | 1,047 | 374 | look, run, build |
| The rules | What a result, a piece of evidence and an error are | 1,621 | 9,943 | prove |
| The helpers | Files, running programs, settings | 240 | 2,195 | every phase |

The numbers leave out the tests. We chose the six parts and the phases. The numbers come from the graph.

## The 52 readers and engines

Each stands in its own folder, with its number of files:

`artifacts` (172), `native` (147), `browser` (139), `ghidra` (89), `desktop` (38), `kuna` (38), `hopper` (29), `dotnet` (28), `javascript` (23), `uefi` (22), `firmware` (21), `android` (20), `ida` (20), `adb` (19), `il2cpp` (16), `evm` (15), `gpu` (15), `model` (11), `wasm` (11), `pcap` (10), `reference` (10), `apktool` (9), `python` (9), `cutter` (7), `flutter` (7), `sqlite` (7), `apkSignature` (6), `gdb` (6), `go` (6), `inspector` (6), `jvm` (6), `rizin` (6), `captures` (5), `deb` (5), `electron` (5), `frida` (5), `java` (5), `jeb` (5), `rust` (5), `signals` (5), `yara` (5), `compression` (4), `labview` (4), `v8` (4), `windows` (4), `erlang` (3), `hopperPaths` (3), `nuget` (3), `oci` (3), `vsix` (3), `objdump` (2), `platform` (1)

The graph can miss a link. Take the numbers as a good picture, not as an exact count.
