// Starts `gdsuite lsp` for GDScript files: errors and warnings as Godot
// reports them, gdtidy's lint and formatting, inferred types, and tests.
"use strict";

const vscode = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

let client;

function start(context) {
  const command = vscode.workspace.getConfiguration("gdsuite").get("path") || "gdsuite";
  client = new LanguageClient(
    "gdsuite",
    "gdsuite",
    { command, args: ["lsp"] },
    {
      documentSelector: [{ language: "gdscript" }],
      synchronize: {
        fileEvents: vscode.workspace.createFileSystemWatcher("**/{*.gd,project.godot}"),
      },
    },
  );
  return client.start().catch((error) => {
    vscode.window
      .showErrorMessage(
        `gdsuite could not start (${command} lsp): ${error.message}. Install gdsuite, or set gdsuite.path.`,
        "Install gdsuite",
      )
      .then((choice) => {
        if (choice) {
          vscode.env.openExternal(vscode.Uri.parse("https://q-rault.github.io/gdsuite/install"));
        }
      });
  });
}

async function restart(context) {
  if (client) {
    // A client that never started (gdsuite not found) can't be stopped.
    await client.stop().catch(() => {});
    client = undefined;
  }
  await start(context);
}

function activate(context) {
  context.subscriptions.push(
    vscode.commands.registerCommand("gdsuite.restart", () => restart(context)),
    vscode.workspace.onDidChangeConfiguration((event) => {
      if (event.affectsConfiguration("gdsuite.path")) {
        restart(context);
      }
    }),
  );
  return start(context);
}

function deactivate() {
  return client ? client.stop() : undefined;
}

module.exports = { activate, deactivate };
