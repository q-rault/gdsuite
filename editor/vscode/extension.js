// Starts `gdsuite lsp` for the Godot projects of the workspace. The server
// does the work: lint problems as you type, compile errors on save, and
// formatting, with each project's gdsuite.toml.
const fs = require("fs");
const path = require("path");
const vscode = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

let client;

/// The gdsuite to run: the `gdsuite.path` setting, then the link the Godot
/// addon keeps in a project's .gdsuite/bin, then `gdsuite` on the PATH.
function findGdsuite() {
  const configured = vscode.workspace.getConfiguration("gdsuite").get("path");
  if (configured) {
    return configured;
  }
  const name = process.platform === "win32" ? "gdsuite.exe" : "gdsuite";
  for (const folder of vscode.workspace.workspaceFolders ?? []) {
    const link = path.join(folder.uri.fsPath, ".gdsuite", "bin", name);
    if (fs.existsSync(link)) {
      return link;
    }
  }
  return "gdsuite";
}

function settings() {
  const config = vscode.workspace.getConfiguration("gdsuite");
  return {
    lintOnType: config.get("lintOnType"),
    compileOnSave: config.get("compileOnSave"),
  };
}

async function start() {
  const command = findGdsuite();
  client = new LanguageClient(
    "gdsuite",
    "GDSuite",
    { command, args: ["lsp"] },
    {
      documentSelector: [{ scheme: "file", language: "gdscript" }],
      initializationOptions: settings(),
      synchronize: { configurationSection: "gdsuite" },
    },
  );
  try {
    await client.start();
  } catch (error) {
    client = undefined;
    const choice = await vscode.window.showErrorMessage(
      `GDSuite could not start ${command}: ${error.message ?? error}. Install gdsuite, or set gdsuite.path.`,
      "Install gdsuite",
      "Open settings",
    );
    if (choice === "Install gdsuite") {
      vscode.env.openExternal(vscode.Uri.parse("https://q-rault.github.io/gdsuite/install"));
    } else if (choice === "Open settings") {
      vscode.commands.executeCommand("workbench.action.openSettings", "gdsuite.path");
    }
  }
}

async function activate(context) {
  context.subscriptions.push(
    vscode.workspace.onDidChangeConfiguration(async (event) => {
      if (event.affectsConfiguration("gdsuite.path")) {
        await client?.stop();
        await start();
      }
    }),
  );
  await start();
}

async function deactivate() {
  await client?.stop();
}

module.exports = { activate, deactivate };
