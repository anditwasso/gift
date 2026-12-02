// SPDX-License-Identifier: MPL-2.0
"use strict";

const vscode = require("vscode");
const cp = require("child_process");
const path = require("path");
const { LANGUAGE_ID, toLspRange, fromLspDiagnostic } = require("./providers");

const MAX_CONTENT_LENGTH = 16 * 1024 * 1024;
const MAX_BUFFER_BYTES = MAX_CONTENT_LENGTH + 64 * 1024;
const REQUEST_TIMEOUT_MS = 10000;
const SHUTDOWN_TIMEOUT_MS = 2000;

/**
 * Resolve the configured `giftc` executable and LSP server arguments.
 */
function resolveServerConfig() {
  const config = vscode.workspace.getConfiguration("gift");
  const enabled = config.get("lsp.enabled", true);

  let rawPath = config.get("lsp.path", "giftc");

  if (typeof rawPath !== "string" || rawPath.trim() === "") {
    rawPath = "giftc";
  } else {
    rawPath = rawPath.trim();
  }

  const workspaceRoot =
    vscode.workspace.workspaceFolders &&
    vscode.workspace.workspaceFolders.length > 0
      ? vscode.workspace.workspaceFolders[0].uri.fsPath
      : undefined;

  let command = rawPath;
  if (
    workspaceRoot &&
    !path.isAbsolute(rawPath) &&
    (rawPath.includes("/") || rawPath.includes("\\"))
  ) {
    command = path.resolve(workspaceRoot, rawPath);
  }

  const configuredArgs = config.get("lsp.serverArgs", ["lsp"]);
  const args =
    Array.isArray(configuredArgs) && configuredArgs.length > 0
      ? configuredArgs.map(String)
      : ["lsp"];

  const trace = config.get("lsp.trace.server", "off");

  return { enabled, command, args, cwd: workspaceRoot, trace };
}

/**
 * Parse the numeric Content-Length header from an LSP header block.
 * @param {string} headerText
 * @returns {number | null}
 */
function parseContentLength(headerText) {
  const lines = headerText.split(/\r?\n/);
  for (const line of lines) {
    const match = /^content-length\s*:\s*(\d+)\s*$/i.exec(line);
    if (match) {
      return Number.parseInt(match[1], 10);
    }
  }
  return null;
}

/**
 * Zero-dependency JSON-RPC 2.0 stdio LSP client for `giftc lsp`.
 */
class GiftLspClient {
  /**
   * @param {vscode.DiagnosticCollection} diagnostics
   * @param {vscode.OutputChannel} output
   * @param {string} extensionVersion
   */
  constructor(diagnostics, output, extensionVersion) {
    this.diagnostics = diagnostics;
    this.output = output;
    this.extensionVersion = extensionVersion;

    /** @type {cp.ChildProcessWithoutNullStreams | null} */
    this.process = null;
    this.nextId = 1;
    /** @type {Map<number, { resolve: Function, reject: Function, timer: NodeJS.Timeout, method: string }>} */
    this.pending = new Map();
    /** @type {Buffer} */
    this.readBuffer = Buffer.alloc(0);
    this.discardRemaining = 0;
    this.ready = false;
    this.stopping = false;
    this.trace = "off";
    /** @type {any} */
    this.serverCapabilities = {};
    /** @type {Promise<void> | null} */
    this.startPromise = null;
  }

  /**
   * Start the `giftc lsp` child process and perform the LSP initialize handshake.
   */
  async start() {
    if (this.startPromise) {
      return this.startPromise;
    }

    const cfg = resolveServerConfig();
    this.trace = cfg.trace;
    if (!cfg.enabled) {
      this.log("Gift LSP client is disabled via gift.lsp.enabled.");
      return;
    }

    this.stopping = false;
    this.ready = false;
    this.readBuffer = Buffer.alloc(0);
    this.discardRemaining = 0;

    this.startPromise = this._spawnAndInitialize(cfg).catch((err) => {
      this.log(`Failed to start Gift LSP server: ${err.message}`);
      this.startPromise = null;
    });

    return this.startPromise;
  }

