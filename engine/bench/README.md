# Native Godot 4.8 Node2D benchmark

The benchmark runs as a custom C++ module in Godot 4.8-stable. It calls
`Node2D::get_position()`, `set_position()` and `get_global_position()` directly.
The [Godot 4.6.3 research](https://github.com/q-rault/gdsuite/blob/2d74aa4b/experiments/node2d-rust/README.md)
measured a different movement workload through GDScript and a Rust GDExtension.

## Reproduce on Windows x86-64

Use Python 3.10+, SCons, Visual Studio 2022 C++ Build Tools, and the Windows SDK.
Get [Godot 4.8-stable source](https://codeload.github.com/godotengine/godot/tar.gz/refs/tags/4.8-stable)
(revision `6b1d9928d`). The SHA-256 of the GitHub tar.gz used for local
verification is `74132e9628bb6ca0875109f10db5ac919b7e458b35d532f09e26a3194146021d`.
Extract it to a scratch directory. From the GDSuite root in PowerShell, set
`$godotSource` to the extracted source directory and run

```powershell
$modules = (Resolve-Path engine/bench/modules).Path
$env:BUILD_NAME = 'node2d_bench'
scons -C $godotSource -j12 platform=windows arch=x86_64 windows_subsystem=console `
  target=template_release optimize=speed lto=none debug_symbols=no scu_build=yes disable_path_overrides=no `
  modules_enabled_by_default=no module_node2d_bench_enabled=yes "custom_modules=$modules" `
  disable_3d=yes disable_advanced_gui=yes disable_physics_2d=yes disable_navigation_2d=yes `
  rendering_device=no opengl3=no d3d12=no accesskit=no > (Join-Path $godotSource 'bench-build.log') 2>&1
if ($LASTEXITCODE -ne 0) { throw 'Godot build failed. See bench-build.log in the source directory.' }
$env:GODOT_EXE = Join-Path $godotSource 'bin/godot.windows.template_release.x86_64.exe'
python engine/bench/run.py --rounds 33
python engine/bench/run.py
```

The runner checks the custom build name and accepts the revision suffix when
building from Git. It gives the version check 15 seconds and the headless
benchmark 60 seconds. Each invocation writes raw stdout and stderr plus
`results.json` in a fresh directory under `out/`. Use the same build flags and
round count when comparing runs. The 33-round smoke run includes a partial
block in the sparse workload.

## Workloads

The fixture has 64 sibling leaves below a chain of 1, 4 or 16 Node2D ancestors
in a live scene tree. All nodes use translations. A sample gets a fresh tree
whose global transforms are primed before timing. A round performs the
operations below in leaf order. Ancestor writes target the top of the chain.
Every write alternates between two distinct positions.

| Case | Work per round |
| --- | --- |
| `local_read` | Read 64 local positions. |
| `cached_global_read` | Read 64 global positions from clean caches. |
| `leaf_write` | Set all 64 local positions. |
| `ancestor_write` | Set the top ancestor's local position once. |
| `ancestor_write_read` | Set the top ancestor's local position, then read all 64 global positions. |
| `sparse_ancestor_write_read` | Read all 64 global positions each round and first set the top ancestor's position on rounds 0, 16, 32, and so on. |

[Godot's transform cache](https://github.com/godotengine/godot/blob/4.8-stable/scene/main/canvas_item.cpp)
recomputes invalidated transforms on demand. In a sweep after an ancestor
write, the first leaf read rebuilds its global transform and the shared
chain. Later leaf reads rebuild their own transforms with cached ancestors.
In the write-only cases the first write invalidates clean transforms and
later writes hit Godot's already-dirty path.

Each case at each depth has two warmups and seven measured samples of 4,097
rounds by default. A steady clock times the whole batch, including loop
overhead, direct method calls and accumulation of `x + 2y` for each read.
The module checks the sum against the fixture's translations and checks each
leaf's exact final local and global positions after the clock stops. The
fixtures use small integer coordinates throughout. Setup, validation, output
and teardown are outside the timed interval. Raw sample IDs -2 and -1 denote
warmups. The reported median uses sample IDs 0 through 6.

The batches run synchronously in one deferred call. Timings include Godot's
setter, invalidation and dummy rendering-server bookkeeping but exclude
intervening frames, process callbacks and transform notification flushes.
Cases have different operation counts. Treat the results as batch latencies
for this fixture, build and host. A runtime comparison needs to reproduce
the operations and preserve their observable behavior.

## Windows reference run

The build above verified all 162 samples at 1, 32, 33 and 4,097 rounds on
Windows x86-64. These are sample medians in milliseconds per 4,097 rounds
from one run.

| Case | Depth 1 | Depth 4 | Depth 16 |
| --- | ---: | ---: | ---: |
| Local read | 0.498 | 0.902 | 0.916 |
| Cached global read | 1.255 | 1.935 | 2.173 |
| Leaf write | 9.901 | 10.350 | 14.508 |
| Ancestor write | 0.132 | 0.127 | 0.127 |
| Ancestor write and read | 9.931 | 10.254 | 11.955 |
| Sparse ancestor write and read | 2.618 | 2.695 | 2.764 |

With the same build and arguments, another run measured 1.039 ms for the
depth-1 local read and 2.199 ms for the depth-1 cached global read. Host load
was uncontrolled. Use the raw samples and repeat the measurements before
attributing small differences to the implementation.
