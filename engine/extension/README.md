# Early GDExtension trial

This experiment runs one Rust cdylib in Godot, a direct host and the engine's
explicit descriptor trial. The targets are Windows and Linux x86-64.

Set `GODOT_EXE` to the absolute path of the official Godot 4.8 standard
executable (console build on Windows). From the repository root with Rust 1.96+,
the default Cargo target directory and Python 3.10+, run

```powershell
cargo build --locked --manifest-path engine/Cargo.toml
cargo build --locked --manifest-path engine/extension/Cargo.toml
python engine/extension/compare.py
```

The runner checks for `4.8.stable.official.6b1d9928d`, stages a temporary
project with a prebuilt extension list and copies the library once. Godot loads
it through [the descriptor](project/probe.gdextension). The standalone
[host](src/main.rs) opens that same file directly and resolves `probe_init`.
The engine's `--extension-trial DESCRIPTOR` reads entry_symbol and the
exact platform key from the root descriptor and uses the same host code.
Only load trusted fixtures. A native library runs with the host's privileges.

The [probe](src/lib.rs) resolves `mem_alloc2` and `mem_free2` by name,
allocates a counter and a release function pointer, and returns the state as
userdata. The pinned tools build initializes CORE, SERVERS, SCENE and EDITOR
even with `--headless --quit`. It shuts down in reverse order. The probe
prints each level alongside its counter and frees the allocation at CORE
shutdown. All three complete stdout traces must match the ten expected lines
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
