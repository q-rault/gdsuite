//! Worker pool + MPSC test dispatch.
//!
//! Work item granularity: a `(script, func)` pair. Discovery
//! (gdtest-analysis) produces the full list; the pool dispatches each to
//! whichever worker grabs it off the shared queue first — load-balanced
//! for free, no shard pre-computation.
//!
//! Per-test crash correlation:
//! - Each submit is followed by exactly one result event (TestPass /
//!   TestFail / TestError), preceded by a TestStart. The worker reports
//!   script errors in the result itself. Where stderr can be captured, we
//!   also buffer its `SCRIPT ERROR` lines between TestStart and the result,
//!   which adds context to the failures and to worker crashes.
//! - A mid-test worker crash (stdout close) is attributed to the
//!   in-flight test and the queue item is retried on a fresh worker.
//!
//! Suites: a file with suite hooks (`before_all`, `after_all`, `before`,
//! `after`, its own or inherited) runs on one worker, which keeps one instance
//! of it: the first worker to take one of its tests owns it until none is
//! left, then has Godot run its `after_all` (EndSuite) before taking another.
//!
//! Groups: a file can belong to groups, from `## @group <name>` in its header
//! or the `groups` setting. While a test of a group runs, no other test of
//! that group starts: a worker takes the first queued test whose groups are
//! all free, and waits when none is.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::Result;
use tokio::sync::{Mutex, Notify, mpsc};

use crate::protocol::{Command, Event};
use crate::reporter::{Reporter, Summary};
use crate::worker::{Config, Worker};

const SCRIPT_ERROR_MARKER: &str = "SCRIPT ERROR";
const MAX_DIAGNOSTIC_LINES: usize = 8;

#[derive(Debug, Clone)]
pub struct TestItem {
    /// res:// path sent to Godot (may point to a rewritten copy).
    pub script: String,
    pub func: String,
    /// Original res:// path shown to the user in all reporter output.
    pub display_script: String,
    /// Effective isolation for this specific test item.
    pub isolation: IsolationMode,
    /// Groups of the test's file. [`run`] fills them in.
    pub groups: Vec<Arc<str>>,
    /// Whether the test's file has suite hooks. [`run`] fills it in.
    pub suite: bool,
}

impl TestItem {
    pub fn new(script: String, func: String, isolation: IsolationMode) -> Self {
        let display_script = script.clone();
        Self {
            script,
            func,
            display_script,
            isolation,
            groups: Vec::new(),
            suite: false,
        }
    }
}

/// The tests left to run, the groups the running tests hold, and the files
/// with suite hooks that a worker owns.
#[derive(Default)]
struct Queue {
    items: VecDeque<(TestItem, u32)>,
    /// The retries each item starts with: one that passes with fewer left
    /// failed before, and is flaky.
    budget: u32,
    busy: HashSet<Arc<str>>,
    /// File → (worker running it, groups it holds until its suite ends).
    owners: HashMap<String, (usize, Vec<Arc<str>>)>,
}

enum Next {
    Item(TestItem, u32),
    /// The worker's file has no test left: end its suite, then [`Queue::end_suite`].
    EndSuite(String),
    /// Tests are left, but each shares a group with a running test or belongs
    /// to a file another worker runs.
    Blocked,
    Empty,
}

impl Queue {
    fn take(&mut self, worker: usize) -> Next {
        let own = self
            .owners
            .iter()
            .find(|(_, (w, _))| *w == worker)
            .map(|(file, _)| file.clone());
        if let Some(file) = own {
            // Its groups are held for the whole file already.
            return match self
                .items
                .iter()
                .position(|(it, _)| it.display_script == file)
            {
                Some(index) => {
                    let (item, retries) = self.items.remove(index).expect("index in range");
                    Next::Item(item, retries)
                }
                None => Next::EndSuite(file),
            };
        }
        if self.items.is_empty() {
            return Next::Empty;
        }
        let free = self.items.iter().position(|(it, _)| {
            !self.owners.contains_key(&it.display_script)
                && it.groups.iter().all(|g| !self.busy.contains(g))
        });
        let Some(index) = free else {
            return Next::Blocked;
        };
        let (item, retries) = self.items.remove(index).expect("index in range");
        self.busy.extend(item.groups.iter().cloned());
        if item.suite {
            self.owners
                .insert(item.display_script.clone(), (worker, item.groups.clone()));
        }
        Next::Item(item, retries)
    }

    /// A test stopped running. A file with suite hooks keeps its groups until
    /// its suite ends.
    fn release(&mut self, item: &TestItem) {
        if item.suite {
            return;
        }
        for g in &item.groups {
            self.busy.remove(g);
        }
    }

    /// The suite of `file` ended: free the file and its groups.
    fn end_suite(&mut self, file: &str) {
        if let Some((_, groups)) = self.owners.remove(file) {
            for g in &groups {
                self.busy.remove(g);
            }
        }
    }

    /// `worker` stopped: another one takes over the files it ran.
    fn drop_worker(&mut self, worker: usize) {
        let files: Vec<String> = self
            .owners
            .iter()
            .filter(|(_, (w, _))| *w == worker)
            .map(|(file, _)| file.clone())
            .collect();
        for file in files {
            self.end_suite(&file);
        }
    }
}

