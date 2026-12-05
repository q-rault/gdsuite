//! `gdsuite lsp`: a language server, for VS Code, Rider, Neovim and the other
//! editors that speak LSP.
//!
//! It shows in the editor what the Godot addon's Problems dock lists: lint
//! problems as you type, and compile errors after a save. It also formats a
//! script. Each is a gdsuite command run as its own process, with the
//! project's settings, as the Godot addon runs them: `lint --input - --as`,
//! `fmt --input -`, `dependents` and `compile --report json`.
//!
//! It completes, navigates and explains nothing: Godot's own GDScript
//! language server does that, and an editor can use both. Its problems carry
//! the source `gdsuite`, to tell them from Godot's.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{self, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::{Value, json};

/// Time without typing before the script being edited is linted, as in the
/// Godot addon.
const LINT_DELAY: Duration = Duration::from_millis(300);
/// The most files compiled by name after a save; past it, the whole project
/// is compiled. As in the Godot addon, for the command's length.
const MOST_COMPILED_BY_NAME: usize = 400;
/// After a save, the whole project is compiled instead of what the save
/// affects when that is more than this share of it, as in the Godot addon.
const WHOLE_PROJECT_SHARE: f64 = 0.5;

const SOURCE: &str = "gdsuite";

/// Runs the language server until the editor ends it.
pub fn run() -> Result<()> {
    let gdsuite = std::env::current_exe().context("failed to find the gdsuite program")?;
    let (events, receiver) = mpsc::channel();
    let reader_events = events.clone();
    std::thread::spawn(move || {
        let mut input = BufReader::new(std::io::stdin().lock());
        loop {
            match read_message(&mut input) {
                Ok(Some(message)) => {
                    if reader_events.send(Event::Message(message)).is_err() {
                        return;
                    }
                }
                Ok(None) => {
                    let _ = reader_events.send(Event::Closed);
                    return;
                }
                Err(error) => {
                    eprintln!("gdsuite lsp: {error:#}");
                    let _ = reader_events.send(Event::Closed);
                    return;
                }
            }
        }
    });
    let mut server = Server::new(gdsuite, events);
    loop {
        let timeout = server
            .next_lint()
            .map(|due| due.saturating_duration_since(Instant::now()))
            .unwrap_or(Duration::from_secs(3600));
        match receiver.recv_timeout(timeout) {
            Ok(Event::Message(message)) => {
                if server.handle(message)? == Flow::Exit {
                    return Ok(());
                }
            }
            Ok(Event::Compiled(result)) => server.compiled(result)?,
            Ok(Event::Closed) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => {}
        }
        server.lint_due()?;
    }
}

enum Event {
    Message(Value),
    Compiled(CompileResult),
    /// The editor closed the server's standard input.
    Closed,
}

#[derive(PartialEq, Eq)]
enum Flow {
    Continue,
    Exit,
}

/// What the editor asks for, in `initializationOptions` or the `gdsuite`
/// section of its settings. A project's `gdsuite.toml` can still turn a
/// check off.
#[derive(Debug, Clone)]
struct Settings {
    lint_on_type: bool,
    compile_on_save: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lint_on_type: true,
            compile_on_save: true,
        }
    }
}

impl Settings {
    fn update(&mut self, value: &Value) {
        if let Some(on) = value.get("lintOnType").and_then(Value::as_bool) {
            self.lint_on_type = on;
        }
        if let Some(on) = value.get("compileOnSave").and_then(Value::as_bool) {
            self.compile_on_save = on;
        }
    }
}

/// A script open in the editor.
struct Document {
    root: PathBuf,
    /// The script's path from the project's root, with `/`.
    relative: String,
    text: String,
}

/// A problem a tool reported, as `lint --report json` and `compile --report
/// json` give it.
#[derive(Debug, Clone, Deserialize)]
struct Finding {
    file: String,
    /// From 1; 0 when the problem is about the whole file.
    #[serde(default)]
    line: usize,
    /// From 1, in characters; 0 or 1 when the tool reports lines only.
    #[serde(default)]
    column: usize,
    #[serde(default = "error_severity")]
    severity: String,
    message: String,
    #[serde(default)]
    rule: Option<String>,
    /// The tool reports lines only: the compile check.
    #[serde(skip)]
    whole_line: bool,
}

