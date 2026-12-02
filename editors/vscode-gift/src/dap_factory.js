// SPDX-License-Identifier: MPL-2.0
"use strict";

const vscode = require("vscode");
const path = require("path");

/**
 * Resolve the configured `giftc` executable and arguments for the DAP 1.68 debugger.
 * @param {vscode.DebugSession} session
 */
function resolveDapConfig(session) {
  const config = vscode.workspace.getConfiguration("gift");
  let rawPath = config.get("dap.path", "");
  if (typeof rawPath !== "string" || rawPath.trim() === "") {
    rawPath = config.get("lsp.path", "giftc");
  }
  if (typeof rawPath !== "string" || rawPath.trim() === "") {
    rawPath = "giftc";
  } else {
    rawPath = rawPath.trim();
  }

  const workspaceRoot =
    (session && session.workspaceFolder && session.workspaceFolder.uri.fsPath) ||
    (vscode.workspace.workspaceFolders &&
    vscode.workspace.workspaceFolders.length > 0
      ? vscode.workspace.workspaceFolders[0].uri.fsPath
      : undefined);

  let command = rawPath;
  if (
    workspaceRoot &&
    !path.isAbsolute(rawPath) &&
    (rawPath.includes("/") || rawPath.includes("\\"))
  ) {
    command = path.resolve(workspaceRoot, rawPath);
  }

  const configuredArgs = config.get("dap.args", ["debug", "--dap"]);
  const args =
    Array.isArray(configuredArgs) && configuredArgs.length > 0
      ? configuredArgs.map(String)
      : ["debug", "--dap"];

  const cwd =
    (session &&
      session.configuration &&
      typeof session.configuration.cwd === "string" &&
      session.configuration.cwd.trim() !== "" &&
      session.configuration.cwd) ||
    workspaceRoot;

  return { command, args, cwd };
}

/**
 * Register the DAP 1.68 debug adapter descriptor factory for `gift` debug sessions.
 * @param {vscode.ExtensionContext} context
 */
function registerDapDescriptorFactory(context) {
  if (
    vscode.debug &&
    typeof vscode.debug.registerDebugAdapterDescriptorFactory === "function"
  ) {
    context.subscriptions.push(
      vscode.debug.registerDebugAdapterDescriptorFactory("gift", {
        createDebugAdapterDescriptor(session) {
          const dap = resolveDapConfig(session);
          const options = dap.cwd ? { cwd: dap.cwd } : undefined;
          return new vscode.DebugAdapterExecutable(
            dap.command,
            dap.args,
            options
          );
        },
      })
    );
  }
}

module.exports = {
  resolveDapConfig,
  registerDapDescriptorFactory,
};
