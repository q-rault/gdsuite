# Projects with native extensions

Each project here runs in Godot and in the engine, which must print the same and exit the
same way. [Contract v16](../README.md#conformance-contract-v16) says what this covers.

- [project](project) uses the [probe](src/lib.rs), an extension without bindings. It checks the
  entry point, the memory functions and the order of the initialization levels.
- [bindings/project](bindings/project) uses [classes](bindings/src/lib.rs) written with
  [godot-rust](https://github.com/godot-rust/gdext). They cover properties, signals, virtual
  methods, notifications, references, callables and every type of value.
- [refusals](refusals) has descriptors and entry points that can't work, and one that does.

Only these fixtures depend on godot-rust, which is under the Mozilla Public License 2.0. The
engine doesn't contain it.

Set `GODOT_EXE` to the official Godot 4.8 standard executable (the console build on Windows).
From the repository root, with Rust 1.96+, the default Cargo target directory and Python
3.10+, run

```sh
cargo build --locked --manifest-path engine/Cargo.toml
cargo build --locked --manifest-path engine/extension/Cargo.toml
python -B engine/extension/compare.py
```

The runner checks the version of Godot, copies each project with its library, and lets Godot
import it. It then runs Godot, the engine, and the engine again without the list of extensions
that the import leaves. Identifiers of objects and messages of the system are left out of the
comparison. It also checks that the engine declares every function of Godot's interface.
Outputs stay in `engine/extension/target/logs/`.