/// Free the groups of `item`, which has stopped running, and wake the
/// workers waiting for one.
async fn release(queue: &Mutex<Queue>, freed: &Notify, item: &TestItem) {
    if item.groups.is_empty() || item.suite {
        return;
    }
    queue.lock().await.release(item);
    freed.notify_waiters();
}

/// Fill in each item's groups: those its file's header names, and those
/// whose globs in the `groups` setting match its path. Mark the items whose
/// file has suite hooks.
fn assign_groups(items: &mut [TestItem], project_path: &str) -> Result<()> {
    let configured = crate::config::load_groups(project_path)?;
    let project = std::path::Path::new(project_path);
    let project = project
        .canonicalize()
        .unwrap_or_else(|_| project.to_path_buf());
    let mut interned: HashMap<String, Arc<str>> = HashMap::new();
    let mut by_file: HashMap<String, Vec<Arc<str>>> = HashMap::new();
    let classes = gdtest_analysis::suite_hooks::class_paths(&project);
    let mut suites: HashMap<String, bool> = HashMap::new();
    for item in items.iter_mut() {
        item.suite = *suites
            .entry(item.display_script.clone())
            .or_insert_with(|| {
                gdtest_analysis::suite_hooks::has_suite_hooks(
                    &item.display_script,
                    &project,
                    &classes,
                )
            });
        let groups = by_file
            .entry(item.display_script.clone())
            .or_insert_with(|| {
                let mut names = Vec::new();
                if let Ok(path) = gdtest_analysis::res_to_abs(&item.display_script, &project)
                    && let Ok(source) = std::fs::read(&path)
                {
                    names = gdtest_analysis::file_groups(&source);
                }
                let rel = item.display_script.trim_start_matches("res://");
                for (name, globs) in &configured {
                    if !names.contains(name)
                        && globs.iter().any(|g| gdtest_analysis::glob_match(g, rel))
                    {
                        names.push(name.clone());
                    }
                }
                names
                    .into_iter()
                    .map(|n| {
                        interned
                            .entry(n.clone())
                            .or_insert_with(|| n.into())
                            .clone()
                    })
                    .collect()
            })
            .clone();
        item.groups = groups;
    }
    Ok(())
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum PoolEvent {
    TestStart {
        worker: usize,
        file: String,
        name: String,
    },
    TestPass {
        worker: usize,
        file: String,
        name: String,
        us: u64,
    },
    TestFail {
        worker: usize,
        file: String,
        name: String,
        us: u64,
        failures: Vec<String>,
        /// Where each failure happened, when the harness says.
        details: Vec<crate::protocol::FailureDetail>,
    },
    TestError {
        worker: usize,
        file: String,
        name: String,
        message: String,
    },
    TestPending {
        worker: usize,
        file: String,
        name: String,
        message: String,
    },
    TestSkip {
        worker: usize,
        file: String,
        name: String,
        message: String,
    },
    WorkerCrashed {
        worker: usize,
        current_file: Option<String>,
        message: String,
    },
    StderrNoise {
        worker: usize,
        line: String,
    },
    /// What a test of `file` used while it ran: recorded for test impact
    /// analysis, not reported.
    Uses {
        file: String,
        paths: Vec<String>,
    },
    /// A test that failed, then passed when retried: sent just before its
    /// `TestPass`.
    Flaky {
        file: String,
        name: String,
        /// How many runs failed before the one that passed.
        failed_runs: u32,
    },
}

/// How aggressively the pool recycles workers between tests.
///
/// `File` (default) keeps a worker alive across every test it picks up — fast,
/// matches the M2 behaviour, but autoload mutations and `Engine.set_meta` calls
/// leak from one test to the next.
///
/// `Test` shuts the worker down after every test result and spawns a fresh
/// Godot for the next one. Slow (~150–300 ms startup × N tests) but each test
/// runs in a clean process. Use it for autoload-heavy suites (`GameClock` etc.)
/// where state leak would otherwise cascade failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IsolationMode {
    File,
    Test,
}

pub struct PoolOptions {
    pub jobs: usize,
    pub cfg: Config,
    pub reporter: Reporter,
    pub isolation: IsolationMode,
    /// Per-test timeout in milliseconds. A test that doesn't produce a result
    /// event within this window is reported as an error, and cancelled; its
    /// worker is respawned only when it doesn't end within `CANCEL_GRACE`.
    pub timeout_ms: u64,
    /// Stop dispatching new tests after the first failure or error.
    pub fail_fast: bool,
    /// Print a warning when a test exceeds this duration without killing it.
    /// `None` disables the warning tier.
    pub timeout_warn_ms: Option<u64>,
    /// Number of times to re-run a failing or erroring test before reporting
    /// the failure. `0` means no retries (report on first failure). Timeouts
    /// and crashes are not retried — only TestFail / TestError outcomes are.
    pub retries: u32,
}