  /**
   * @param {{ command: string, args: string[], cwd?: string }} cfg
   */
  async _spawnAndInitialize(cfg) {
    this.log(`Starting Gift LSP: ${cfg.command} ${cfg.args.join(" ")}`);

    const child = cp.spawn(cfg.command, cfg.args, {
      cwd: cfg.cwd,
      stdio: ["pipe", "pipe", "pipe"],
    });
    this.process = child;

    child.stdout.on("data", (chunk) => {
      this._onStdout(chunk);
    });

    child.stderr.on("data", (chunk) => {
      const text = chunk.toString("utf8").trimEnd();
      if (text.length > 0) {
        this.output.appendLine(`[stderr] ${text}`);
      }
    });

    child.on("error", (err) => {
      this.ready = false;
      this._rejectAllPending(err);
      if (err && err.code === "ENOENT") {
        const msg = `Could not launch Gift Language Server ("${cfg.command}" not found). Set "gift.lsp.path" to your giftc binary.`;
        this.log(msg);
        vscode.window.showWarningMessage(msg);
      } else {
        this.log(`Gift LSP process error: ${err.message}`);
      }
    });

    child.on("close", (code, signal) => {
      this.ready = false;
      this.process = null;
      this.startPromise = null;
      this._rejectAllPending(
        new Error(`Gift LSP exited (code=${code}, signal=${signal})`)
      );
      if (!this.stopping) {
        this.log(
          `Gift LSP process exited unexpectedly (code=${code}, signal=${signal}).`
        );
      }
    });

    const folders = vscode.workspace.workspaceFolders || [];
    const rootUri = folders.length > 0 ? folders[0].uri.toString() : null;

    const initParams = {
      processId: process.pid,
      clientInfo: {
        name: "vscode-gift",
        version: this.extensionVersion,
      },
      rootUri,
      rootPath: folders.length > 0 ? folders[0].uri.fsPath : null,
      workspaceFolders: folders.map((f) => ({
        uri: f.uri.toString(),
        name: f.name,
      })),
      capabilities: {
        textDocument: {
          synchronization: {
            dynamicRegistration: false,
            willSave: false,
            willSaveWaitUntil: false,
            didSave: false,
          },
          hover: {
            contentFormat: ["markdown", "plaintext"],
          },
          completion: {
            completionItem: {
              snippetSupport: true,
              documentationFormat: ["markdown", "plaintext"],
            },
          },
          definition: {
            linkSupport: true,
          },
          references: {},
          documentSymbol: {
            hierarchicalDocumentSymbolSupport: true,
          },
          inlayHint: {},
          rename: {
            prepareSupport: true,
          },
          formatting: {},
          signatureHelp: {
            signatureInformation: {
              documentationFormat: ["markdown", "plaintext"],
              parameterInformation: {
                labelOffsetSupport: true,
              },
            },
          },
          codeAction: {
            codeActionLiteralSupport: {
              codeActionKind: {
                valueSet: [
                  "",
                  "quickfix",
                  "refactor",
                  "refactor.extract",
                  "refactor.inline",
                  "refactor.rewrite",
                  "source",
                  "source.organizeImports",
                ],
              },
            },
          },
          publishDiagnostics: {
            relatedInformation: true,
            tagSupport: { valueSet: [1, 2] },
          },
        },
      },
    };

    const initResult = await this._sendRequestInternal("initialize", initParams);
    this.serverCapabilities =
      (initResult && initResult.capabilities) || {};
    this._sendNotificationInternal("initialized", {});
    this.ready = true;
    this.log("Gift LSP initialized.");

    // Synchronize any already-open Gift documents.
    for (const doc of vscode.workspace.textDocuments) {
      if (doc.languageId === LANGUAGE_ID) {
        this.didOpen(doc);
      }
    }
  }

