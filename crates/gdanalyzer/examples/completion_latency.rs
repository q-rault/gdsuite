//! Run with `cargo run --release --locked -p gdanalyzer --example completion_latency`.

use std::fmt::Write as _;
use std::hint::black_box;
use std::path::Path;
use std::time::{Duration, Instant};

use gdanalyzer::{navigation::complete, project::Project};

const WARMUP: usize = 5;
const SAMPLES: usize = 50;

fn script(lines: usize, query: &str) -> String {
    let mut source = String::from("extends Node3D\n\n");
    for index in 0..(lines - 4) / 5 {
        write!(
            source,
            "func helper_{index}(value: Vector3) -> Vector3:\n\
             \tvar local := value.normalized()\n\
             \tlocal += position\n\
             \treturn local\n\n"
        )
        .unwrap();
    }
    let remaining = lines - source.lines().count() - 2;
    source.extend(std::iter::repeat_n('\n', remaining));
    write!(
        source,
        "func probe(light: DirectionalLight3D) -> void:\n\t{query}"
    )
    .unwrap();
    source
}

fn measure(project: &Project, path: &str, source: &str, offset: usize) -> Vec<Duration> {
    for _ in 0..WARMUP {
        assert!(
            !complete(project, path, source, offset)
                .unwrap()
                .items
                .is_empty()
        );
    }
    let mut samples: Vec<_> = (0..SAMPLES)
        .map(|_| {
            let start = Instant::now();
            black_box(complete(project, path, black_box(source), offset));
            start.elapsed()
        })
        .collect();
    samples.sort_unstable();
    samples
}

fn report(lines: usize, query: &str, samples: &[Duration]) {
    let milliseconds = |duration: Duration| duration.as_secs_f64() * 1_000.0;
    let median = (samples[SAMPLES / 2 - 1] + samples[SAMPLES / 2]) / 2;
    let p95 = samples[(SAMPLES * 95).div_ceil(100) - 1];
    let maximum = samples[SAMPLES - 1];
    println!(
        "{lines}\t{query}\t{:.2}\t{:.2}\t{:.2}",
        milliseconds(median),
        milliseconds(p95),
        milliseconds(maximum),
    );
}

fn main() {
    println!("{SAMPLES} samples per case after {WARMUP} warm-up requests");
    println!("lines\tquery\tmedian_ms\tp95_ms\tmax_ms");
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [] => {
            let project = Project::new();
            for lines in [1_000, 5_000, 10_000] {
                for query in ["light.", "global_pos"] {
                    let source = script(lines, query);
                    assert_eq!(source.lines().count(), lines);
                    let samples = measure(&project, "res://large.gd", &source, source.len());
                    report(lines, query, &samples);
                }
            }
        }
        [root, path, marker] => {
            let project = Project::open(Path::new(root));
            let source = project.source(path).expect("read the res:// script");
            let offset = source.rfind(marker).expect("find the cursor marker") + marker.len();
            let samples = measure(&project, path, &source, offset);
            report(source.lines().count(), path, &samples);
        }
        _ => panic!("usage: completion_latency [PROJECT_ROOT RES_PATH CURSOR_MARKER]"),
    }
}