pub async fn run(mut items: Vec<TestItem>, opts: PoolOptions) -> Result<(Summary, Vec<PoolEvent>)> {
    let PoolOptions {
        jobs,
        cfg,
        mut reporter,
        isolation,
        timeout_ms,
        fail_fast,
        timeout_warn_ms,
        retries,
    } = opts;

    let mut summary = Summary::default();
    let mut event_log: Vec<PoolEvent> = Vec::new();
    let mut uses: std::collections::HashMap<String, std::collections::BTreeSet<String>> =
        std::collections::HashMap::new();

    // Queue stores (item, retries_remaining) so each item carries its own
    // retry budget without a shared map.
    let total = items.len() as u32;
    reporter.set_total(total);
    assign_groups(&mut items, &cfg.project_path)?;
    let queue = Arc::new(Mutex::new(Queue {
        items: items.into_iter().map(|it| (it, retries)).collect(),
        budget: retries,
        ..Queue::default()
    }));
    let freed = Arc::new(Notify::new());
    let cancel = Arc::new(AtomicBool::new(false));
    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel::<PoolEvent>();

    let cancel_sig = cancel.clone();
    // Held until the end of run() so it doesn't outlive a single pool
    // iteration. Without the abort, every watch-mode iteration would
    // leave a SIGINT handler running forever, and Ctrl-C would print
    // the same message N times (once per accumulated handler).
    let sigint_task = tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            cancel_sig.store(true, Ordering::SeqCst);
            eprintln!("\ngdtest: SIGINT received, finishing in-flight tests...");
        }
    });

    let mut worker_tasks = Vec::with_capacity(jobs);
    for id in 0..jobs {
        let queue = queue.clone();
        let freed = freed.clone();
        let cfg = cfg.clone();
        let cancel = cancel.clone();
        let ev_tx = ev_tx.clone();
        worker_tasks.push(tokio::spawn(async move {
            worker_loop(
                id,
                cfg,
                queue.clone(),
                freed.clone(),
                cancel,
                ev_tx,
                isolation,
                timeout_ms,
                timeout_warn_ms,
            )
            .await;
            // A worker that stopped early leaves its files to the others.
            queue.lock().await.drop_worker(id);
            freed.notify_waiters();
        }));
    }
    drop(ev_tx);

    // Ticker drives the spinner animation in PrettyReporter.
    // Starts 80 ms after pool launch so the first draw is a real event.
    let tick_start = tokio::time::Instant::now() + Duration::from_millis(80);
    let mut ticker = tokio::time::interval_at(tick_start, Duration::from_millis(80));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            ev = ev_rx.recv() => {
                match ev {
                    Some(PoolEvent::Uses { file, paths }) => {
                        uses.entry(file).or_default().extend(paths);
                    }
                    Some(ev) => {
                        reporter.on_event(&ev);
                        summary.apply(&ev);
                        if fail_fast
                            && matches!(ev, PoolEvent::TestFail { .. } | PoolEvent::TestError { .. })
                        {
                            cancel.store(true, Ordering::SeqCst);
                        }
                        if matches!(
                            ev,
                            PoolEvent::TestPass { .. }
                                | PoolEvent::TestFail { .. }
                                | PoolEvent::TestError { .. }
                                | PoolEvent::TestPending { .. }
                                | PoolEvent::TestSkip { .. }
                        ) {
                            event_log.push(ev);
                        }
                    }
                    None => break,
                }
            }
            _ = ticker.tick() => {
                reporter.tick();
            }
        }
    }
    reporter.finish(&summary);
    if !uses.is_empty() {
        let project = std::path::Path::new(&cfg.project_path);
        if let Err(e) = gdtest_analysis::deps::record_uses(project, &uses) {
            eprintln!("gdtest: could not save what the tests used: {e:#}");
        }
    }

    for t in worker_tasks {
        let _ = t.await;
    }
    sigint_task.abort();
    Ok((summary, event_log))
}