  /**
   * Gracefully shut down the LSP server (`shutdown` request + `exit` notification).
   */
  async stop() {
    this.stopping = true;
    this.ready = false;
    this.startPromise = null;
    this.diagnostics.clear();

    const child = this.process;
    if (!child) {
      return;
    }

    try {
      await Promise.race([
        this._sendRequestInternal("shutdown", null),
        new Promise((resolve) => setTimeout(resolve, SHUTDOWN_TIMEOUT_MS)),
      ]);
      this._sendNotificationInternal("exit", null);
    } catch (_) {
      // Ignore transport errors during shutdown.
    }

    this._rejectAllPending(new Error("Gift LSP client stopped"));

    try {
      if (child.stdin && !child.stdin.destroyed) {
        child.stdin.end();
      }
    } catch (_) {
      // Ignore close errors.
    }

    await new Promise((resolve) => {
      if (child.exitCode !== null || child.killed) {
        resolve();
        return;
      }
      const killTimer = setTimeout(() => {
        try {
          child.kill("SIGTERM");
        } catch (_) {
          // Ignore kill errors.
        }
        resolve();
      }, 500);
      child.once("close", () => {
        clearTimeout(killTimer);
        resolve();
      });
    });

    this.process = null;
  }

  /**
   * Send a JSON-RPC request once the server is initialized.
   * @param {string} method
   * @param {any} params
   * @param {vscode.CancellationToken} [token]
   */
  async sendRequest(method, params, token) {
    if (!this.ready || !this.process) {
      return null;
    }
    if (token && token.isCancellationRequested) {
      return null;
    }
    try {
      return await this._sendRequestInternal(method, params, token);
    } catch (err) {
      if (this.trace !== "off") {
        this.log(`Request ${method} failed: ${err.message}`);
      }
      return null;
    }
  }

  /**
   * Send `textDocument/didOpen`.
   * @param {vscode.TextDocument} doc
   */
  didOpen(doc) {
    if (!this.ready || !this.process || doc.languageId !== LANGUAGE_ID) {
      return;
    }
    this._sendNotificationInternal("textDocument/didOpen", {
      textDocument: {
        uri: doc.uri.toString(),
        languageId: LANGUAGE_ID,
        version: doc.version,
        text: doc.getText(),
      },
    });
  }

  /**
   * Send `textDocument/didChange` using standard LSP incremental `contentChanges`
   * (with `range`, `rangeLength`, and `text`), falling back to full-document sync
   * only when the server explicitly negotiates `TextDocumentSyncKind.Full` (1).
   * @param {vscode.TextDocumentChangeEvent | vscode.TextDocument} eventOrDoc
   */
  didChange(eventOrDoc) {
    const isEvent =
      eventOrDoc &&
      typeof eventOrDoc === "object" &&
      "document" in eventOrDoc &&
      Array.isArray(eventOrDoc.contentChanges);
    const doc = isEvent ? eventOrDoc.document : eventOrDoc;
    if (!this.ready || !this.process || !doc || doc.languageId !== LANGUAGE_ID) {
      return;
    }

    const rawSync =
      this.serverCapabilities && this.serverCapabilities.textDocumentSync;
    const syncKind =
      typeof rawSync === "number"
        ? rawSync
        : rawSync && typeof rawSync.change === "number"
        ? rawSync.change
        : 2; // Default to LSP TextDocumentSyncKind.Incremental (2)

    if (syncKind === 0) {
      return;
    }

    const rawChanges = isEvent ? eventOrDoc.contentChanges : [];
    if (isEvent && rawChanges.length === 0) {
      return;
    }

    const contentChanges =
      syncKind === 1 || rawChanges.length === 0
        ? [{ text: doc.getText() }]
        : rawChanges.map((change) => ({
            range: toLspRange(change.range),
            rangeLength: change.rangeLength,
            text: change.text,
          }));

    this._sendNotificationInternal("textDocument/didChange", {
      textDocument: {
        uri: doc.uri.toString(),
        version: doc.version,
      },
      contentChanges,
    });
  }

  /**
   * Send `textDocument/didClose` and clear diagnostics for the closed URI.
   * @param {vscode.TextDocument} doc
   */
  didClose(doc) {
    this.diagnostics.delete(doc.uri);
    if (!this.ready || !this.process || doc.languageId !== LANGUAGE_ID) {
      return;
    }
    this._sendNotificationInternal("textDocument/didClose", {
      textDocument: {
        uri: doc.uri.toString(),
      },
    });
  }

