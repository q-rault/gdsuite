//! `gdsuite lsp`: a language server for GDScript, over standard input and
//! output, for any editor that speaks the Language Server Protocol.
//!
//! - Errors as you type: gdanalyzer's, the errors Godot reports (as
//!   `gdsuite compile --fast`), never one Godot would not report.
//! - Lint problems from gdtidy, when a file is opened or saved.
//! - Formatting with gdtidy, with the project's settings.
//! - The type gdanalyzer infers for a declaration written without one, on
//!   hover and as an inlay hint, and the code action that writes it: types
//!   are only ever added on request.
//! - A "Run tests" code lens on test scripts, which runs `gdsuite test` on
//!   the file.
//!
//! Each script belongs to the project of the closest folder above it with a
//! `project.godot`. Open files are analyzed as they are in the editor, saved
//! or not; other scripts as they are on disk.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use gdanalyzer::{inferred, navigation, project::Project};
use lsp_server::{Connection, ErrorCode, Message, Notification, Request, Response};
use lsp_types::{
    CodeAction, CodeActionKind, CodeActionOrCommand, CodeActionParams,
    CodeActionProviderCapability, CodeLens, CodeLensOptions, CodeLensParams, Command,
    CompletionItem, CompletionItemKind, CompletionOptions, CompletionParams, CompletionTextEdit,
    Diagnostic, DiagnosticSeverity, DidChangeTextDocumentParams, DidCloseTextDocumentParams,
    DidOpenTextDocumentParams, DidSaveTextDocumentParams, DocumentFormattingParams,
    ExecuteCommandOptions, ExecuteCommandParams, GotoDefinitionParams, Hover, HoverContents,
    HoverParams, HoverProviderCapability, InlayHint, InlayHintKind, InlayHintLabel,
    InlayHintParams, Location, MarkupContent, MarkupKind, MessageType, NumberOrString, OneOf,
    Position, PrepareRenameResponse, PublishDiagnosticsParams, Range, ReferenceParams,
    RenameOptions, RenameParams, SaveOptions, ServerCapabilities, ServerInfo, ShowMessageParams,
    TextDocumentPositionParams, TextDocumentSyncCapability, TextDocumentSyncKind,
    TextDocumentSyncOptions, TextDocumentSyncSaveOptions, TextEdit, Url, WorkspaceEdit,
    notification::{self, Notification as _},
    request::{self, Request as _},
};
use serde_json::Value;

/// The command the "Run tests" code lens runs.
const RUN_TESTS: &str = "gdsuite.runTests";

/// Finds the gdtidy of a project root.
pub type FindGdtidy = Box<dyn Fn(&Path) -> Result<PathBuf>>;

/// Runs the tests of a script (a path relative to the project root) and
/// returns whether they passed, and what to show.
pub type RunTests = Box<dyn Fn(&Path, &str) -> Result<(bool, String)>>;

/// What the server needs from the rest of gdsuite.
pub struct Tools {
    /// The gdtidy to format and lint with.
    pub gdtidy: FindGdtidy,
    pub run_tests: RunTests,
}

/// Serves on standard input and output until the editor asks to exit.
pub fn serve(tools: Tools) -> Result<()> {
    let (connection, io_threads) = Connection::stdio();
    let capabilities = ServerCapabilities {
        text_document_sync: Some(TextDocumentSyncCapability::Options(
            TextDocumentSyncOptions {
                open_close: Some(true),
                change: Some(TextDocumentSyncKind::FULL),
                save: Some(TextDocumentSyncSaveOptions::SaveOptions(SaveOptions {
                    include_text: Some(false),
                })),
                ..Default::default()
            },
        )),
        hover_provider: Some(HoverProviderCapability::Simple(true)),
        document_formatting_provider: Some(OneOf::Left(true)),
        code_action_provider: Some(CodeActionProviderCapability::Simple(true)),
        inlay_hint_provider: Some(OneOf::Left(true)),
        completion_provider: Some(CompletionOptions {
            trigger_characters: Some(vec![".".into()]),
            ..Default::default()
        }),
        definition_provider: Some(OneOf::Left(true)),
        references_provider: Some(OneOf::Left(true)),
        rename_provider: Some(OneOf::Right(RenameOptions {
            prepare_provider: Some(true),
            work_done_progress_options: Default::default(),
        })),
        code_lens_provider: Some(CodeLensOptions {
            resolve_provider: Some(false),
        }),
        execute_command_provider: Some(ExecuteCommandOptions {
            commands: vec![RUN_TESTS.to_string()],
            ..Default::default()
        }),
        ..Default::default()
    };
    let initialize = serde_json::json!({
        "capabilities": capabilities,
        "serverInfo": ServerInfo {
            name: "gdsuite".to_string(),
            version: Some(env!("CARGO_PKG_VERSION").to_string()),
        },
    });
    let (id, _params) = connection.initialize_start()?;
    connection.initialize_finish(id, initialize)?;

    let mut server = Server {
        connection: &connection,
        tools,
        documents: HashMap::new(),
        projects: HashMap::new(),
    };
    server.run()?;
    drop(connection);
    io_threads.join()?;
    Ok(())
}