#[allow(clippy::too_many_arguments)]
async fn worker_loop(
    id: usize,
    cfg: Config,
    queue: Arc<Mutex<Queue>>,
    freed: Arc<Notify>,
    cancel: Arc<AtomicBool>,
    ev_tx: mpsc::UnboundedSender<PoolEvent>,
    _default_isolation: IsolationMode,
    timeout_ms: u64,
    timeout_warn_ms: Option<u64>,
) {
    let mut worker = match start_worker(&cfg, "initial").await {
        Ok(w) => w,
        Err(message) => {
            let _ = ev_tx.send(PoolEvent::WorkerCrashed {
                worker: id,
                current_file: None,
                message,
            });
            return;
        }
    };
    let mut stderr_rx = worker.stderr.take().expect("worker stderr channel");

    loop {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        let entry = loop {
            // Created before looking, so a release in between still wakes it.
            let notified = freed.notified();
            let next = queue.lock().await.take(id);
            match next {
                Next::Item(item, retries) => break Some((item, retries)),
                Next::Empty => break None,
                Next::Blocked => {}
                Next::EndSuite(file) => {
                    if !end_suite(&mut worker, &file, timeout_ms).await {
                        if !try_respawn(&mut worker, &cfg, id, &ev_tx).await {
                            return;
                        }
                        stderr_rx = worker.stderr.take().expect("worker stderr channel");
                    }
                    queue.lock().await.end_suite(&file);
                    freed.notify_waiters();
                    continue;
                }
            }
            if cancel.load(Ordering::SeqCst) {
                break None;
            }
            notified.await;
        };
        let Some((item, retries_left)) = entry else {
            break;
        };

        if let Err(e) = worker
            .send(&Command::RunTest {
                script: item.script.clone(),
                func: item.func.clone(),
            })
            .await
        {
            let _ = ev_tx.send(PoolEvent::WorkerCrashed {
                worker: id,
                current_file: Some(item.display_script.clone()),
                message: format!("send RunTest: {e}"),
            });
            release(&queue, &freed, &item).await;
            queue.lock().await.items.push_front((item, retries_left));
            if !try_respawn(&mut worker, &cfg, id, &ev_tx).await {
                return;
            }
            stderr_rx = worker.stderr.take().expect("worker stderr channel");
            continue;
        }

        let (crashed, maybe_result, new_rx) = run_one_test(
            id,
            &mut worker,
            &item,
            stderr_rx,
            &ev_tx,
            timeout_ms,
            timeout_warn_ms,
        )
        .await;
        stderr_rx = new_rx;
        let had_result = maybe_result.is_some();
        release(&queue, &freed, &item).await;

        if let Some(result) = maybe_result {
            // Test completed normally. Check retry eligibility:
            // only TestFail / TestError are retried, not Pending / Skip / Pass.
            let item_isolation = item.isolation;
            let retryable = retries_left > 0
                && matches!(
                    result,
                    PoolEvent::TestFail { .. } | PoolEvent::TestError { .. }
                );
            if retryable {
                eprintln!(
                    "[gdtest] retrying {} :: {} ({} retries left)",
                    item.display_script,
                    item.func,
                    retries_left - 1,
                );
                queue
                    .lock()
                    .await
                    .items
                    .push_front((item, retries_left - 1));
                if item_isolation == IsolationMode::Test {
                    if !try_respawn(&mut worker, &cfg, id, &ev_tx).await {
                        return;
                    }
                    stderr_rx = worker.stderr.take().expect("worker stderr channel");
                }
                continue;
            }
            if let PoolEvent::TestPass { file, name, .. } = &result {
                let budget = queue.lock().await.budget;
                if retries_left < budget {
                    let _ = ev_tx.send(PoolEvent::Flaky {
                        file: file.clone(),
                        name: name.clone(),
                        failed_runs: budget - retries_left,
                    });
                }
            }
            let _ = ev_tx.send(result);
        }

        if crashed {
            // Only re-enqueue on a true infrastructure crash (stdout closed mid-test, not a timeout).
            // Timeouts return had_result=true so they use the normal retries budget above.
            if !had_result {
                queue.lock().await.items.push_front((item, retries_left));
            }
            if !try_respawn(&mut worker, &cfg, id, &ev_tx).await {
                return;
            }
            stderr_rx = worker.stderr.take().expect("worker stderr channel");
            continue;
        }

        // In --isolation=test, force a worker recycle after every
        // test. The old worker's Child has kill_on_drop=true so swapping
        // worker via try_respawn drops the previous instance and Godot
        // exits. We don't bother sending Shutdown first: the kill is
        // immediate and the test result has already been emitted.
        if item.isolation == IsolationMode::Test {
            if !try_respawn(&mut worker, &cfg, id, &ev_tx).await {
                return;
            }
            stderr_rx = worker.stderr.take().expect("worker stderr channel");
        }
    }

    drop(stderr_rx);
    let _ = worker.shutdown().await;
}

/// Have the worker run the `after_all` of `file` now. False when it did not
/// answer within `timeout_ms`, or died: it must then be restarted.
async fn end_suite(worker: &mut Worker, file: &str, timeout_ms: u64) -> bool {
    if worker.send(&Command::EndSuite).await.is_err() {
        return false;
    }
    let ended = tokio::time::timeout(
        Duration::from_millis(timeout_ms),
        worker.wait_for(|ev| matches!(ev, Event::SuiteEnded)),
    )
    .await;
    if !matches!(ended, Ok(Ok(_))) {
        eprintln!(
            "gdtest: the after_all of {file} did not end within {timeout_ms}ms; restarting its worker"
        );
        return false;
    }
    true
}

/// Drops from `runtime_errors` one stderr line per script error the test
/// expected. A line still to come is no error of the test either: the pool
/// only counts the lines seen before the result.
fn drop_expected_errors(runtime_errors: &mut Vec<String>, expected: &mut Vec<String>) {
    for message in expected.drain(..) {
        if let Some(i) = runtime_errors
            .iter()
            .position(|line| line.contains(&message))
        {
            runtime_errors.remove(i);
        }
    }
}