  /**
   * @param {string} method
   * @param {any} params
   * @param {vscode.CancellationToken} [token]
   */
  _sendRequestInternal(method, params, token) {
    return new Promise((resolve, reject) => {
      if (!this.process || !this.process.stdin || this.process.stdin.destroyed) {
        reject(new Error("Gift LSP process is not running"));
        return;
      }

      const id = this.nextId++;
      const timer = setTimeout(() => {
        if (this.pending.delete(id)) {
          reject(new Error(`LSP request "${method}" timed out`));
        }
      }, REQUEST_TIMEOUT_MS);

      let cancelSub = null;
      const cleanup = () => {
        clearTimeout(timer);
        if (cancelSub) {
          cancelSub.dispose();
          cancelSub = null;
        }
      };

      this.pending.set(id, {
        method,
        timer,
        resolve: (value) => {
          cleanup();
          resolve(value);
        },
        reject: (err) => {
          cleanup();
          reject(err);
        },
      });

      if (token) {
        cancelSub = token.onCancellationRequested(() => {
          if (this.pending.delete(id)) {
            cleanup();
            this._sendNotificationInternal("$/cancelRequest", { id });
            resolve(null);
          }
        });
      }

      this._writeFrame({
        jsonrpc: "2.0",
        id,
        method,
        params,
      });
    });
  }

  /**
   * @param {string} method
   * @param {any} params
   */
  _sendNotificationInternal(method, params) {
    if (!this.process || !this.process.stdin || this.process.stdin.destroyed) {
      return;
    }
    this._writeFrame({
      jsonrpc: "2.0",
      method,
      params,
    });
  }

  /**
   * Write a Content-Length framed JSON-RPC 2.0 message to the child process stdin.
   * @param {object} payload
   */
  _writeFrame(payload) {
    if (!this.process || !this.process.stdin || this.process.stdin.destroyed) {
      return;
    }
    const json = JSON.stringify(payload);
    if (this.trace === "verbose") {
      this.log(`[client -> server] ${json}`);
    } else if (this.trace === "messages") {
      this.log(`[client -> server] ${payload.method || "response"}`);
    }
    const body = Buffer.from(json, "utf8");
    const header = Buffer.from(
      `Content-Length: ${body.length}\r\n\r\n`,
      "ascii"
    );
    try {
      this.process.stdin.write(Buffer.concat([header, body]));
    } catch (err) {
      this.log(`Failed writing to Gift LSP stdin: ${err.message}`);
    }
  }

  /**
   * Parse incoming Content-Length framed JSON-RPC 2.0 messages with a bounded buffer.
   * @param {Buffer} chunk
   */
  _onStdout(chunk) {
    if (this.discardRemaining > 0) {
      if (chunk.length <= this.discardRemaining) {
        this.discardRemaining -= chunk.length;
        return;
      }
      chunk = chunk.subarray(this.discardRemaining);
      this.discardRemaining = 0;
    }

    if (this.readBuffer.length + chunk.length > MAX_BUFFER_BYTES) {
      this.log(
        `LSP stdout buffer exceeded ${MAX_BUFFER_BYTES} bytes; resetting buffer.`
      );
      this.readBuffer = Buffer.alloc(0);
      this.discardRemaining = 0;
      return;
    }

    this.readBuffer = Buffer.concat([this.readBuffer, chunk]);

    while (this.readBuffer.length > 0) {
      const crlfIndex = this.readBuffer.indexOf("\r\n\r\n");
      const lfIndex = this.readBuffer.indexOf("\n\n");
      let sepIndex = -1;
      let sepLength = 0;
      if (crlfIndex !== -1 && (lfIndex === -1 || crlfIndex < lfIndex)) {
        sepIndex = crlfIndex;
        sepLength = 4;
      } else if (lfIndex !== -1) {
        sepIndex = lfIndex;
        sepLength = 2;
      }
      if (sepIndex === -1) {
        return;
      }

      const headerText = this.readBuffer.subarray(0, sepIndex).toString("ascii");
      const contentLength = parseContentLength(headerText);
      if (contentLength === null || contentLength < 0) {
        this.log(
          `Invalid LSP Content-Length header (${contentLength}); clearing buffer.`
        );
        this.readBuffer = Buffer.alloc(0);
        this.discardRemaining = 0;
        return;
      }
      if (contentLength > MAX_CONTENT_LENGTH) {
        this.log(
          `Oversized LSP Content-Length header (${contentLength} > ${MAX_CONTENT_LENGTH}); skipping complete frame.`
        );
        const bodyStart = sepIndex + sepLength;
        const availableBody = this.readBuffer.length - bodyStart;
        if (availableBody >= contentLength) {
          this.readBuffer = this.readBuffer.subarray(bodyStart + contentLength);
          continue;
        }
        this.discardRemaining = contentLength - availableBody;
        this.readBuffer = Buffer.alloc(0);
        return;
      }

      const bodyStart = sepIndex + sepLength;
      const frameEnd = bodyStart + contentLength;
      if (this.readBuffer.length < frameEnd) {
        return;
      }

      const bodyText = this.readBuffer
        .subarray(bodyStart, frameEnd)
        .toString("utf8");
      this.readBuffer = this.readBuffer.subarray(frameEnd);

      try {
        const message = JSON.parse(bodyText);
        this._handleMessage(message);
      } catch (err) {
        this.log(`Failed to parse LSP JSON message: ${err.message}`);
      }
    }
  }

