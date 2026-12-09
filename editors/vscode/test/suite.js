"use strict";

const assert = require("assert");
const path = require("path");
const vscode = require("vscode");

exports.run = async function () {
  // gdsuite.path, as a user who installs gdsuite after the extension; then a
  // restart.
  await vscode.workspace
    .getConfiguration("gdsuite")
    .update("path", process.env.GDSUITE, vscode.ConfigurationTarget.Global);
  await vscode.commands.executeCommand("gdsuite.restart");
  const file = vscode.Uri.file(path.resolve(__dirname, "fixture", "player.gd"));
  await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(file));
  let diagnostics = [];
  for (let i = 0; i < 120 && diagnostics.length < 2; i++) {
    await new Promise((resolve) => setTimeout(resolve, 500));
    diagnostics = vscode.languages.getDiagnostics(file).filter((d) => d.source === "gdscript");
  }
  const found = diagnostics
    .map((d) => `${d.range.start.line + 1} ${vscode.DiagnosticSeverity[d.severity]} ${d.code}`)
    .sort();
  console.log(found);
  assert.deepStrictEqual(found, ["4 Warning unused-parameter", "5 Error undefined"]);
};