/// Drive one RunTest round-trip.
///
/// Returns `(crashed, result, stderr_rx)`:
/// - `crashed` — true when the worker process died and must be respawned.
/// - `result` — `Some(event)` when the test completed normally (not yet sent
///   to the reporter channel — caller decides to emit or retry); `None` when
///   the worker crashed/timed-out (crash events already sent directly).
async fn run_one_test(
    id: usize,
    worker: &mut Worker,
    item: &TestItem,
    mut stderr_rx: mpsc::UnboundedReceiver<String>,
    ev_tx: &mpsc::UnboundedSender<PoolEvent>,
    timeout_ms: u64,
    timeout_warn_ms: Option<u64>,
) -> (bool, Option<PoolEvent>, mpsc::UnboundedReceiver<String>) {
    let mut runtime_errors: Vec<String> = Vec::new();
    let mut pre_start_errors: Vec<String> = Vec::new();
    // Script errors the test expected: their stderr lines are not its errors.
    let mut expected_errors: Vec<String> = Vec::new();
    let mut saw_start = false;
    let now = tokio::time::Instant::now();
    let mut deadline = now + Duration::from_millis(timeout_ms);
    // Set once the test went past its limit and the worker was told to cancel
    // it: what it reports from then on is dropped for the timeout error.
    let mut cancelled = false;
    let timed_out = || PoolEvent::TestError {
        worker: id,
        file: item.display_script.clone(),
        name: item.func.clone(),
        message: format!("timed out after {timeout_ms}ms, the limit for a test (--timeout)"),
    };
    let warn_deadline = timeout_warn_ms.map(|ms| now + Duration::from_millis(ms));
    let mut warn_fired = false;
    // Once the stderr reader is gone, `recv()` returns `None` at once on every
    // poll: listening further would spin this biased loop and starve the deadline.
    let mut stderr_open = true;

    loop {
        tokio::select! {
            biased;
            ev_result = worker.next_event() => {
                match ev_result {
                    Ok(Event::TestStart { name }) => {
                        saw_start = true;
                        let _ = ev_tx.send(PoolEvent::TestStart {
                            worker: id,
                            file: item.display_script.clone(),
                            name,
                        });
                    }
                    Ok(Event::TestPass { name, us }) => {
                        drop_expected_errors(&mut runtime_errors, &mut expected_errors);
                        let ev = if runtime_errors.is_empty() {
                            PoolEvent::TestPass { worker: id, file: item.display_script.clone(), name: name.clone(), us }
                        } else {
                            let msg = format!(
                                "passed expectations but observed {} runtime error(s): {}",
                                runtime_errors.len(),
                                runtime_errors.join(" | "),
                            );
                            PoolEvent::TestError { worker: id, file: item.display_script.clone(), name: name.clone(), message: msg }
                        };
                        // Parameterized case result: forward and keep looping.
                        if cancelled {
                            if !name.contains('[') {
                                return (false, Some(timed_out()), stderr_rx);
                            }
                        } else if name.contains('[') {
                            let _ = ev_tx.send(ev);
                            runtime_errors.clear();
                        } else {
                            return (false, Some(ev), stderr_rx);
                        }
                    }
                    Ok(Event::TestFail { name, us, mut failures, details }) => {
                        drop_expected_errors(&mut runtime_errors, &mut expected_errors);
                        for e in runtime_errors.drain(..) {
                            failures.push(format!("runtime error: {e}"));
                        }
                        let ev = PoolEvent::TestFail {
                            worker: id, file: item.display_script.clone(), name: name.clone(), us, failures,
                            details,
                        };
                        // Parameterized case result: forward and keep looping.
                        if cancelled {
                            if !name.contains('[') {
                                return (false, Some(timed_out()), stderr_rx);
                            }
                        } else if name.contains('[') {
                            let _ = ev_tx.send(ev);
                        } else {
                            return (false, Some(ev), stderr_rx);
                        }
                    }
                    Ok(Event::TestError { name, message }) => {
                        let mut stderr_context: Vec<String> = Vec::new();
                        stderr_context.extend(pre_start_errors.iter().cloned());
                        stderr_context.extend(runtime_errors.iter().cloned());
                        let message = if stderr_context.is_empty() {
                            message
                        } else {
                            format!("{message} (stderr: {})", stderr_context.join(" | "))
                        };
                        let ev = PoolEvent::TestError {
                            worker: id, file: item.display_script.clone(), name: name.clone(), message,
                        };
                        // Parameterized case result: forward and keep looping.
                        if cancelled {
                            if !name.contains('[') {
                                return (false, Some(timed_out()), stderr_rx);
                            }
                        } else if name.contains('[') {
                            let _ = ev_tx.send(ev);
                        } else {
                            return (false, Some(ev), stderr_rx);
                        }
                    }
                    Ok(Event::TestPending { name, message }) => {
                        if cancelled {
                            return (false, Some(timed_out()), stderr_rx);
                        }
                        let ev = PoolEvent::TestPending {
                            worker: id, file: item.display_script.clone(), name, message,
                        };
                        return (false, Some(ev), stderr_rx);
                    }
                    Ok(Event::TestSkip { name, message }) => {
                        if cancelled {
                            return (false, Some(timed_out()), stderr_rx);
                        }
                        let ev = PoolEvent::TestSkip {
                            worker: id, file: item.display_script.clone(), name, message,
                        };
                        return (false, Some(ev), stderr_rx);
                    }
                    // Parameterized batch: individual case results are forwarded
                    // directly; TestBatchDone signals the RunTest is complete.
                    Ok(Event::TestBatchDone) => {
                        return (false, cancelled.then(timed_out), stderr_rx);
                    }
                    Ok(Event::ExpectedErrors { messages }) => {
                        expected_errors.extend(messages);
                    }
                    Ok(Event::Uses { paths }) => {
                        let _ = ev_tx.send(PoolEvent::Uses {
                            file: item.display_script.clone(),
                            paths,
                        });
                    }
                    Ok(_) => {}
                    Err(e) => {
                        let status = exit_note(worker).await;
                        let name = if saw_start { item.func.clone() } else {
                            format!("{} (before TestStart)", item.func)
                        };
                        let mut stderr_context: Vec<String> = Vec::new();
                        stderr_context.extend(pre_start_errors.iter().cloned());
                        stderr_context.extend(runtime_errors.iter().cloned());
                        let msg = if stderr_context.is_empty() {
                            format!("worker crashed during test: {e}{status}")
                        } else {
                            format!(
                                "worker crashed during test (stderr: {}): {e}{status}",
                                stderr_context.join(" | "),
                            )
                        };
                        // Crash events sent directly — not subject to retry.
                        let _ = ev_tx.send(PoolEvent::TestError {
                            worker: id, file: item.display_script.clone(), name, message: msg,
                        });
                        let _ = ev_tx.send(PoolEvent::WorkerCrashed {
                            worker: id,
                            current_file: Some(item.display_script.clone()),
                            message: format!("stdout closed mid-test: {e}{status}"),
                        });
                        return (true, None, stderr_rx);
                    }
                }
            }
            maybe_line = stderr_rx.recv(), if stderr_open => {
                if maybe_line.is_none() {
                    stderr_open = false;
                }
                if let Some(line) = maybe_line {
                    if line.contains(SCRIPT_ERROR_MARKER) {
                        if saw_start {
                            push_recent_line(&mut runtime_errors, line.trim().to_string());
                        } else {
                            push_recent_line(&mut pre_start_errors, line.trim().to_string());
                        }
                    }
                    let _ = ev_tx.send(PoolEvent::StderrNoise {
                        worker: id, line,
                    });
                }
            }
            _ = async {
                match (warn_deadline, warn_fired) {
                    (Some(d), false) => tokio::time::sleep_until(d).await,
                    _ => std::future::pending::<()>().await,
                }
            } => {
                warn_fired = true;
                eprintln!(
                    "[gdtest] slow test: {} :: {} (>{}ms)",
                    item.display_script, item.func,
                    timeout_warn_ms.unwrap_or(0),
                );
            }
            _ = tokio::time::sleep_until(deadline) => {
                // Past the limit, the worker is first asked to cancel the
                // test: its waits return at once, the test ends, and the
                // worker takes the next one. Restarting Godot costs seconds.
                if !cancelled && worker.send(&Command::Cancel).await.is_ok() {
                    cancelled = true;
                    deadline = tokio::time::Instant::now() + CANCEL_GRACE;
                    continue;
                }
                // Still running: it awaits something no wait of the harness
                // stops (`await some_signal`), or never awaits at all. The
                // worker restarts (crashed=true), though it didn't crash, so
                // it's no WorkerCrashed: the test's error says what happened.
                //
                // Returned as a result (not a crash re-enqueue) so the normal
                // retries budget applies. The item is NOT silently re-queued.
                return (true, Some(timed_out()), stderr_rx);
            }
        }
    }
}

