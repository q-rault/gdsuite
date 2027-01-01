# Standalone PCK interchange

Set `GODOT_EXE` to Godot `4.8.stable.official.6b1d9928d` and run
`python engine/pack/compare.py` from the repository root with Rust installed.
The script keeps both packs and the version, write and launch logs under
`engine/target/pack/`. Each Godot invocation has a 20-second timeout.

Godot's PCKPacker writes a five-file source project. A standalone Cargo
harness compiles the engine's pack module, runs its malformed-input tests,
checks every resource against disk, exports the same project and reads it
back. The runner compares the entire archives and starts the Rust pack
with Godot's `--main-pack` from outside the source project. The scene
prints all 256 byte values from a nested Unicode path and checks that an
empty resource exists.

## Format and limits

The writer sorts resource names and emits little-endian GDPC version 4.
The header stores the data base at byte 24 and the directory position at
byte 32. Data starts at 128 and each payload is padded to 32 bytes. The
directory starts with a 32-bit count. Entries hold a length-prefixed UTF-8
path padded to four bytes, a 64-bit offset relative to the data base, a
64-bit unpadded size, the 16-byte MD5 checksum and zero file flags.

Export includes regular source files, skipping dot-prefixed entries,
symlinks and the existing destination. Use a dedicated output path.
There is no import, compilation, remapping or export preset processing.
Both operations buffer the archive in memory. Reading returns raw bytes
keyed by `res://` paths. It checks bounds and rejects duplicate names and
aggregate sizes larger than the data area. It checks the stored MD5 field
for corruption. This does not authenticate the archive.
Embedded packs, encryption, patch entries and older formats are outside
this test.