struct Document {
    text: String,
    /// The folder of the project's `project.godot`.
    root: Option<PathBuf>,
    /// The script's `res://` path in its project.
    res: String,
    /// gdtidy's problems, found when the file was opened or last saved.
    lint: Vec<Diagnostic>,
}

struct Server<'a> {
    connection: &'a Connection,
    tools: Tools,
    documents: HashMap<Url, Document>,
    projects: HashMap<PathBuf, Project>,
}

impl Server<'_> {
    fn run(&mut self) -> Result<()> {
        while let Ok(message) = self.connection.receiver.recv() {
            match message {
                Message::Request(request) => {
                    if self.connection.handle_shutdown(&request)? {
                        return Ok(());
                    }
                    let id = request.id.clone();
                    let response = match self.request(request) {
                        Ok(result) => Response::new_ok(id, result),
                        Err(error) => Response::new_err(
                            id,
                            ErrorCode::RequestFailed as i32,
                            format!("{error:#}"),
                        ),
                    };
                    self.connection.sender.send(response.into())?;
                }
                Message::Notification(notification) => self.notification(notification)?,
                Message::Response(_) => {}
            }
        }
        Ok(())
    }

    fn request(&mut self, request: Request) -> Result<Value> {
        let Request { method, params, .. } = request;
        Ok(match method.as_str() {
            request::Completion::METHOD => {
                let params: CompletionParams = serde_json::from_value(params)?;
                serde_json::to_value(self.completion(&params.text_document_position))?
            }
            request::GotoDefinition::METHOD => {
                let params: GotoDefinitionParams = serde_json::from_value(params)?;
                serde_json::to_value(self.definition(&params.text_document_position_params))?
            }
            request::HoverRequest::METHOD => {
                let params: HoverParams = serde_json::from_value(params)?;
                serde_json::to_value(self.hover(&params))?
            }
            request::Formatting::METHOD => {
                let params: DocumentFormattingParams = serde_json::from_value(params)?;
                serde_json::to_value(self.format(&params.text_document.uri)?)?
            }
            request::InlayHintRequest::METHOD => {
                let params: InlayHintParams = serde_json::from_value(params)?;
                serde_json::to_value(self.inlay_hints(&params))?
            }
            request::CodeActionRequest::METHOD => {
                let params: CodeActionParams = serde_json::from_value(params)?;
                serde_json::to_value(self.code_actions(&params))?
            }
            request::CodeLensRequest::METHOD => {
                let params: CodeLensParams = serde_json::from_value(params)?;
                serde_json::to_value(self.code_lenses(&params.text_document.uri))?
            }
            request::PrepareRenameRequest::METHOD => {
                let params: TextDocumentPositionParams = serde_json::from_value(params)?;
                serde_json::to_value(self.prepare_rename(&params))?
            }
            request::References::METHOD => {
                let params: ReferenceParams = serde_json::from_value(params)?;
                serde_json::to_value(self.references(&params)?)?
            }
            request::Rename::METHOD => {
                let params: RenameParams = serde_json::from_value(params)?;
                serde_json::to_value(self.rename(&params)?)?
            }
            request::ExecuteCommand::METHOD => {
                let params: ExecuteCommandParams = serde_json::from_value(params)?;
                self.execute(&params)?;
                Value::Null
            }
            _ => anyhow::bail!("gdsuite does not handle {method}"),
        })
    }

    fn notification(&mut self, notification: Notification) -> Result<()> {
        let Notification { method, params } = notification;
        match method.as_str() {
            notification::DidOpenTextDocument::METHOD => {
                let params: DidOpenTextDocumentParams = serde_json::from_value(params)?;
                let uri = params.text_document.uri;
                self.open(uri.clone(), params.text_document.text);
                self.lint(&uri);
                self.publish_project_of(&uri)?;
            }
            notification::DidChangeTextDocument::METHOD => {
                let params: DidChangeTextDocumentParams = serde_json::from_value(params)?;
                let uri = params.text_document.uri;
                // Full sync: the last change is the whole text.
                if let Some(change) = params.content_changes.into_iter().last() {
                    self.change(&uri, change.text);
                    self.publish_project_of(&uri)?;
                }
            }
            notification::DidSaveTextDocument::METHOD => {
                let params: DidSaveTextDocumentParams = serde_json::from_value(params)?;
                self.lint(&params.text_document.uri);
                self.publish_project_of(&params.text_document.uri)?;
            }
            notification::DidCloseTextDocument::METHOD => {
                let params: DidCloseTextDocumentParams = serde_json::from_value(params)?;
                self.close(&params.text_document.uri)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn open(&mut self, uri: Url, text: String) {
        let (root, res) = locate(&uri);
        if let Some(root) = &root {
            self.projects
                .entry(root.clone())
                .or_insert_with(|| Project::open(root))
                .add_script(&res, &text);
        }
        self.documents.insert(
            uri,
            Document {
                text,
                root,
                res,
                lint: Vec::new(),
            },
        );
    }

    fn change(&mut self, uri: &Url, text: String) {
        let Some(document) = self.documents.get_mut(uri) else {
            return self.open(uri.clone(), text);
        };
        if let Some(project) = document
            .root
            .as_ref()
            .and_then(|r| self.projects.get_mut(r))
        {
            project.add_script(&document.res, &text);
        }
        // gdtidy's problems are for the text it was given: they follow the
        // text only until the next save, so they are dropped when the lines
        // they are on are gone.
        let lines = text.lines().count() as u32;
        document.lint.retain(|d| d.range.start.line < lines);
        document.text = text;
    }

    fn close(&mut self, uri: &Url) -> Result<()> {
        let Some(document) = self.documents.remove(uri) else {
            return Ok(());
        };
        // Back to the file on disk, for the scripts still open.
        if let Some(root) = &document.root
            && let Some(project) = self.projects.get_mut(root)
        {
            let disk = uri
                .to_file_path()
                .ok()
                .and_then(|path| std::fs::read_to_string(path).ok());
            match disk {
                Some(text) => project.add_script(&document.res, &text),
                None => project.remove_classes(|path| path == document.res),
            }
        }
        self.notify::<notification::PublishDiagnostics>(PublishDiagnosticsParams {
            uri: uri.clone(),
            diagnostics: Vec::new(),
            version: None,
        })?;
        self.publish_project_of(uri)
    }

    /// Publishes the problems of every open script of `uri`'s project: a
    /// change to one script can make another one's errors.
    fn publish_project_of(&mut self, uri: &Url) -> Result<()> {
        let root = match self.documents.get(uri) {
            Some(document) => document.root.clone(),
            None => locate(uri).0,
        };
        let uris: Vec<Url> = self
            .documents
            .iter()
            .filter(|(other, document)| *other == uri || document.root == root)
            .map(|(uri, _)| uri.clone())
            .collect();
        for uri in uris {
            let diagnostics = self.diagnostics(&uri);
            self.notify::<notification::PublishDiagnostics>(PublishDiagnosticsParams {
                uri,
                diagnostics,
                version: None,
            })?;
        }
        Ok(())
    }

    fn diagnostics(&self, uri: &Url) -> Vec<Diagnostic> {
        let Some(document) = self.documents.get(uri) else {
            return Vec::new();
        };
        let mut diagnostics = document.lint.clone();
        let Some(project) = document.root.as_ref().and_then(|r| self.projects.get(r)) else {
            return diagnostics;
        };
        let (mut script, parsed) = project.analyze_source(&document.text, &document.res);
        // Godot reports no warning for a script that doesn't parse; with the
        // project's settings, some are errors and some are ignored.
        if parsed {
            script.apply_warning_settings(project.warning_settings());
        } else {
            script.warnings.clear();
        }
        // As Godot's loader: the first syntax error only, or every error of
        // the analysis.
        let errors = if parsed {
            &script.errors[..]
        } else {
            &script.errors[..script.errors.len().min(1)]
        };
        let lines: Vec<&str> = document.text.split('\n').collect();
        // As gdcompile: Godot often explains one mistake twice on the same
        // line, so only the first error of a line is kept.
        let mut seen = std::collections::HashSet::new();
        for error in errors {
            if !seen.insert(error.start_line) {
                continue;
            }
            let line = (error.start_line.max(1) - 1) as u32;
            diagnostics.push(Diagnostic {
                range: word_range(&lines, line, error.start_column),
                severity: Some(DiagnosticSeverity::ERROR),
                source: Some("gdscript".to_string()),
                message: error.message.clone(),
                ..Default::default()
            });
        }
        // As gdcompile, the first warning of a line without an error.
        for warning in &script.warnings {
            if !seen.insert(warning.start_line) {
                continue;
            }
            let line = (warning.start_line.max(1) - 1) as u32;
            diagnostics.push(Diagnostic {
                range: word_range(&lines, line, warning.start_column),
                severity: Some(DiagnosticSeverity::WARNING),
                code: Some(NumberOrString::String(
                    warning.code.to_ascii_lowercase().replace('_', "-"),
                )),
                source: Some("gdscript".to_string()),
                message: gdanalyzer::warning::message(warning.code, &warning.symbols),
                ..Default::default()
            });
        }
        diagnostics
    }

    /// Runs gdtidy's lint on the open text of `uri`.
    fn lint(&mut self, uri: &Url) {
        let Some(document) = self.documents.get(uri) else {
            return;
        };
        let Some(root) = document.root.clone() else {
            return;
        };
        let found = (self.tools.gdtidy)(&root).and_then(|gdtidy| {
            let args = [
                "lint",
                "--format",
                "json",
                "-",
                "--stdin-filename",
                document.res.trim_start_matches("res://"),
            ]
            .map(String::from);
            let output = crate::process::run_with_stdin(
                &gdtidy,
                &args,
                &root,
                document.text.clone().into_bytes(),
            )?;
            lint_diagnostics(&output.stdout, &document.text)
        });
        match found {
            Ok(lint) => {
                if let Some(document) = self.documents.get_mut(uri) {
                    document.lint = lint;
                }
            }
            Err(error) => self.log(&format!("gdtidy lint failed: {error:#}")),
        }
    }

    fn format(&self, uri: &Url) -> Result<Option<Vec<TextEdit>>> {
        let Some(document) = self.documents.get(uri) else {
            return Ok(None);
        };
        let root = match &document.root {
            Some(root) => root.clone(),
            None => uri
                .to_file_path()
                .ok()
                .and_then(|path| path.parent().map(Path::to_path_buf))
                .context("not a file")?,
        };
        let gdtidy = (self.tools.gdtidy)(&root)?;
        let output = crate::process::run_with_stdin(
            &gdtidy,
            &["fmt".to_string(), "-".to_string()],
            &root,
            document.text.clone().into_bytes(),
        )?;
        if !output.status.success() {
            anyhow::bail!("gdtidy could not format it: {}", output.stderr.trim());
        }
        if output.stdout == document.text {
            return Ok(Some(Vec::new()));
        }
        Ok(Some(vec![TextEdit {
            range: whole(&document.text),
            new_text: output.stdout,
        }]))
    }

    /// The declarations without a type in `uri`, with the type inferred.
    fn inferred(&self, uri: &Url) -> Option<(&Document, Vec<inferred::InferredDeclaration>)> {
        let document = self.documents.get(uri)?;
        let project = self.projects.get(document.root.as_ref()?)?;
        let (script, _) = project.analyze_source(&document.text, &document.res);
        Some((document, inferred::declarations(Some(project), &script)))
    }

    fn hover(&self, params: &HoverParams) -> Option<Hover> {
        let position = params.text_document_position_params.position;
        let (document, found) =
            self.inferred(&params.text_document_position_params.text_document.uri)?;
        let lines: Vec<&str> = document.text.split('\n').collect();
        let declaration = found.into_iter().find(|d| {
            name_range(&lines, d).is_some_and(|range| {
                range.start.line == position.line
                    && range.start.character <= position.character
                    && position.character <= range.end.character
            })
        })?;
        let range = name_range(&lines, &declaration);
        let written = declaration
            .annotation
            .clone()
            .unwrap_or_else(|| declaration.inferred.to_string());
        let note = if declaration.colon_equal {
            "Its type, inferred from its value (`:=`)."
        } else {
            "Inferred by gdanalyzer: the declaration itself is untyped (`Variant`)."
        };
        Some(Hover {
            contents: HoverContents::Markup(MarkupContent {
                kind: MarkupKind::Markdown,
                value: format!(
                    "```gdscript\n{} {}: {written}\n```\n{note}",
                    declaration.kind.keyword(),
                    declaration.name
                ),
            }),
            range,
        })
    }

    fn editor_query(
        &self,
        params: &TextDocumentPositionParams,
    ) -> Option<(&Document, Option<&Project>, usize)> {
        let document = self.documents.get(&params.text_document.uri)?;
        let project = document
            .root
            .as_ref()
            .and_then(|root| self.projects.get(root));
        let offset = crate::renaming::offset_at(
            &document.text,
            params.position.line as usize,
            params.position.character as usize,
            crate::renaming::utf16,
        )?;
        Some((document, project, offset))
    }

    fn completion(&self, params: &TextDocumentPositionParams) -> Option<Vec<CompletionItem>> {
        let (document, project, offset) = self.editor_query(params)?;
        let standalone = Project::new();
        let found = navigation::complete(
            project.unwrap_or(&standalone),
            &document.res,
            &document.text,
            offset,
        )?;
        let range = editor_range(&document.text, found.replace);
        Some(
            found
                .items
                .into_iter()
                .enumerate()
                .map(|(index, item)| {
                    use navigation::CompletionKind::*;
                    let kind = match item.kind {
                        Local => CompletionItemKind::VARIABLE,
                        Member => CompletionItemKind::FIELD,
                        Method => CompletionItemKind::METHOD,
                        Signal => CompletionItemKind::EVENT,
                        Constant => CompletionItemKind::CONSTANT,
                        Class => CompletionItemKind::CLASS,
                        Function => CompletionItemKind::FUNCTION,
                        Keyword => CompletionItemKind::KEYWORD,
                    };
                    let detail = item.arguments.map(|mut args| {
                        if item.variadic {
                            args.push("…".into());
                        }
                        format!("{}({})", item.name, args.join(", "))
                    });
                    CompletionItem {
                        text_edit: Some(CompletionTextEdit::Edit(TextEdit::new(
                            range,
                            item.name.clone(),
                        ))),
                        label: item.name,
                        kind: Some(kind),
                        detail,
                        sort_text: Some(format!("{index:08}")),
                        ..Default::default()
                    }
                })
                .collect(),
        )
    }

    fn definition(&self, params: &TextDocumentPositionParams) -> Option<Location> {
        let (document, project, offset) = self.editor_query(params)?;
        let standalone = Project::new();
        let project = project.unwrap_or(&standalone);
        let found = navigation::definition(project, &document.res, &document.text, offset)?;
        if found.path == document.res {
            return Some(Location::new(
                params.text_document.uri.clone(),
                editor_range(&document.text, found.range),
            ));
        }
        let file = document
            .root
            .as_ref()?
            .join(found.path.strip_prefix("res://")?);
        let uri = Url::from_file_path(file).ok()?;
        let text = project.source(&found.path)?;
        Some(Location::new(uri, editor_range(&text, found.range)))
    }

    /// The name under the cursor, when there is one to rename.
    fn prepare_rename(&self, params: &TextDocumentPositionParams) -> Option<PrepareRenameResponse> {
        let document = self.documents.get(&params.text_document.uri)?;
        document.root.as_ref()?;
        let lines: Vec<&str> = document.text.split('\n').collect();
        let position = params.position;
        let line = lines.get(position.line as usize)?.trim_end_matches('\r');
        let offset = crate::renaming::offset_at(
            line,
            0,
            position.character as usize,
            crate::renaming::utf16,
        )?;
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        let start = line[..offset]
            .char_indices()
            .rev()
            .take_while(|&(_, c)| is_word(c))
            .last()
            .map_or(offset, |(i, _)| i);
        let end = offset
            + line[offset..]
                .find(|c: char| !is_word(c))
                .unwrap_or(line.len() - offset);
        if start == end || line[start..].starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        let column =
            |byte: usize| crate::renaming::position_of(line, byte, crate::renaming::utf16).1 as u32;
        Some(PrepareRenameResponse::Range(Range::new(
            Position::new(position.line, column(start)),
            Position::new(position.line, column(end)),
        )))
    }

    /// Every place to rename, with the open scripts' text, or why it can't
    /// be done safely.
    /// The declaration and the uses the analysis resolved: those a rename
    /// changes. Places it can't tell about are left out.
    fn references(&self, params: &ReferenceParams) -> Result<Option<Vec<Location>>> {
        let position = &params.text_document_position;
        let Some(document) = self.documents.get(&position.text_document.uri) else {
            return Ok(None);
        };
        let (Some(root), Some(project)) = (
            document.root.as_ref(),
            document
                .root
                .as_ref()
                .and_then(|root| self.projects.get(root)),
        ) else {
            return Ok(None);
        };
        let Some(offset) = crate::renaming::offset_at(
            &document.text,
            position.position.line as usize,
            position.position.character as usize,
            crate::renaming::utf16,
        ) else {
            return Ok(None);
        };
        let Ok(found) = gdanalyzer::rename::references(project, &document.res, offset) else {
            return Ok(None);
        };
        let mut locations = Vec::new();
        for place in &found.places {
            let Some(text) = project.source(&place.path) else {
                continue;
            };
            let file = root.join(place.path.trim_start_matches("res://"));
            let Ok(uri) = Url::from_file_path(&file) else {
                continue;
            };
            let at = |byte: usize| {
                let (line, column) =
                    crate::renaming::position_of(&text, byte, crate::renaming::utf16);
                Position::new(line as u32, column as u32)
            };
            locations.push(Location::new(
                uri,
                Range::new(at(place.start), at(place.end)),
            ));
        }
        Ok(Some(locations))
    }

    fn rename(&self, params: &RenameParams) -> Result<Option<WorkspaceEdit>> {
        let position = &params.text_document_position;
        let Some(document) = self.documents.get(&position.text_document.uri) else {
            return Ok(None);
        };
        let Some(root) = document.root.as_ref() else {
            anyhow::bail!("the script is not in a Godot project");
        };
        let Some(project) = self.projects.get(root) else {
            return Ok(None);
        };
        let offset = crate::renaming::offset_at(
            &document.text,
            position.position.line as usize,
            position.position.character as usize,
            crate::renaming::utf16,
        )
        .context("no such position")?;
        let renamed = crate::renaming::rename_at(project, &document.res, offset, &params.new_name)
            .map_err(|error| anyhow::anyhow!(crate::renaming::explain(&error)))?;
        let mut changes: HashMap<Url, Vec<TextEdit>> = HashMap::new();
        for edit in &renamed.edits {
            let Some(text) = project.source(&edit.path) else {
                continue;
            };
            let file = root.join(edit.path.trim_start_matches("res://"));
            let Ok(uri) = Url::from_file_path(&file) else {
                continue;
            };
            let at = |byte: usize| {
                let (line, column) =
                    crate::renaming::position_of(&text, byte, crate::renaming::utf16);
                Position::new(line as u32, column as u32)
            };
            changes.entry(uri).or_default().push(TextEdit {
                range: Range::new(at(edit.start), at(edit.end)),
                new_text: params.new_name.clone(),
            });
        }
        Ok(Some(WorkspaceEdit {
            changes: Some(changes),
            ..Default::default()
        }))
    }

    fn inlay_hints(&self, params: &InlayHintParams) -> Vec<InlayHint> {
        let Some((document, found)) = self.inferred(&params.text_document.uri) else {
            return Vec::new();
        };
        let lines: Vec<&str> = document.text.split('\n').collect();
        found
            .iter()
            .filter_map(|d| {
                let range = name_range(&lines, d)?;
                if range.start.line < params.range.start.line
                    || range.start.line > params.range.end.line
                {
                    return None;
                }
                let written = d.annotation.clone()?;
                Some(InlayHint {
                    position: range.end,
                    label: InlayHintLabel::String(format!(": {written}")),
                    kind: Some(InlayHintKind::TYPE),
                    text_edits: None,
                    tooltip: None,
                    padding_left: None,
                    padding_right: None,
                    data: None,
                })
            })
            .collect()
    }

    /// "Add the type" on the declarations of the selected lines.
    fn code_actions(&self, params: &CodeActionParams) -> Vec<CodeActionOrCommand> {
        let uri = &params.text_document.uri;
        let Some((document, found)) = self.inferred(uri) else {
            return Vec::new();
        };
        let Some(project) = document.root.as_ref().and_then(|r| self.projects.get(r)) else {
            return Vec::new();
        };
        let mut actions = Vec::new();
        for declaration in found {
            let line = (declaration.line - 1) as u32;
            if line < params.range.start.line || line > params.range.end.line {
                continue;
            }
            let Some(annotation) = &declaration.annotation else {
                continue;
            };
            // add_type checks again that the type breaks nothing.
            let Ok(typed) = inferred::add_type(
                project,
                &document.res,
                declaration.line,
                Some(&declaration.name),
            ) else {
                continue;
            };
            let edit = WorkspaceEdit {
                changes: Some(HashMap::from([(
                    uri.clone(),
                    vec![TextEdit {
                        range: whole(&document.text),
                        new_text: typed,
                    }],
                )])),
                ..Default::default()
            };
            actions.push(CodeActionOrCommand::CodeAction(CodeAction {
                title: format!("Add the type: {}: {annotation}", declaration.name),
                kind: Some(CodeActionKind::REFACTOR_REWRITE),
                edit: Some(edit),
                ..Default::default()
            }));
        }
        actions
    }

    fn code_lenses(&self, uri: &Url) -> Vec<CodeLens> {
        let Some(document) = self.documents.get(uri) else {
            return Vec::new();
        };
        if document.root.is_none() || !is_test_script(&document.res) {
            return Vec::new();
        }
        vec![CodeLens {
            range: Range::default(),
            command: Some(Command {
                title: "▶ Run tests".to_string(),
                command: RUN_TESTS.to_string(),
                arguments: Some(vec![Value::String(uri.to_string())]),
            }),
            data: None,
        }]
    }

    fn execute(&self, params: &ExecuteCommandParams) -> Result<()> {
        anyhow::ensure!(
            params.command == RUN_TESTS,
            "unknown command {}",
            params.command
        );
        let uri = params
            .arguments
            .first()
            .and_then(Value::as_str)
            .and_then(|uri| Url::parse(uri).ok())
            .context("which script to test")?;
        let document = self.documents.get(&uri).context("the script is not open")?;
        let root = document
            .root
            .as_ref()
            .context("the script is in no project")?;
        let (passed, output) =
            (self.tools.run_tests)(root, document.res.trim_start_matches("res://"))?;
        self.log(&output);
        self.notify::<notification::ShowMessage>(ShowMessageParams {
            typ: if passed {
                MessageType::INFO
            } else {
                MessageType::ERROR
            },
            message: if passed {
                format!("{}: the tests passed", document.res)
            } else {
                format!("{}: tests failed (see the output)", document.res)
            },
        })
    }

    fn notify<N: notification::Notification>(&self, params: N::Params) -> Result<()> {
        self.connection
            .sender
            .send(Notification::new(N::METHOD.to_string(), params).into())?;
        Ok(())
    }

    fn log(&self, message: &str) {
        let _ = self.notify::<notification::LogMessage>(lsp_types::LogMessageParams {
            typ: MessageType::LOG,
            message: message.to_string(),
        });
    }
}

fn editor_range(text: &str, bytes: std::ops::Range<usize>) -> Range {
    let at = |byte| {
        let (line, column) = crate::renaming::position_of(text, byte, crate::renaming::utf16);
        Position::new(line as u32, column as u32)
    };
    Range::new(at(bytes.start), at(bytes.end))
}

/// The project root of a script (the closest folder above with a
/// `project.godot`) and its `res://` path there.
fn locate(uri: &Url) -> (Option<PathBuf>, String) {
    let Ok(path) = uri.to_file_path() else {
        return (None, uri.to_string());
    };
    let root = path
        .ancestors()
        .skip(1)
        .find(|dir| dir.join("project.godot").is_file())
        .map(Path::to_path_buf);
    let res = match root.as_ref().and_then(|root| path.strip_prefix(root).ok()) {
        Some(relative) => format!("res://{}", relative.to_string_lossy().replace('\\', "/")),
        None => path.to_string_lossy().into_owned(),
    };
    (root, res)
}

/// gdtest's test scripts: `test_*.gd`, `*_test.gd`.
fn is_test_script(res: &str) -> bool {
    let file = res.rsplit('/').next().unwrap_or(res);
    let Some(stem) = file.strip_suffix(".gd") else {
        return false;
    };
    stem.starts_with("test_") || stem.ends_with("_test") || stem.ends_with(".test")
}

/// The LSP column (UTF-16 units) of the character at `column` (from 0) of
/// `line`.
fn utf16_column(line: &str, column: usize) -> u32 {
    line.chars()
        .take(column)
        .map(|c| c.len_utf16() as u32)
        .sum()
}

/// The word at a 1-based character column of a line, or the line's text
/// from there when it is no word: what an error underlines.
fn word_range(lines: &[&str], line: u32, column: i32) -> Range {
    let text = lines
        .get(line as usize)
        .copied()
        .unwrap_or("")
        .trim_end_matches('\r');
    let chars: Vec<char> = text.chars().collect();
    let mut start = (column.max(1) - 1) as usize;
    if start >= chars.len() {
        // Past the end, or no column: the line's code.
        start = chars.iter().take_while(|c| c.is_whitespace()).count();
        let end = chars.len();
        return Range::new(
            Position::new(line, utf16_column(text, start)),
            Position::new(line, utf16_column(text, end.max(start))),
        );
    }
    let is_word = |c: &char| c.is_alphanumeric() || *c == '_';
    let mut end = start;
    while end < chars.len() && is_word(&chars[end]) {
        end += 1;
    }
    if end == start {
        // Not a word (a string, an operator): up to the end of the line's
        // code.
        end = chars.len();
    }
    Range::new(
        Position::new(line, utf16_column(text, start)),
        Position::new(line, utf16_column(text, end)),
    )
}

/// Where a declaration's name is: the occurrence of the name on its line
/// closest to the column the analyzer gives.
fn name_range(lines: &[&str], declaration: &inferred::InferredDeclaration) -> Option<Range> {
    let line = (declaration.line - 1) as u32;
    let text = lines.get(line as usize)?.trim_end_matches('\r');
    let chars: Vec<char> = text.chars().collect();
    let name: Vec<char> = declaration.name.chars().collect();
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let wanted = (declaration.column.max(1) - 1) as usize;
    let start = (0..chars.len().saturating_sub(name.len() - 1))
        .filter(|&i| chars[i..].starts_with(&name))
        .filter(|&i| i == 0 || !is_word(chars[i - 1]))
        .filter(|&i| chars.get(i + name.len()).is_none_or(|&c| !is_word(c)))
        .min_by_key(|&i| i.abs_diff(wanted))?;
    Some(Range::new(
        Position::new(line, utf16_column(text, start)),
        Position::new(line, utf16_column(text, start + name.len())),
    ))
}

/// The range of a whole text, for an edit that replaces it.
fn whole(text: &str) -> Range {
    let lines: Vec<&str> = text.split('\n').collect();
    let last = lines.len() - 1;
    Range::new(
        Position::new(0, 0),
        Position::new(last as u32, utf16_column(lines[last], usize::MAX)),
    )
}

/// gdtidy's JSON report as diagnostics.
fn lint_diagnostics(json: &str, text: &str) -> Result<Vec<Diagnostic>> {
    let report: Value = serde_json::from_str(json).context("gdtidy's report is not JSON")?;
    let lines: Vec<&str> = text.split('\n').collect();
    let position = |line: u64, column: u64| {
        let line = line.max(1) - 1;
        let text = lines.get(line as usize).copied().unwrap_or("");
        Position::new(
            line as u32,
            utf16_column(text, (column.max(1) - 1) as usize),
        )
    };
    let mut found = Vec::new();
    for problem in report["diagnostics"].as_array().into_iter().flatten() {
        let number = |key: &str| problem[key].as_u64().unwrap_or(0);
        let start = position(number("line"), number("column"));
        let mut end = position(number("end_line"), number("end_column"));
        if end <= start {
            end = Position::new(
                start.line,
                utf16_column(
                    lines.get(start.line as usize).copied().unwrap_or(""),
                    usize::MAX,
                ),
            );
        }
        let rule = problem["rule"].as_str().unwrap_or("lint");
        found.push(Diagnostic {
            range: Range::new(start, end),
            severity: Some(match problem["severity"].as_str() {
                Some("error") => DiagnosticSeverity::ERROR,
                Some("info") => DiagnosticSeverity::INFORMATION,
                _ => DiagnosticSeverity::WARNING,
            }),
            code: Some(NumberOrString::String(rule.to_string())),
            source: Some("gdtidy".to_string()),
            message: problem["message"].as_str().unwrap_or("").to_string(),
            ..Default::default()
        });
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_and_definition_use_open_buffers_and_utf16() {
        let dir = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        std::fs::write(dir.path().join("project.godot"), "config_version=5\n").unwrap();
        let uri = |name| Url::from_file_path(dir.path().join(name)).unwrap();
        let (connection, _client) = Connection::memory();
        let mut server = Server {
            connection: &connection,
            tools: Tools {
                gdtidy: Box::new(|_| anyhow::bail!("no gdtidy")),
                run_tests: Box::new(|_, _| Ok((true, String::new()))),
            },
            documents: HashMap::new(),
            projects: HashMap::new(),
        };
        let target = uri("target.gd");
        let main = uri("main.gd");
        server.open(target.clone(), "class_name Target\nvar health = 1\n".into());
        server.open(
            main.clone(),
            "func f(t: Target):\n\tprint(\"😀\", t.hea)\n".into(),
        );
        let reply = server
            .request(Request::new(
                1.into(),
                "textDocument/completion".into(),
                serde_json::json!({
                    "textDocument": {"uri": main},
                    "position": {"line": 1, "character": 17},
                }),
            ))
            .unwrap();
        assert_eq!(reply[0]["label"], "health", "{reply}");
        assert_eq!(
            reply[0]["textEdit"],
            serde_json::json!({
                "range": {
                    "start": {"line": 1, "character": 15},
                    "end": {"line": 1, "character": 18},
                },
                "newText": "health",
            })
        );
        server.change(
            &main,
            "func f(t: Target):\n\tprint(\"😀\", t.health)\n".into(),
        );
        server.change(&target, "class_name Target\n\nvar health = 2\n".into());
        let reply = server
            .request(Request::new(
                2.into(),
                "textDocument/definition".into(),
                serde_json::json!({
                    "textDocument": {"uri": main},
                    "position": {"line": 1, "character": 17},
                }),
            ))
            .unwrap();
        assert_eq!(
            reply,
            serde_json::json!({
                "uri": target,
                "range": {
                    "start": {"line": 2, "character": 4},
                    "end": {"line": 2, "character": 10},
                },
            })
        );
        server.change(&main, "func f(node: Node):\n\tnode.add_ch\n".into());
        let reply = server
            .request(Request::new(
                3.into(),
                "textDocument/completion".into(),
                serde_json::json!({
                    "textDocument": {"uri": main},
                    "position": {"line": 1, "character": 12},
                }),
            ))
            .unwrap();
        assert_eq!(reply[0]["label"], "add_child");
        assert_eq!(
            reply[0]["detail"],
            "add_child(node, force_readable_name, internal)"
        );
    }

    #[test]
    fn test_scripts_are_gdtests() {
        assert!(is_test_script("res://test/test_player.gd"));
        assert!(is_test_script("res://player_test.gd"));
        assert!(!is_test_script("res://player.gd"));
        assert!(!is_test_script("res://test_player.tscn"));
    }

    #[test]
    fn columns_count_utf16_units() {
        assert_eq!(utf16_column("é𝄞x", 2), 3);
        assert_eq!(utf16_column("ab", usize::MAX), 2);
    }

    #[test]
    fn errors_underline_their_word() {
        let lines = ["\tvar speed: int = \"fast\""];
        let range = word_range(&lines, 0, 6);
        assert_eq!((range.start.character, range.end.character), (5, 10));
        // Past the end: the line's code.
        let range = word_range(&lines, 0, 99);
        assert_eq!((range.start.character, range.end.character), (1, 24));
    }

    #[test]
    fn warnings_follow_the_project_settings() {
        let dir = std::env::temp_dir().join(format!("gdsuite-lsp-warnings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("project.godot"),
            "[debug]\ngdscript/warnings/unused_variable=2\n",
        )
        .unwrap();
        let (connection, _client) = Connection::memory();
        let mut server = Server {
            connection: &connection,
            tools: Tools {
                gdtidy: Box::new(|_| anyhow::bail!("no gdtidy")),
                run_tests: Box::new(|_, _| Ok((true, String::new()))),
            },
            documents: HashMap::new(),
            projects: HashMap::new(),
        };
        server.projects.insert(dir.clone(), Project::open(&dir));
        let uri = Url::parse("file:///w.gd").unwrap();
        server.documents.insert(
            uri.clone(),
            Document {
                text: "extends Node\n\n\nfunc f(amount: int) -> void:\n\tvar unused := 1\n".into(),
                root: Some(dir.clone()),
                res: "res://w.gd".into(),
                lint: Vec::new(),
            },
        );
        let found: Vec<(u32, Option<DiagnosticSeverity>)> = server
            .diagnostics(&uri)
            .iter()
            .map(|d| (d.range.start.line, d.severity))
            .collect();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            found,
            [
                (4, Some(DiagnosticSeverity::ERROR)),
                (3, Some(DiagnosticSeverity::WARNING))
            ]
        );
    }

    #[test]
    fn whole_text_range() {
        assert_eq!(
            whole("a\nbc"),
            Range::new(Position::new(0, 0), Position::new(1, 2))
        );
        assert_eq!(
            whole("a\n"),
            Range::new(Position::new(0, 0), Position::new(1, 0))
        );
    }

    #[test]
    fn lint_report_to_diagnostics() {
        let json = r#"{"version":1,"diagnostics":[{"path":"a.gd","line":2,"column":1,"end_line":2,"end_column":4,"severity":"warning","rule":"function-name","message":"bad"}]}"#;
        let found = lint_diagnostics(json, "extends Node\nfunc Foo():\n").unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].range.start, Position::new(1, 0));
        assert_eq!(found[0].range.end, Position::new(1, 3));
        assert_eq!(found[0].source.as_deref(), Some("gdtidy"));
    }
}