/// How long a test told to cancel has to end before its worker is restarted.
const CANCEL_GRACE: Duration = Duration::from_millis(2000);

async fn try_respawn(
    worker: &mut Worker,
    cfg: &Config,
    id: usize,
    ev_tx: &mpsc::UnboundedSender<PoolEvent>,
) -> bool {
    match start_worker(cfg, "respawn").await {
        Ok(w) => {
            *worker = w;
            true
        }
        Err(message) => {
            let _ = ev_tx.send(PoolEvent::WorkerCrashed {
                worker: id,
                current_file: None,
                message,
            });
            false
        }
    }
}

/// How many times a worker is started before giving up on it.
const START_ATTEMPTS: u32 = 3;

/// Starts a worker and waits until it's ready for tests.
///
/// On Windows a system DLL sometimes fails to load while Godot starts (about
/// one start in 500, exit code 0xc06d007f), before it prints or logs anything.
/// Such a Godot is started again: no test ran, and the project isn't to blame.
async fn start_worker(cfg: &Config, phase: &str) -> Result<Worker, String> {
    let mut attempt = 1;
    loop {
        let mut worker = Worker::spawn(cfg).map_err(|e| match phase {
            "initial" => format!("spawn failed: {e}"),
            _ => format!("{phase} failed: {e}"),
        })?;
        let mut stderr_rx = worker.stderr.take().expect("worker stderr channel");
        let ready =
            wait_for_ready(&mut worker, &mut stderr_rx, Duration::from_secs(30), phase).await;
        match ready {
            Ok(()) => {
                worker.stderr = Some(stderr_rx);
                return Ok(worker);
            }
            Err(NotReady { died: true, .. }) if !worker.printed && attempt < START_ATTEMPTS => {
                attempt += 1;
            }
            Err(failure) => return Err(failure.message),
        }
    }
}

