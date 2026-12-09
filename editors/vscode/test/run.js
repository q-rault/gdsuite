// Opens test/fixture in VS Code with this extension, and checks that
// gdsuite's diagnostics reach player.gd. GDSUITE: the gdsuite to start.
"use strict";

const path = require("path");
const { runTests } = require("@vscode/test-electron");

runTests({
  extensionDevelopmentPath: path.resolve(__dirname, ".."),
  extensionTestsPath: path.resolve(__dirname, "suite.js"),
  launchArgs: [path.resolve(__dirname, "fixture"), "--disable-extensions"],
}).catch((error) => {
  console.error(error);
  process.exit(1);
});
