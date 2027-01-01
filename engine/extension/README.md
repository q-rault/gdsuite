# Early GDExtension trial

This standalone milestone 2 experiment runs one Rust cdylib on Windows
x86-64. It leaves the engine executable and its v1 contract unchanged.

Set `GODOT_EXE` to the absolute path of the official Godot 4.8 standard
Windows console executable. From the repository root with Rust 1.96+,
the default Cargo target directory and Python 3.10+, run

```powershell
cargo build --locked --manifest-path engine/extension/Cargo.toml
python engine/extension/compare.py
```

The runner checks for `4.8.stable.official.6b1d9928d`, stages a temporary
project with a prebuilt extension list and copies the DLL once. Godot loads
it through [the descriptor](project/probe.gdextension). The standalone
[host](src/main.rs) opens that same file directly and resolves `probe_init`.
Only load the trusted fixture. A native DLL runs with the host's privileges.

The [probe](src/lib.rs) resolves `mem_alloc2` and `mem_free2` by name,
allocates a counter and a release function pointer, and returns the state as
userdata. The pinned tools build initializes CORE, SERVERS, SCENE and EDITOR
even with `--headless --quit`. It shuts down in reverse order. The probe
prints each level alongside its counter and frees the allocation at CORE
shutdown. Both complete stdout traces must match the ten expected lines
after newline normalization. Diagnostics and output remain in
`engine/extension/target/logs/`. Each process has a 15-second timeout.
The runner tolerates the Windows certificate store access error from Godot.

## ABI boundary

[The declarations](src/abi.rs) follow the pinned executable's
`--dump-gdextension-interface` header. The host supports this CORE-level
entry point, a non-null opaque library token, synchronous callbacks and
unpadded allocations only. Other procedure lookups return null. The host
has no descriptor discovery, class registration, Variant or Object API,
reload support or actual editor services. The trace covers callback order
and state transfer. It establishes no compatibility with other extensions,
export templates, platforms or engine versions.