/// Why a worker isn't ready for tests.
struct NotReady {
    message: String,
    /// Godot ended by itself.
    died: bool,
}

async fn wait_for_ready(
    worker: &mut Worker,
    stderr_rx: &mut mpsc::UnboundedReceiver<String>,
    timeout: Duration,
    phase: &str,
) -> Result<(), NotReady> {
    let deadline = tokio::time::Instant::now() + timeout;
    let mut startup_stderr: Vec<String> = Vec::new();
    let not_ready = |died, reason: String, startup_stderr: &[String], worker: &Worker| {
        worker
            .log_guard
            .keep
            .store(true, std::sync::atomic::Ordering::Relaxed);
        NotReady {
            message: format_ready_failure(reason, startup_stderr, worker.log_path.as_deref()),
            died,
        }
    };
    // A closed stderr channel is ready at once on every poll: stop listening to it.
    let mut stderr_open = true;
    loop {
        tokio::select! {
            ev = worker.next_event() => {
                match ev {
                    Ok(Event::Ready { harness_version, godot_version }) => {
                        if let Err(e) = crate::compat::check_harness_version(harness_version.as_deref()) {
                            return Err(not_ready(false, e.to_string(), &startup_stderr, worker));
                        }
                        if let Err(e) = crate::compat::check_godot_version(godot_version.as_deref()) {
                            return Err(not_ready(false, e.to_string(), &startup_stderr, worker));
                        }
                        return Ok(());
                    }
                    Ok(_) => {}
                    Err(e) => {
                        let status = exit_note(worker).await;
                        return Err(not_ready(true, format!("{phase} Ready never arrived: {e}{status}"), &startup_stderr, worker));
                    }
                }
            }
            maybe_line = stderr_rx.recv(), if stderr_open => {
                if maybe_line.is_none() {
                    stderr_open = false;
                }
                if let Some(line) = maybe_line {
                    push_recent_line(&mut startup_stderr, line.trim().to_string());
                }
            }
            _ = tokio::time::sleep_until(deadline) => {
                return Err(not_ready(false, format!(
                        "{phase} Ready timed out after {}s (Godot worker hung during startup)",
                        timeout.as_secs()
                    ), &startup_stderr, worker));
            }
        }
    }
}

/// How the worker's Godot ended, to add to the error its closed stdout gave.
async fn exit_note(worker: &mut Worker) -> String {
    match worker.exit_status().await {
        Some(status) => format!(" (Godot ended with {status})"),
        None => " (Godot still runs)".to_string(),
    }
}

fn push_recent_line(lines: &mut Vec<String>, line: String) {
    if line.is_empty() {
        return;
    }
    if lines.len() == MAX_DIAGNOSTIC_LINES {
        lines.remove(0);
    }
    lines.push(line);
}