  /**
   * Dispatch a decoded JSON-RPC 2.0 message from `giftc lsp`.
   * @param {any} msg
   */
  _handleMessage(msg) {
    if (!msg || typeof msg !== "object") {
      return;
    }
    if (this.trace === "verbose") {
      this.log(`[server -> client] ${JSON.stringify(msg)}`);
    } else if (this.trace === "messages") {
      this.log(
        `[server -> client] ${msg.method ? msg.method : `response #${msg.id}`}`
      );
    }

    // Response to an outstanding client request.
    if (msg.id !== undefined && msg.method === undefined) {
      const entry = this.pending.get(msg.id);
      if (!entry) {
        return;
      }
      this.pending.delete(msg.id);
      if (msg.error) {
        entry.reject(
          new Error(
            msg.error.message || `LSP error ${msg.error.code || "unknown"}`
          )
        );
      } else {
        entry.resolve(msg.result);
      }
      return;
    }

    // Server-initiated notification.
    if (typeof msg.method === "string") {
      if (msg.method === "textDocument/publishDiagnostics" && msg.params) {
        this._handlePublishDiagnostics(msg.params);
      } else if (
        (msg.method === "window/logMessage" ||
          msg.method === "window/showMessage") &&
        msg.params
      ) {
        const text = String(msg.params.message || "");
        this.log(`[server] ${text}`);
        if (msg.method === "window/showMessage") {
          if (msg.params.type === 1) {
            vscode.window.showErrorMessage(text);
          } else if (msg.params.type === 2) {
            vscode.window.showWarningMessage(text);
          } else {
            vscode.window.showInformationMessage(text);
          }
        }
      }
    }
  }

  /**
   * Translate `textDocument/publishDiagnostics` into VS Code's DiagnosticCollection.
   * @param {{ uri?: string, diagnostics?: any[] }} params
   */
  _handlePublishDiagnostics(params) {
    if (!params || typeof params.uri !== "string") {
      return;
    }
    const uri = vscode.Uri.parse(params.uri);
    const items = Array.isArray(params.diagnostics)
      ? params.diagnostics.map(fromLspDiagnostic)
      : [];
    this.diagnostics.set(uri, items);
  }

  /**
   * @param {Error} err
   */
  _rejectAllPending(err) {
    for (const [id, entry] of this.pending.entries()) {
      clearTimeout(entry.timer);
      entry.reject(err);
      this.pending.delete(id);
    }
  }

  /**
   * @param {string} line
   */
  log(line) {
    this.output.appendLine(line);
  }
}

module.exports = {
  MAX_CONTENT_LENGTH,
  MAX_BUFFER_BYTES,
  REQUEST_TIMEOUT_MS,
  SHUTDOWN_TIMEOUT_MS,
  resolveServerConfig,
  parseContentLength,
  GiftLspClient,
};
