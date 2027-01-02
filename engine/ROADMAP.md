# GDSuite Engine roadmap

The goal is observable runtime compatibility for unmodified Godot standard
projects, including native extensions on targets in the contract. C# and the
stock Godot editor are outside the goal. Each milestone expands a versioned
matrix of builds, platforms, features and tests. A claim of 100% compatibility
must name the exact contract it covers.

Use upstream tests, a corpus of real projects and differential runs against
pinned Godot builds. Preserve failures as regression cases. Establish
conformance before optimizing each subsystem. Compare repeatable performance
baselines only when both implementations perform equivalent observable work.

## 0. Establish the contract and launch the first project

Ship the [v1 coverage matrix](README.md#conformance-contract-v1), exact
4.8-stable oracle check, bounded differential runner and retained CI logs
alongside a working executable. Exercise lifecycle order and input-dependent
local and inherited translations in an unchanged project. This first slice
also starts milestone 1.

## 1. Expand headless Node2D execution

Run a broader Node2D project unchanged. Extend lifecycle and ordering tests to
tree mutations, reparenting, signals, deferred calls and `queue_free`. Check
transform propagation across those operations. Measure native Godot 4.8
reads, writes and cache behavior to establish a comparison baseline.

The [v2 matrix](README.md#conformance-contract-v2) records the startup
mutation cases and their limits. [v10](README.md#conformance-contract-v10) adds
dynamic node creation, notifications, rotated and scaled transforms, scene
changes and a main loop with frames, timers and pause.
The [native baseline](bench) covers six workloads at three depths on a
Godot 4.8 source build. No cross-runtime speedup has been established.

## 2. Build the core runtime

Implement Variant semantics, Object and RefCounted lifetimes, ClassDB,
resources and relevant binary formats. Expand GDScript compilation and
execution and run upstream language and runtime tests. Trial a minimal
GDExtension early, before committing to the native interface.

Partial coverage is listed in [v3](README.md#conformance-contract-v3).
Two upstream scripts exercise specific paths. [v9](README.md#conformance-contract-v9) runs the upstream
`features` suites on an interpreter of gdanalyzer's typed tree, and since
[v10](README.md#conformance-contract-v10) projects run on it too. Since
[v11](README.md#conformance-contract-v11) a runtime error leaves its function and
lets the caller go on. [v12](README.md#conformance-contract-v12) lists the properties,
methods, signals and constants of objects and scripts. [v13](README.md#conformance-contract-v13)
answers what scripts ask `ClassDB`, for every class. [v14](README.md#conformance-contract-v14)
loads binary scenes and resources, and [v15](README.md#conformance-contract-v15) saves
resources and packs scenes. [v16](README.md#conformance-contract-v16) runs projects with
their native extensions. [v20](README.md#conformance-contract-v20) completes the math types and
the functions for numbers, [v21](README.md#conformance-contract-v21) strings and node paths, and
[v22](README.md#conformance-contract-v22) arrays, dictionaries, callables and signals.
[v23](README.md#conformance-contract-v23) turns values into bytes and text and back, which completes
the built-in types but for remote calls. An extension made with godot-cpp, the rest of the interface
and threads of extensions remain open.

## 3. Run a playable 2D project

Exercise real input, rendering, UI, audio, physics, persistence and imported
assets together. Replay inputs and compare state, output and saved data
across runs of the same project.

[Lantern Relay](README.md#conformance-contract-v4) runs a scripted grid game
with a Windows desktop host and headless replay. Physics servers, general
UI and cross-runtime audiovisual comparison remain open. The
[v5 import case](README.md#conformance-contract-v5) exercises a WAV source
and rectangle collision queries. [v17](README.md#conformance-contract-v17) reads every
project setting, and makes the singletons objects. [v18](README.md#conformance-contract-v18) adds input
actions and events, and [v19](README.md#conformance-contract-v19) the keyboard and the mouse of
the desktop hosts. [v24](README.md#conformance-contract-v24) gives scripts
files and folders, and reads the settings of exported games. [v25](README.md#conformance-contract-v25) adds
configuration files, JSON, base64, hashes and AES, and
[v26](README.md#conformance-contract-v26) regular expressions and random number generators. [v27](README.md#conformance-contract-v27) runs
what the editor exports, with its compiled scripts.

## 4. Broaden project and platform support

Cover 3D, shaders, navigation, networking, file formats and PCK loading.
Validate the GDExtension ABI with unmodified native extensions on supported
targets. Add platform backends and export support.

[v6](README.md#conformance-contract-v6) adds unencrypted standalone PCK
interchange and source project export. Windows and Linux x86-64 have
desktop hosts awaiting manual checks. Template bundling, other backends
and validation of third-party native extensions remain open.
[v7](README.md#conformance-contract-v7) exercises Node3D translation, shader
mode metadata, AStar3D routes and one UDP loopback datagram. Rendering,
shader execution, navigation meshes and multiplayer remain open.
Since [v16](README.md#conformance-contract-v16) normal runs load the native extensions of
a project. Those published for Godot are still to be tried.

## 5. Close remaining discrepancies

Gate releases on the project corpus, upstream tests and differential edge
cases. Publish results and known gaps by version, platform and feature.
Track performance regressions alongside behavior for each comparable workload.

The [v8 gate](README.md#conformance-contract-v8) retains per-target results,
upstream checks and a known starter mismatch. Full corpus and upstream
coverage, audiovisual parity, independent extension validation and release
enforcement remain outstanding. Keep unverified targets separate from passes.
Seven [upstream cases](conformance/upstream) now include signed literal
and null-comparison regressions.
The [startup sampler](README.md#track-cli-startup-performance) retains
release CLI timings with output validation. It supports explicit
same-workload baselines. Frame-time and subsystem tracking remain open.