fn format_ready_failure(
    base: String,
    startup_stderr: &[String],
    log_path: Option<&std::path::Path>,
) -> String {
    let mut parts: Vec<String> = vec![base];
    if !startup_stderr.is_empty() {
        parts.push(format!("recent stderr: {}", startup_stderr.join(" | ")));
    }
    if let Some(path) = log_path {
        parts.push(format!("godot log: {}", path.display()));
    }
    parts.join(" | ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worker::DisplayMode;

    fn grouped(func: &str, groups: &[&str]) -> (TestItem, u32) {
        let mut item = TestItem::new("res://t.gd".into(), func.into(), IsolationMode::File);
        item.groups = groups.iter().map(|g| Arc::from(*g)).collect();
        (item, 0)
    }

    fn taken(q: &mut Queue) -> Option<String> {
        taken_by(q, 0)
    }

    fn taken_by(q: &mut Queue, worker: usize) -> Option<String> {
        match q.take(worker) {
            Next::Item(item, _) => Some(item.func),
            Next::EndSuite(file) => Some(format!("<end {file}>")),
            Next::Blocked => None,
            Next::Empty => Some("<empty>".into()),
        }
    }

    fn in_file(file: &str, func: &str, suite: bool, groups: &[&str]) -> (TestItem, u32) {
        let (mut item, r) = grouped(func, groups);
        item.display_script = file.into();
        item.suite = suite;
        (item, r)
    }

    #[test]
    fn a_file_with_suite_hooks_runs_on_one_worker() {
        let mut q = Queue {
            items: [
                in_file("res://s.gd", "s1", true, &["g"]),
                in_file("res://s.gd", "s2", true, &["g"]),
                in_file("res://p.gd", "p1", false, &[]),
                in_file("res://o.gd", "o1", false, &["g"]),
            ]
            .into(),
            ..Queue::default()
        };
        assert_eq!(taken_by(&mut q, 0).as_deref(), Some("s1"));
        // Worker 1 may not take s2, nor o1 while s.gd holds g.
        assert_eq!(taken_by(&mut q, 1).as_deref(), Some("p1"));
        assert_eq!(taken_by(&mut q, 1), None);
        // The group stays held between the file's tests.
        let (s1, _) = in_file("res://s.gd", "s1", true, &["g"]);
        q.release(&s1);
        assert_eq!(taken_by(&mut q, 1), None);
        assert_eq!(taken_by(&mut q, 0).as_deref(), Some("s2"));
        assert_eq!(taken_by(&mut q, 0).as_deref(), Some("<end res://s.gd>"));
        q.end_suite("res://s.gd");
        assert_eq!(taken_by(&mut q, 1).as_deref(), Some("o1"));
        assert_eq!(taken_by(&mut q, 0).as_deref(), Some("<empty>"));
    }

    #[test]
    fn a_stopped_worker_leaves_its_file_to_the_others() {
        let mut q = Queue {
            items: [
                in_file("res://s.gd", "s1", true, &[]),
                in_file("res://s.gd", "s2", true, &[]),
            ]
            .into(),
            ..Queue::default()
        };
        assert_eq!(taken_by(&mut q, 0).as_deref(), Some("s1"));
        assert_eq!(taken_by(&mut q, 1), None);
        q.drop_worker(0);
        assert_eq!(taken_by(&mut q, 1).as_deref(), Some("s2"));
    }

    #[test]
    fn a_test_waits_while_its_group_is_held() {
        let mut q = Queue {
            items: [
                grouped("a1", &["npc"]),
                grouped("a2", &["npc"]),
                grouped("free", &[]),
                grouped("both", &["npc", "save"]),
                grouped("s1", &["save"]),
            ]
            .into(),
            ..Queue::default()
        };
        assert_eq!(taken(&mut q).as_deref(), Some("a1"));
        // a2 and both wait for npc; the others go past them.
        assert_eq!(taken(&mut q).as_deref(), Some("free"));
        assert_eq!(taken(&mut q).as_deref(), Some("s1"));
        assert_eq!(taken(&mut q), None);

        let (a1, _) = grouped("a1", &["npc"]);
        q.release(&a1);
        assert_eq!(taken(&mut q).as_deref(), Some("a2"));
        q.release(&a1);
        // both needs save too, which s1 still holds.
        assert_eq!(taken(&mut q), None);
        let (s1, _) = grouped("s1", &["save"]);
        q.release(&s1);
        assert_eq!(taken(&mut q).as_deref(), Some("both"));
        assert_eq!(taken(&mut q).as_deref(), Some("<empty>"));
    }

    /// A stand-in for Godot whose first `deaths` starts end before it's ready,
    /// after a banner when `banner`. Each start adds a line to `starts`.
    fn fake_godot(name: &str, deaths: u32, banner: bool) -> (Config, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("gdtest-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ready = format!(
            r#"GDTEST_OUT:{{"event":"ready","godot_version":"4.7.0","harness_version":"{}"}}"#,
            env!("CARGO_PKG_VERSION")
        );
        let banner = if banner { "echo Godot Engine" } else { "" };
        let (file, body) = if cfg!(windows) {
            (
                "godot.cmd",
                format!(
                    r#"@echo off
cd /d "%~dp0"
{banner}
echo x>> starts
for /f %%c in ('%SystemRoot%\System32\find.exe /c "x" ^< starts') do if %%c LEQ {deaths} exit 5
echo {ready}
"#
                ),
            )
        } else {
            (
                "godot.sh",
                format!(
                    r#"#!/bin/sh
cd "$(dirname "$0")"
{banner}
echo x >> starts
[ "$(wc -l < starts)" -le {deaths} ] && exit 5
echo '{ready}'
"#
                ),
            )
        };
        let exe = dir.join(file);
        std::fs::write(&exe, body).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let cfg = Config {
            godot_exe: exe.display().to_string(),
            project_path: dir.display().to_string(),
            harness: "addons/gdtest/gdtest_worker.gd".to_string(),
            display_mode: DisplayMode::Headless,
            update_snapshots: false,
            seed: None,
            plugins: Vec::new(),
        };
        (cfg, dir)
    }

    fn starts(dir: &std::path::Path) -> usize {
        let starts = std::fs::read_to_string(dir.join("starts")).unwrap();
        let _ = std::fs::remove_dir_all(dir);
        starts.lines().count()
    }

    #[tokio::test]
    async fn a_godot_that_ends_before_it_prints_is_started_again() {
        let (cfg, dir) = fake_godot("start-again", 2, false);
        let worker = start_worker(&cfg, "respawn").await;
        assert!(worker.is_ok(), "{:?}", worker.err());
        assert_eq!(starts(&dir), 3);
    }

    #[tokio::test]
    async fn a_godot_that_never_starts_is_reported_with_its_exit_code() {
        let (cfg, dir) = fake_godot("never-starts", 9, false);
        let message = start_worker(&cfg, "respawn").await.err().unwrap();
        assert!(message.contains("respawn Ready never arrived"), "{message}");
        assert!(message.contains("(Godot ended with exit"), "{message}");
        assert!(message.contains(": 5)"), "{message}");
        assert_eq!(starts(&dir), START_ATTEMPTS as usize);
    }

    #[tokio::test]
    async fn a_project_that_fails_to_load_is_not_started_again() {
        let (cfg, dir) = fake_godot("broken-project", 9, true);
        assert!(start_worker(&cfg, "initial").await.is_err());
        assert_eq!(starts(&dir), 1);
    }
}