fn error_severity() -> String {
    "error".to_string()
}

#[derive(Debug, Deserialize)]
struct Report {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    findings: Vec<Finding>,
    #[serde(default)]
    skipped: Vec<Skipped>,
    #[serde(default)]
    stderr: Vec<String>,
}

/// A script gdtidy could not lint: its syntax error.
#[derive(Debug, Deserialize)]
struct Skipped {
    file: String,
    line: usize,
    column: usize,
    reason: String,
    message: String,
}

struct CompileResult {
    root: PathBuf,
    /// The files compiled, from the project's root; `None` for the whole
    /// project.
    files: Option<Vec<String>>,
    /// The problems found, or why the compile check could not run.
    outcome: std::result::Result<Vec<Finding>, String>,
}

/// A project's compile check: whether one is running, and what to compile
/// once it ends.
#[derive(Default)]
struct CompileState {
    running: bool,
    /// Saved while a compile check ran: compiled once it ends.
    again: BTreeSet<String>,
    /// The problems of the last compile check, by file.
    findings: BTreeMap<String, Vec<Finding>>,
}

struct Server {
    gdsuite: PathBuf,
    events: Sender<Event>,
    settings: Settings,
    shutdown: bool,
    documents: HashMap<String, Document>,
    /// The documents to lint, and when.
    to_lint: HashMap<String, Instant>,
    lint_diagnostics: HashMap<String, Vec<Value>>,
    compiles: HashMap<PathBuf, CompileState>,
    /// Messages shown to the user, to show each once.
    shown: HashSet<String>,
}

impl Server {
    fn new(gdsuite: PathBuf, events: Sender<Event>) -> Self {
        Self {
            gdsuite,
            events,
            settings: Settings::default(),
            shutdown: false,
            documents: HashMap::new(),
            to_lint: HashMap::new(),
            lint_diagnostics: HashMap::new(),
            compiles: HashMap::new(),
            shown: HashSet::new(),
        }
    }

