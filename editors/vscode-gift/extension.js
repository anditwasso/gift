// SPDX-License-Identifier: MPL-2.0
"use strict";

const vscode = require("vscode");
const { GiftLspClient } = require("./src/rpc");
const { LANGUAGE_ID, registerLanguageProviders } = require("./src/providers");
const { registerDapDescriptorFactory } = require("./src/dap_factory");

/** @type {GiftLspClient | null} */
let activeClient = null;

/**
 * VS Code extension activation entrypoint.
 * @param {vscode.ExtensionContext} context
 */
function activate(context) {
  const output = vscode.window.createOutputChannel("Gift Language Server");
  const diagnostics = vscode.languages.createDiagnosticCollection(LANGUAGE_ID);
  const extensionVersion =
    (context.extension &&
      context.extension.packageJSON &&
      context.extension.packageJSON.version) ||
    "0.1.0";

  const client = new GiftLspClient(diagnostics, output, extensionVersion);
  activeClient = client;

  context.subscriptions.push(output, diagnostics);

  // Document lifecycle synchronization.
  context.subscriptions.push(
    vscode.workspace.onDidOpenTextDocument((doc) => {
      if (doc.languageId === LANGUAGE_ID) {
        client.didOpen(doc);
      }
    }),
    vscode.workspace.onDidChangeTextDocument((event) => {
      if (event.document.languageId === LANGUAGE_ID && event.contentChanges.length > 0) {
        client.didChange(event);
      }
    }),
    vscode.workspace.onDidCloseTextDocument((doc) => {
      if (doc.languageId === LANGUAGE_ID) {
        client.didClose(doc);
      }
    })
  );

  // Language feature providers.
  registerLanguageProviders(context, client);

  // Restart command and configuration reload handler.
  context.subscriptions.push(
    vscode.commands.registerCommand("gift.lsp.restart", async () => {
      await client.stop();
      await client.start();
    }),
    vscode.workspace.onDidChangeConfiguration(async (event) => {
      if (
        event.affectsConfiguration("gift.lsp.path") ||
        event.affectsConfiguration("gift.lsp.serverArgs") ||
        event.affectsConfiguration("gift.lsp.enabled") ||
        event.affectsConfiguration("gift.lsp.trace.server")
      ) {
        await client.stop();
        await client.start();
      }
    })
  );

  // DAP 1.68 debug adapter descriptor factory.
  registerDapDescriptorFactory(context);

  client.start();
}

/**
 * VS Code extension deactivation entrypoint.
 */
async function deactivate() {
  if (activeClient) {
    const client = activeClient;
    activeClient = null;
    await client.stop();
  }
}

module.exports = {
  activate,
  deactivate,
};