    fn handle(&mut self, message: Value) -> Result<Flow> {
        let method = message.get("method").and_then(Value::as_str);
        let id = message.get("id").cloned();
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        let Some(method) = method else {
            // A response to a request of ours: we send none that need one.
            return Ok(Flow::Continue);
        };
        match (method, id) {
            ("initialize", Some(id)) => {
                if let Some(options) = params.get("initializationOptions") {
                    self.settings.update(options);
                }
                respond(
                    &id,
                    json!({
                        "capabilities": {
                            "textDocumentSync": {
                                "openClose": true,
                                // The whole text on each change.
                                "change": 1,
                                "save": { "includeText": false },
                            },
                            "documentFormattingProvider": true,
                        },
                        "serverInfo": { "name": "gdsuite", "version": env!("CARGO_PKG_VERSION") },
                    }),
                )?;
            }
            ("shutdown", Some(id)) => {
                self.shutdown = true;
                respond(&id, Value::Null)?;
            }
            ("exit", _) => return Ok(Flow::Exit),
            ("textDocument/formatting", Some(id)) => {
                let uri = text_document_uri(&params);
                let edits = self.format(&uri);
                respond(&id, edits)?;
            }
            (_, Some(id)) => {
                if self.shutdown {
                    respond_error(&id, -32600, "the server is shutting down")?;
                } else {
                    respond_error(&id, -32601, &format!("gdsuite does not handle {method}"))?;
                }
            }
            ("workspace/didChangeConfiguration", None) => {
                if let Some(settings) = params.pointer("/settings/gdsuite") {
                    self.settings.update(settings);
                }
            }
            ("textDocument/didOpen", None) => {
                let uri = text_document_uri(&params);
                let text = params
                    .pointer("/textDocument/text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                self.open(uri, text);
            }
            ("textDocument/didChange", None) => {
                let uri = text_document_uri(&params);
                let text = params
                    .get("contentChanges")
                    .and_then(Value::as_array)
                    .and_then(|changes| changes.last())
                    .and_then(|change| change.get("text"))
                    .and_then(Value::as_str);
                if let (Some(document), Some(text)) = (self.documents.get_mut(&uri), text) {
                    document.text = text.to_string();
                    if self.settings.lint_on_type {
                        self.to_lint.insert(uri, Instant::now() + LINT_DELAY);
                    }
                }
            }
            ("textDocument/didSave", None) => {
                let uri = text_document_uri(&params);
                if let Some(document) = self.documents.get(&uri) {
                    let (root, relative) = (document.root.clone(), document.relative.clone());
                    // Linted now when lint as you type is off, or not yet done.
                    self.to_lint.insert(uri, Instant::now());
                    if self.settings.compile_on_save && step_on(&root, "compile") {
                        self.compile(root, Some(relative));
                    }
                }
            }
            ("textDocument/didClose", None) => {
                let uri = text_document_uri(&params);
                self.to_lint.remove(&uri);
                self.lint_diagnostics.remove(&uri);
                if let Some(document) = self.documents.remove(&uri) {
                    // Compile errors stay listed, as for a script never opened.
                    self.publish_file(&document.root, &document.relative, Some(&uri))?;
                }
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn open(&mut self, uri: String, text: String) {
        let Some(path) = uri_to_path(&uri) else {
            return;
        };
        if path.extension().is_none_or(|extension| extension != "gd") {
            return;
        }
        let Some(root) = project_root(&path) else {
            return;
        };
        let relative = relative_path(&root, &path);
        self.documents.insert(
            uri.clone(),
            Document {
                root,
                relative,
                text,
            },
        );
        self.to_lint.insert(uri, Instant::now());
    }

    fn next_lint(&self) -> Option<Instant> {
        self.to_lint.values().min().copied()
    }

    /// Lints the documents whose time has come.
    fn lint_due(&mut self) -> Result<()> {
        let now = Instant::now();
        let due: Vec<String> = self
            .to_lint
            .iter()
            .filter(|(_, at)| **at <= now)
            .map(|(uri, _)| uri.clone())
            .collect();
        for uri in due {
            self.to_lint.remove(&uri);
            self.lint(&uri)?;
        }
        Ok(())
    }

    fn lint(&mut self, uri: &str) -> Result<()> {
        let Some(document) = self.documents.get(uri) else {
            return Ok(());
        };
        let (root, relative, text) = (
            document.root.clone(),
            document.relative.clone(),
            document.text.clone(),
        );
        if !step_on(&root, "lint") {
            if self.lint_diagnostics.remove(uri).is_some() {
                self.publish_file(&root, &relative, Some(uri))?;
            }
            return Ok(());
        }
        let args = [
            "lint", "--input", "-", "--as", &relative, "--report", "json",
        ];
        let report = self.run(&root, &args, text.as_bytes());
        let report = match report.and_then(|output| parse_report(&output)) {
            Ok(report) => report,
            Err(error) => {
                self.show_once(2, &format!("gdsuite could not lint: {error:#}"))?;
                return Ok(());
            }
        };
        if !report.success && report.findings.is_empty() && report.skipped.is_empty() {
            // gdtidy could not run, as with an invalid gdsuite.toml.
            let why = report
                .stderr
                .last()
                .or(report.summary.as_ref())
                .cloned()
                .unwrap_or_default();
            self.show_once(1, &format!("gdsuite could not lint: {why}"))?;
        }
        let mut diagnostics: Vec<Value> = report
            .findings
            .iter()
            .map(|finding| diagnostic(finding, Some(&text)))
            .collect();
        // A syntax error stops the lint; Godot's language server reports it
        // too, but only while the Godot editor runs.
        diagnostics.extend(report.skipped.iter().map(|skipped| {
            diagnostic(
                &Finding {
                    file: skipped.file.clone(),
                    line: skipped.line,
                    column: skipped.column,
                    severity: "error".to_string(),
                    message: skipped.message.clone(),
                    rule: Some(skipped.reason.clone()),
                    whole_line: false,
                },
                Some(&text),
            )
        }));
        self.lint_diagnostics.insert(uri.to_string(), diagnostics);
        self.publish_file(&root, &relative, Some(uri))
    }

    /// Starts the compile check of `file` and what uses it, or of the whole
    /// project, unless one is running: then it runs once that one ends.
    fn compile(&mut self, root: PathBuf, file: Option<String>) {
        let state = self.compiles.entry(root.clone()).or_default();
        if state.running {
            state.again.extend(file);
            return;
        }
        state.running = true;
        let gdsuite = self.gdsuite.clone();
        let events = self.events.clone();
        std::thread::spawn(move || {
            let result = compile(&gdsuite, root, file);
            let _ = events.send(Event::Compiled(result));
        });
    }

    fn compiled(&mut self, result: CompileResult) -> Result<()> {
        let root = result.root;
        let findings = match result.outcome {
            Ok(findings) => findings,
            Err(error) => {
                let state = self.compiles.entry(root.clone()).or_default();
                state.running = false;
                state.again.clear();
                return self.show_once(
                    2,
                    &format!(
                        "gdsuite could not compile: {error}. Compile on save can be turned off in the editor's gdsuite settings."
                    ),
                );
            }
        };
        let state = self.compiles.entry(root.clone()).or_default();
        state.running = false;
        // The files whose problems this check replaces.
        let replaced: BTreeSet<String> = match &result.files {
            Some(files) => files.iter().cloned().collect(),
            None => state.findings.keys().cloned().collect(),
        };
        let mut changed = replaced.clone();
        for file in &replaced {
            state.findings.remove(file);
        }
        for finding in findings {
            changed.insert(finding.file.clone());
            state
                .findings
                .entry(finding.file.clone())
                .or_default()
                .push(finding);
        }
        let again: Vec<String> = std::mem::take(&mut state.again).into_iter().collect();
        for file in changed {
            let uri = self.uri_of(&root, &file);
            self.publish_file(&root, &file, Some(&uri))?;
        }
        if !again.is_empty() {
            // One check for all: `compile` takes a file, so the first, and the
            // rest join it while it runs.
            let mut again = again.into_iter();
            self.compile(root.clone(), again.next());
            if let Some(state) = self.compiles.get_mut(&root) {
                state.again.extend(again);
            }
        }
        Ok(())
    }

    /// The URI of `relative` in `root`: the editor's own when it has the
    /// script open.
    fn uri_of(&self, root: &Path, relative: &str) -> String {
        self.documents
            .iter()
            .find(|(_, document)| document.root == root && document.relative == relative)
            .map(|(uri, _)| uri.clone())
            .unwrap_or_else(|| path_to_uri(&root.join(relative)))
    }

    /// Sends the editor every problem of a file: lint and compile.
    fn publish_file(&self, root: &Path, relative: &str, uri: Option<&str>) -> Result<()> {
        let uri = uri.map_or_else(|| self.uri_of(root, relative), ToString::to_string);
        // A script not open: its text on disk, for the compile errors' lines.
        let on_disk;
        let text = match self.documents.get(&uri) {
            Some(document) => Some(document.text.as_str()),
            None => {
                on_disk = std::fs::read_to_string(root.join(relative)).ok();
                on_disk.as_deref()
            }
        };
        let mut diagnostics = self.lint_diagnostics.get(&uri).cloned().unwrap_or_default();
        if let Some(findings) = self
            .compiles
            .get(root)
            .and_then(|state| state.findings.get(relative))
        {
            diagnostics.extend(findings.iter().map(|finding| diagnostic(finding, text)));
        }
        notify(
            "textDocument/publishDiagnostics",
            json!({ "uri": uri, "diagnostics": diagnostics }),
        )
    }

    /// The edits that format the document, none when it is formatted or
    /// can't be (a syntax error).
    fn format(&mut self, uri: &str) -> Value {
        let Some(document) = self.documents.get(uri) else {
            return Value::Null;
        };
        let output = self.run(
            &document.root,
            &["fmt", "--input", "-"],
            document.text.as_bytes(),
        );
        match output {
            Ok(output) if output.success => {
                if output.stdout == document.text {
                    json!([])
                } else {
                    json!([{ "range": whole_range(&document.text), "newText": output.stdout }])
                }
            }
            Ok(output) => {
                // Mostly a syntax error, which the problems list already shows.
                let _ = log(&format!("gdsuite fmt: {}", output.stderr.trim()));
                json!([])
            }
            Err(error) => {
                let _ = self.show_once(1, &format!("gdsuite could not format: {error:#}"));
                json!([])
            }
        }
    }

    fn run(&self, root: &Path, args: &[&str], input: &[u8]) -> Result<Output> {
        run_gdsuite(&self.gdsuite, root, args, Some(input))
    }

    /// Shows the user a message once: an error (1) or a warning (2).
    fn show_once(&mut self, kind: u8, message: &str) -> Result<()> {
        log(message)?;
        if self.shown.insert(message.to_string()) {
            notify(
                "window/showMessage",
                json!({ "type": kind, "message": message }),
            )?;
        }
        Ok(())
    }
}

struct Output {
    success: bool,
    stdout: String,
    stderr: String,
}

/// Runs `gdsuite --project-root ROOT ARGS...`, with `input` on its standard
/// input.
fn run_gdsuite(gdsuite: &Path, root: &Path, args: &[&str], input: Option<&[u8]>) -> Result<Output> {
    let mut command = Command::new(gdsuite);
    command
        .arg("--project-root")
        .arg(root)
        .args(args)
        .current_dir(root)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        // No console window for each check.
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .spawn()
        .with_context(|| format!("failed to run {}", gdsuite.display()))?;
    let writer = match (child.stdin.take(), input) {
        (Some(mut stdin), Some(input)) => {
            let input = input.to_vec();
            // From another thread: a large input could fill the pipe while
            // gdsuite waits for its output to be read.
            Some(std::thread::spawn(move || stdin.write_all(&input)))
        }
        _ => None,
    };
    let output = child
        .wait_with_output()
        .with_context(|| format!("failed to run {}", gdsuite.display()))?;
    if let Some(writer) = writer {
        let _ = writer.join();
    }
    Ok(Output {
        success: output.status.success(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

fn parse_report(output: &Output) -> Result<Report> {
    serde_json::from_str(&output.stdout).with_context(|| {
        let stderr = output.stderr.trim();
        if stderr.is_empty() {
            "gdsuite printed no report".to_string()
        } else {
            stderr.to_string()
        }
    })
}

/// Compiles `file` and the files that use it, or the whole project when that
/// is most of it, or when `file` is `None`.
fn compile(gdsuite: &Path, root: PathBuf, file: Option<String>) -> CompileResult {
    let files = file.and_then(|file| affected(gdsuite, &root, &file));
    let mut args = vec!["compile", "--report", "json"];
    if let Some(files) = &files {
        args.push("--");
        args.extend(files.iter().map(String::as_str));
    }
    let outcome = run_gdsuite(gdsuite, &root, &args, None)
        .and_then(|output| parse_report(&output))
        .map_err(|error| format!("{error:#}"))
        .and_then(|report| {
            if report.success || !report.findings.is_empty() {
                let mut findings = report.findings;
                for finding in &mut findings {
                    finding.whole_line = true;
                }
                Ok(findings)
            } else {
                Err(report
                    .summary
                    .or_else(|| report.stderr.last().cloned())
                    .unwrap_or_else(|| "the compile check failed".to_string()))
            }
        });
    CompileResult {
        root,
        files,
        outcome,
    }
}

/// `file` and the files that use it, from the project's root; `None` when
/// the whole project is to be compiled.
fn affected(gdsuite: &Path, root: &Path, file: &str) -> Option<Vec<String>> {
    #[derive(Deserialize)]
    struct Dependents {
        files: Vec<String>,
        project_files: usize,
    }
    let output = run_gdsuite(gdsuite, root, &["dependents", file], None).ok()?;
    let dependents: Dependents = serde_json::from_str(&output.stdout).ok()?;
    let count = dependents.files.len();
    if count > MOST_COMPILED_BY_NAME
        || count as f64 > WHOLE_PROJECT_SHARE * dependents.project_files.max(1) as f64
    {
        return None;
    }
    Some(
        dependents
            .files
            .into_iter()
            .map(|file| file.trim_start_matches("res://").to_string())
            .collect(),
    )
}

/// Whether a project leaves `step` on in the editor: its `[editor]
/// check_<step>` key, else whether `[check] steps` lists it.
fn step_on(root: &Path, step: &str) -> bool {
    let Ok(text) = std::fs::read_to_string(root.join("gdsuite.toml")) else {
        return true;
    };
    let Ok(config) = toml::from_str::<toml::Value>(&text) else {
        // `gdsuite` itself says what is wrong with it.
        return true;
    };
    if let Some(on) = config
        .get("editor")
        .and_then(|editor| editor.get(format!("check_{step}")))
        .and_then(toml::Value::as_bool)
    {
        return on;
    }
    match config
        .get("check")
        .and_then(|check| check.get("steps"))
        .and_then(toml::Value::as_array)
    {
        Some(steps) => steps.iter().any(|listed| listed.as_str() == Some(step)),
        None => true,
    }
}

/// An LSP diagnostic for a finding, its range found in `text` when the
/// document is open.
fn diagnostic(finding: &Finding, text: Option<&str>) -> Value {
    let line = finding.line.saturating_sub(1);
    let line_text = text.and_then(|text| text.lines().nth(line));
    let range = match line_text {
        Some(line_text) if finding.whole_line || finding.column == 0 => line_range(line, line_text),
        Some(line_text) => word_range(line, line_text, finding.column - 1),
        None => {
            let start = json!({ "line": line, "character": 0 });
            json!({ "start": start, "end": start })
        }
    };
    let severity = match finding.severity.as_str() {
        "error" => 1,
        "warning" => 2,
        "info" => 3,
        _ => 4,
    };
    let mut diagnostic = json!({
        "range": range,
        "severity": severity,
        "source": SOURCE,
        "message": finding.message,
    });
    if let Some(rule) = &finding.rule {
        diagnostic["code"] = json!(rule);
    }
    diagnostic
}

/// From the character at `column` (from 0) to the end of the word there, or
/// that one character.
fn word_range(line: usize, text: &str, column: usize) -> Value {
    let chars: Vec<char> = text.chars().collect();
    let column = column.min(chars.len());
    let is_word = |c: &char| c.is_alphanumeric() || *c == '_';
    let mut end = column;
    while end < chars.len() && is_word(&chars[end]) {
        end += 1;
    }
    if end == column && end < chars.len() {
        end += 1;
    }
    json!({
        "start": { "line": line, "character": utf16_len(&chars[..column]) },
        "end": { "line": line, "character": utf16_len(&chars[..end]) },
    })
}

/// The line, without its indentation.
fn line_range(line: usize, text: &str) -> Value {
    let chars: Vec<char> = text.chars().collect();
    let start = chars.iter().take_while(|c| c.is_whitespace()).count();
    json!({
        "start": { "line": line, "character": utf16_len(&chars[..start]) },
        "end": { "line": line, "character": utf16_len(&chars) },
    })
}

/// LSP counts characters in UTF-16 code units.
fn utf16_len(chars: &[char]) -> usize {
    chars.iter().map(|c| c.len_utf16()).sum()
}

fn whole_range(text: &str) -> Value {
    let lines = text.matches('\n').count();
    let last: Vec<char> = text.rsplit('\n').next().unwrap_or("").chars().collect();
    json!({
        "start": { "line": 0, "character": 0 },
        "end": { "line": lines, "character": utf16_len(&last) },
    })
}

/// The nearest folder holding `project.godot`.
fn project_root(file: &Path) -> Option<PathBuf> {
    file.ancestors()
        .skip(1)
        .find(|dir| dir.join("project.godot").is_file())
        .map(Path::to_path_buf)
}

fn relative_path(root: &Path, file: &Path) -> String {
    file.strip_prefix(root)
        .unwrap_or(file)
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn text_document_uri(params: &Value) -> String {
    params
        .pointer("/textDocument/uri")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// The path of a `file:` URI.
fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let bytes = rest.as_bytes();
    let hex = |byte: Option<&u8>| byte.and_then(|byte| (*byte as char).to_digit(16));
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match (
            bytes[index],
            hex(bytes.get(index + 1)),
            hex(bytes.get(index + 2)),
        ) {
            (b'%', Some(high), Some(low)) => {
                decoded.push((high * 16 + low) as u8);
                index += 3;
            }
            (byte, _, _) => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    let mut path = String::from_utf8(decoded).ok()?;
    if !path.starts_with('/') {
        // `file://server/share/...`: a Windows network path.
        path = format!("//{path}");
    }
    // `/C:/...` on Windows.
    let drive = path.as_bytes();
    if drive.len() >= 3 && drive[2] == b':' && drive[1].is_ascii_alphabetic() {
        path.remove(0);
    }
    Some(PathBuf::from(path))
}

fn path_to_uri(path: &Path) -> String {
    let mut path = path.to_string_lossy().replace('\\', "/");
    if !path.starts_with('/') {
        path.insert(0, '/');
    }
    let mut uri = String::from("file://");
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/:".contains(&byte) {
            uri.push(byte as char);
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

/// Reads one message; `None` at the end of the input.
fn read_message(input: &mut impl BufRead) -> Result<Option<Value>> {
    let mut length = None;
    loop {
        let mut header = String::new();
        if input.read_line(&mut header)? == 0 {
            return Ok(None);
        }
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = Some(value.trim().parse::<usize>()?);
        }
    }
    let Some(length) = length else {
        bail!("a message without Content-Length");
    };
    let mut body = vec![0; length];
    input.read_exact(&mut body)?;
    Ok(Some(serde_json::from_slice(&body)?))
}

fn send(message: &Value) -> Result<()> {
    let body = serde_json::to_string(message)?;
    let mut stdout = std::io::stdout().lock();
    write!(stdout, "Content-Length: {}\r\n\r\n{body}", body.len())?;
    stdout.flush()?;
    Ok(())
}

fn respond(id: &Value, result: Value) -> Result<()> {
    send(&json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn respond_error(id: &Value, code: i32, message: &str) -> Result<()> {
    send(&json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }))
}

fn notify(method: &str, params: Value) -> Result<()> {
    send(&json!({ "jsonrpc": "2.0", "method": method, "params": params }))
}

/// A line in the editor's output for the server.
fn log(message: &str) -> Result<()> {
    notify(
        "window/logMessage",
        json!({ "type": 4, "message": message }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uris_and_paths_round_trip() {
        let path = uri_to_path("file:///home/me/My%20Game/player.gd").unwrap();
        assert_eq!(path, PathBuf::from("/home/me/My Game/player.gd"));
        assert_eq!(path_to_uri(&path), "file:///home/me/My%20Game/player.gd");
        assert_eq!(
            uri_to_path("file:///c%3A/Games/a.gd").unwrap(),
            PathBuf::from("c:/Games/a.gd")
        );
    }

    #[test]
    fn ranges_count_utf16_and_cover_the_word() {
        let finding = Finding {
            file: "a.gd".into(),
            line: 1,
            column: 20,
            severity: "warning".into(),
            message: "m".into(),
            rule: Some("class-variable-name".into()),
            whole_line: false,
        };
        let text = "var s = \"éé😀\"; var MyVar=1";
        let range = &diagnostic(&finding, Some(text))["range"];
        // 😀 is two UTF-16 units.
        assert_eq!(range["start"]["character"], 20);
        assert_eq!(range["end"]["character"], 25);
    }

    #[test]
    fn line_only_findings_cover_the_line() {
        let finding = Finding {
            file: "a.gd".into(),
            line: 2,
            column: 1,
            severity: "error".into(),
            message: "m".into(),
            rule: Some("gdscript-error".into()),
            whole_line: true,
        };
        let range = &diagnostic(&finding, Some("extends Node\n\tfoo()\n"))["range"];
        assert_eq!(range["start"], json!({ "line": 1, "character": 1 }));
        assert_eq!(range["end"], json!({ "line": 1, "character": 6 }));
    }

    #[test]
    fn the_whole_range_ends_after_the_last_character() {
        assert_eq!(
            whole_range("a\nbé"),
            json!({ "start": { "line": 0, "character": 0 }, "end": { "line": 1, "character": 2 } })
        );
    }
}
