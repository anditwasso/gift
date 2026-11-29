// SPDX-License-Identifier: MPL-2.0
"use strict";

const vscode = require("vscode");
const cp = require("child_process");
const path = require("path");

const LANGUAGE_ID = "gift";
const DOCUMENT_SELECTOR = [
  { language: LANGUAGE_ID, scheme: "file" },
  { language: LANGUAGE_ID, scheme: "untitled" },
];

const MAX_CONTENT_LENGTH = 16 * 1024 * 1024;
const MAX_BUFFER_BYTES = MAX_CONTENT_LENGTH + 64 * 1024;
const REQUEST_TIMEOUT_MS = 10000;
const SHUTDOWN_TIMEOUT_MS = 2000;

/** @type {GiftLspClient | null} */
let activeClient = null;

/**
 * Convert a VS Code Position to an LSP Position.
 * @param {vscode.Position} pos
 */
function toLspPosition(pos) {
  return { line: pos.line, character: pos.character };
}

/**
 * Convert an LSP Position to a VS Code Position.
 * @param {{ line?: number, character?: number } | null | undefined} pos
 */
function fromLspPosition(pos) {
  const line = pos && typeof pos.line === "number" ? Math.max(0, pos.line) : 0;
  const character =
    pos && typeof pos.character === "number" ? Math.max(0, pos.character) : 0;
  return new vscode.Position(line, character);
}

/**
 * Convert a VS Code Range to an LSP Range.
 * @param {vscode.Range} range
 */
function toLspRange(range) {
  return {
    start: toLspPosition(range.start),
    end: toLspPosition(range.end),
  };
}

/**
 * Convert an LSP Range to a VS Code Range.
 * @param {{ start?: any, end?: any } | null | undefined} range
 */
function fromLspRange(range) {
  if (!range) {
    return new vscode.Range(0, 0, 0, 0);
  }
  return new vscode.Range(
    fromLspPosition(range.start),
    fromLspPosition(range.end)
  );
}

/**
 * Convert an LSP DiagnosticSeverity (1-4) to a VS Code DiagnosticSeverity.
 * @param {number | undefined} severity
 */
function fromLspSeverity(severity) {
  switch (severity) {
    case 1:
      return vscode.DiagnosticSeverity.Error;
    case 2:
      return vscode.DiagnosticSeverity.Warning;
    case 3:
      return vscode.DiagnosticSeverity.Information;
    case 4:
      return vscode.DiagnosticSeverity.Hint;
    default:
      return vscode.DiagnosticSeverity.Error;
  }
}

/**
 * Convert a VS Code DiagnosticSeverity to an LSP DiagnosticSeverity (1-4).
 * @param {vscode.DiagnosticSeverity} severity
 */
function toLspSeverity(severity) {
  switch (severity) {
    case vscode.DiagnosticSeverity.Error:
      return 1;
    case vscode.DiagnosticSeverity.Warning:
      return 2;
    case vscode.DiagnosticSeverity.Information:
      return 3;
    case vscode.DiagnosticSeverity.Hint:
      return 4;
    default:
      return 1;
  }
}

/**
 * Convert an LSP Diagnostic to a VS Code Diagnostic.
 * @param {any} diag
 */
function fromLspDiagnostic(diag) {
  const range = fromLspRange(diag.range);
  const message = typeof diag.message === "string" ? diag.message : "";
  const severity = fromLspSeverity(diag.severity);
  const result = new vscode.Diagnostic(range, message, severity);

  if (diag.code !== undefined && diag.code !== null) {
    result.code = diag.code;
  }
  result.source = typeof diag.source === "string" ? diag.source : LANGUAGE_ID;

  if (Array.isArray(diag.tags)) {
    const tags = [];
    for (const tag of diag.tags) {
      if (tag === 1) {
        tags.push(vscode.DiagnosticTag.Unnecessary);
      } else if (tag === 2) {
        tags.push(vscode.DiagnosticTag.Deprecated);
      }
    }
    if (tags.length > 0) {
      result.tags = tags;
    }
  }

  if (Array.isArray(diag.relatedInformation)) {
    const related = [];
    for (const info of diag.relatedInformation) {
      if (info && info.location && info.location.uri) {
        const loc = new vscode.Location(
          vscode.Uri.parse(info.location.uri),
          fromLspRange(info.location.range)
        );
        related.push(
          new vscode.DiagnosticRelatedInformation(loc, String(info.message || ""))
        );
      }
    }
    if (related.length > 0) {
      result.relatedInformation = related;
    }
  }

  return result;
}

/**
 * Convert a VS Code Diagnostic to an LSP Diagnostic for codeAction context.
 * @param {vscode.Diagnostic} diag
 */
function toLspDiagnostic(diag) {
  const out = {
    range: toLspRange(diag.range),
    severity: toLspSeverity(diag.severity),
    message: diag.message,
  };
  if (diag.source) {
    out.source = diag.source;
  }
  if (diag.code !== undefined) {
    out.code =
      typeof diag.code === "object" && diag.code !== null && "value" in diag.code
        ? diag.code.value
        : diag.code;
  }
  return out;
}

/**
 * Convert LSP MarkupContent / MarkedString into a VS Code MarkdownString or string.
 * @param {any} content
 * @returns {vscode.MarkdownString | string | undefined}
 */
function fromLspMarkup(content) {
  if (!content) {
    return undefined;
  }
  if (typeof content === "string") {
    return new vscode.MarkdownString(content);
  }
  if (Array.isArray(content)) {
    const parts = [];
    for (const item of content) {
      if (typeof item === "string") {
        parts.push(item);
      } else if (item && typeof item.value === "string") {
        if (item.language) {
          parts.push("```" + item.language + "\n" + item.value + "\n```");
        } else {
          parts.push(item.value);
        }
      }
    }
    return new vscode.MarkdownString(parts.join("\n\n"));
  }
  if (typeof content === "object" && typeof content.value === "string") {
    if (content.kind === "plaintext") {
      return content.value;
    }
    if (content.language) {
      return new vscode.MarkdownString(
        "```" + content.language + "\n" + content.value + "\n```"
      );
    }
    return new vscode.MarkdownString(content.value);
  }
  return undefined;
}

/**
 * Convert an LSP Hover response into a VS Code Hover.
 * @param {any} result
 */
function fromLspHover(result) {
  if (!result || result.contents === undefined || result.contents === null) {
    return null;
  }
  const contents = fromLspMarkup(result.contents);
  if (!contents) {
    return null;
  }
  const range = result.range ? fromLspRange(result.range) : undefined;
  return new vscode.Hover(contents, range);
}

/**
 * Convert an LSP Location or LocationLink into a VS Code Location or LocationLink.
 * @param {any} item
 */
function fromLspLocationOrLink(item) {
  if (!item || typeof item !== "object") {
    return null;
  }
  if (typeof item.targetUri === "string") {
    return {
      originSelectionRange: item.originSelectionRange
        ? fromLspRange(item.originSelectionRange)
        : undefined,
      targetUri: vscode.Uri.parse(item.targetUri),
      targetRange: fromLspRange(item.targetRange),
      targetSelectionRange: item.targetSelectionRange
        ? fromLspRange(item.targetSelectionRange)
        : undefined,
    };
  }
  if (typeof item.uri === "string") {
    return new vscode.Location(
      vscode.Uri.parse(item.uri),
      fromLspRange(item.range)
    );
  }
  return null;
}

/**
 * Convert an LSP definition response into VS Code Location(s) / LocationLink(s).
 * @param {any} result
 */
function fromLspDefinition(result) {
  if (!result) {
    return null;
  }
  if (Array.isArray(result)) {
    const converted = result
      .map(fromLspLocationOrLink)
      .filter((entry) => entry !== null);
    return converted.length > 0 ? converted : null;
  }
  return fromLspLocationOrLink(result);
}

/**
 * Map LSP CompletionItemKind (1..25) to VS Code CompletionItemKind.
 * @param {number | undefined} kind
 */
function fromLspCompletionKind(kind) {
  const map = {
    1: vscode.CompletionItemKind.Text,
    2: vscode.CompletionItemKind.Method,
    3: vscode.CompletionItemKind.Function,
    4: vscode.CompletionItemKind.Constructor,
    5: vscode.CompletionItemKind.Field,
    6: vscode.CompletionItemKind.Variable,
    7: vscode.CompletionItemKind.Class,
    8: vscode.CompletionItemKind.Interface,
    9: vscode.CompletionItemKind.Module,
    10: vscode.CompletionItemKind.Property,
    11: vscode.CompletionItemKind.Unit,
    12: vscode.CompletionItemKind.Value,
    13: vscode.CompletionItemKind.Enum,
    14: vscode.CompletionItemKind.Keyword,
    15: vscode.CompletionItemKind.Snippet,
    16: vscode.CompletionItemKind.Color,
    17: vscode.CompletionItemKind.File,
    18: vscode.CompletionItemKind.Reference,
    19: vscode.CompletionItemKind.Folder,
    20: vscode.CompletionItemKind.EnumMember,
    21: vscode.CompletionItemKind.Constant,
    22: vscode.CompletionItemKind.Struct,
    23: vscode.CompletionItemKind.Event,
    24: vscode.CompletionItemKind.Operator,
    25: vscode.CompletionItemKind.TypeParameter,
  };
  return kind && map[kind] !== undefined
    ? map[kind]
    : vscode.CompletionItemKind.Text;
}

/**
 * Convert an LSP TextEdit to a VS Code TextEdit.
 * @param {any} edit
 */
function fromLspTextEdit(edit) {
  return new vscode.TextEdit(
    fromLspRange(edit.range),
    typeof edit.newText === "string" ? edit.newText : ""
  );
}

/**
 * Convert an LSP CompletionItem to a VS Code CompletionItem.
 * @param {any} item
 */
function fromLspCompletionItem(item) {
  const label = typeof item.label === "string" ? item.label : "";
  const completion = new vscode.CompletionItem(
    label,
    fromLspCompletionKind(item.kind)
  );
  if (typeof item.detail === "string") {
    completion.detail = item.detail;
  }
  if (item.documentation) {
    completion.documentation = fromLspMarkup(item.documentation);
  }
  if (typeof item.sortText === "string") {
    completion.sortText = item.sortText;
  }
  if (typeof item.filterText === "string") {
    completion.filterText = item.filterText;
  }
  if (typeof item.preselect === "boolean") {
    completion.preselect = item.preselect;
  }
  if (typeof item.insertText === "string") {
    completion.insertText =
      item.insertTextFormat === 2
        ? new vscode.SnippetString(item.insertText)
        : item.insertText;
  }
  if (item.textEdit && item.textEdit.range) {
    completion.range = fromLspRange(item.textEdit.range);
    const newText =
      typeof item.textEdit.newText === "string" ? item.textEdit.newText : "";
    completion.insertText =
      item.insertTextFormat === 2
        ? new vscode.SnippetString(newText)
        : newText;
  }
  if (Array.isArray(item.additionalTextEdits)) {
    completion.additionalTextEdits = item.additionalTextEdits.map(fromLspTextEdit);
  }
  if (Array.isArray(item.commitCharacters)) {
    completion.commitCharacters = item.commitCharacters;
  }
  return completion;
}

/**
 * Convert an LSP completion response into a VS Code CompletionList.
 * @param {any} result
 */
function fromLspCompletion(result) {
  if (!result) {
    return null;
  }
  if (Array.isArray(result)) {
    return result.map(fromLspCompletionItem);
  }
  if (Array.isArray(result.items)) {
    return new vscode.CompletionList(
      result.items.map(fromLspCompletionItem),
      Boolean(result.isIncomplete)
    );
  }
  return null;
}

/**
 * Convert an LSP SignatureHelp response into a VS Code SignatureHelp.
 * @param {any} result
 */
function fromLspSignatureHelp(result) {
  if (!result || !Array.isArray(result.signatures) || result.signatures.length === 0) {
    return null;
  }
  const help = new vscode.SignatureHelp();
  help.activeSignature =
    typeof result.activeSignature === "number" ? result.activeSignature : 0;
  help.activeParameter =
    typeof result.activeParameter === "number" ? result.activeParameter : 0;
  help.signatures = result.signatures.map((sig) => {
    const info = new vscode.SignatureInformation(
      typeof sig.label === "string" ? sig.label : "",
      fromLspMarkup(sig.documentation)
    );
    if (Array.isArray(sig.parameters)) {
      info.parameters = sig.parameters.map(
        (param) =>
          new vscode.ParameterInformation(
            param.label,
            fromLspMarkup(param.documentation)
          )
      );
    }
    return info;
  });
  return help;
}

/**
 * Convert an LSP WorkspaceEdit into a VS Code WorkspaceEdit.
 * @param {any} edit
 */
function fromLspWorkspaceEdit(edit) {
  if (!edit || typeof edit !== "object") {
    return undefined;
  }
  const wsEdit = new vscode.WorkspaceEdit();
  if (edit.changes && typeof edit.changes === "object") {
    for (const [uriStr, edits] of Object.entries(edit.changes)) {
      if (Array.isArray(edits)) {
        const uri = vscode.Uri.parse(uriStr);
        wsEdit.set(uri, edits.map(fromLspTextEdit));
      }
    }
  }
  if (Array.isArray(edit.documentChanges)) {
    for (const change of edit.documentChanges) {
      if (
        change &&
        change.textDocument &&
        typeof change.textDocument.uri === "string" &&
        Array.isArray(change.edits)
      ) {
        const uri = vscode.Uri.parse(change.textDocument.uri);
        for (const textEdit of change.edits) {
          wsEdit.replace(
            uri,
            fromLspRange(textEdit.range),
            typeof textEdit.newText === "string" ? textEdit.newText : ""
          );
        }
      }
    }
  }
  return wsEdit;
}

/**
 * Convert an LSP CodeAction response into VS Code CodeActions / Commands.
 * @param {any} result
 */
function fromLspCodeActions(result) {
  if (!Array.isArray(result) || result.length === 0) {
    return [];
  }
  const actions = [];
  for (const item of result) {
    if (!item || typeof item !== "object" || typeof item.title !== "string") {
      continue;
    }
    // Distinguish LSP Command (has string `command` and no `edit`/`kind`/`diagnostics`) from CodeAction.
    if (
      typeof item.command === "string" &&
      !item.edit &&
      !item.kind &&
      !item.diagnostics
    ) {
      actions.push({
        title: item.title,
        command: item.command,
        arguments: Array.isArray(item.arguments) ? item.arguments : undefined,
      });
      continue;
    }

    const kind =
      typeof item.kind === "string"
        ? new vscode.CodeActionKind(item.kind)
        : undefined;
    const action = new vscode.CodeAction(item.title, kind);
    if (typeof item.isPreferred === "boolean") {
      action.isPreferred = item.isPreferred;
    }
    if (Array.isArray(item.diagnostics)) {
      action.diagnostics = item.diagnostics.map(fromLspDiagnostic);
    }
    if (item.edit) {
      action.edit = fromLspWorkspaceEdit(item.edit);
    }
    if (item.command && typeof item.command === "object") {
      action.command = {
        title:
          typeof item.command.title === "string"
            ? item.command.title
            : item.title,
        command: String(item.command.command || ""),
        arguments: Array.isArray(item.command.arguments)
          ? item.command.arguments
          : undefined,
      };
    }
    actions.push(action);
  }
  return actions;
}

/**
 * Map LSP SymbolKind (1..26) to VS Code SymbolKind.
 * @param {number | undefined} kind
 */
function fromLspSymbolKind(kind) {
  const map = {
    1: vscode.SymbolKind.File,
    2: vscode.SymbolKind.Module,
    3: vscode.SymbolKind.Namespace,
    4: vscode.SymbolKind.Package,
    5: vscode.SymbolKind.Class,
    6: vscode.SymbolKind.Method,
    7: vscode.SymbolKind.Property,
    8: vscode.SymbolKind.Field,
    9: vscode.SymbolKind.Constructor,
    10: vscode.SymbolKind.Enum,
    11: vscode.SymbolKind.Interface,
    12: vscode.SymbolKind.Function,
    13: vscode.SymbolKind.Variable,
    14: vscode.SymbolKind.Constant,
    15: vscode.SymbolKind.String,
    16: vscode.SymbolKind.Number,
    17: vscode.SymbolKind.Boolean,
    18: vscode.SymbolKind.Array,
    19: vscode.SymbolKind.Object,
    20: vscode.SymbolKind.Key,
    21: vscode.SymbolKind.Null,
    22: vscode.SymbolKind.EnumMember,
    23: vscode.SymbolKind.Struct,
    24: vscode.SymbolKind.Event,
    25: vscode.SymbolKind.Operator,
    26: vscode.SymbolKind.TypeParameter,
  };
  return kind && map[kind] !== undefined
    ? map[kind]
    : vscode.SymbolKind.Variable;
}

/**
 * Convert an LSP DocumentSymbol recursively into a VS Code DocumentSymbol.
 * @param {any} sym
 */
function fromLspDocumentSymbol(sym) {
  const name = typeof sym.name === "string" && sym.name.length > 0 ? sym.name : "<anonymous>";
  const detail = typeof sym.detail === "string" ? sym.detail : "";
  const kind = fromLspSymbolKind(sym.kind);
  const range = fromLspRange(sym.range);
  const selectionRange = sym.selectionRange
    ? fromLspRange(sym.selectionRange)
    : range;
  const docSym = new vscode.DocumentSymbol(
    name,
    detail,
    kind,
    range,
    selectionRange
  );
  if (Array.isArray(sym.tags)) {
    const tags = [];
    for (const tag of sym.tags) {
      if (tag === 1) {
        tags.push(vscode.SymbolTag.Deprecated);
      }
    }
    if (tags.length > 0) {
      docSym.tags = tags;
    }
  }
  if (Array.isArray(sym.children) && sym.children.length > 0) {
    docSym.children = sym.children
      .filter((child) => child && typeof child === "object")
      .map(fromLspDocumentSymbol);
  }
  return docSym;
}

/**
 * Convert an LSP documentSymbol response (DocumentSymbol[] or SymbolInformation[]).
 * @param {any} result
 */
function fromLspDocumentSymbols(result) {
  if (!Array.isArray(result) || result.length === 0) {
    return [];
  }
  const out = [];
  for (const item of result) {
    if (!item || typeof item !== "object") {
      continue;
    }
    if (item.location && typeof item.location.uri === "string") {
      const loc = new vscode.Location(
        vscode.Uri.parse(item.location.uri),
        fromLspRange(item.location.range)
      );
      out.push(
        new vscode.SymbolInformation(
          typeof item.name === "string" ? item.name : "<anonymous>",
          fromLspSymbolKind(item.kind),
          typeof item.containerName === "string" ? item.containerName : "",
          loc
        )
      );
    } else if (item.range) {
      out.push(fromLspDocumentSymbol(item));
    }
  }
  return out;
}

/**
 * Convert an LSP Location[] response (e.g. textDocument/references) to VS Code Location[].
 * @param {any} result
 */
function fromLspLocations(result) {
  if (!Array.isArray(result) || result.length === 0) {
    return [];
  }
  const locations = [];
  for (const item of result) {
    if (item && typeof item.uri === "string") {
      locations.push(
        new vscode.Location(
          vscode.Uri.parse(item.uri),
          fromLspRange(item.range)
        )
      );
    }
  }
  return locations;
}

/**
 * Convert an LSP InlayHint[] response into VS Code InlayHint[].
 * @param {any} result
 */
function fromLspInlayHints(result) {
  if (!Array.isArray(result) || result.length === 0) {
    return [];
  }
  const hints = [];
  for (const item of result) {
    if (!item || typeof item !== "object" || !item.position) {
      continue;
    }
    let label;
    if (typeof item.label === "string") {
      label = item.label;
    } else if (Array.isArray(item.label)) {
      label = item.label.map((part) => {
        const labelPart = new vscode.InlayHintLabelPart(
          typeof part.value === "string" ? part.value : ""
        );
        if (part.tooltip) {
          labelPart.tooltip = fromLspMarkup(part.tooltip);
        }
        if (part.location && typeof part.location.uri === "string") {
          labelPart.location = new vscode.Location(
            vscode.Uri.parse(part.location.uri),
            fromLspRange(part.location.range)
          );
        }
        return labelPart;
      });
    } else {
      continue;
    }
    const kind =
      item.kind === 1
        ? vscode.InlayHintKind.Type
        : item.kind === 2
        ? vscode.InlayHintKind.Parameter
        : undefined;
    const hint = new vscode.InlayHint(
      fromLspPosition(item.position),
      label,
      kind
    );
    if (typeof item.paddingLeft === "boolean") {
      hint.paddingLeft = item.paddingLeft;
    }
    if (typeof item.paddingRight === "boolean") {
      hint.paddingRight = item.paddingRight;
    }
    if (item.tooltip) {
      hint.tooltip = fromLspMarkup(item.tooltip);
    }
    hints.push(hint);
  }
  return hints;
}

/**
 * Convert an LSP prepareRename response into a VS Code Range or { range, placeholder }.
 * @param {any} result
 */
function fromLspPrepareRename(result) {
  if (!result || typeof result !== "object") {
    return null;
  }
  if (result.range && typeof result.placeholder === "string") {
    return {
      range: fromLspRange(result.range),
      placeholder: result.placeholder,
    };
  }
  if (result.start && result.end) {
    return fromLspRange(result);
  }
  return null;
}

/**
 * Resolve the configured `giftc` executable path from `gift.lsp.path`.
 */
/**
 * Resolve the configured `giftc` executable and arguments for the DAP 1.68 debugger.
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

  // Hover provider.
  context.subscriptions.push(
    vscode.languages.registerHoverProvider(DOCUMENT_SELECTOR, {
      async provideHover(document, position, token) {
        const res = await client.sendRequest(
          "textDocument/hover",
          {
            textDocument: { uri: document.uri.toString() },
            position: toLspPosition(position),
          },
          token
        );
        return fromLspHover(res);
      },
    })
  );

  // Go-to-definition provider.
  context.subscriptions.push(
    vscode.languages.registerDefinitionProvider(DOCUMENT_SELECTOR, {
      async provideDefinition(document, position, token) {
        const res = await client.sendRequest(
          "textDocument/definition",
          {
            textDocument: { uri: document.uri.toString() },
            position: toLspPosition(position),
          },
          token
        );
        return fromLspDefinition(res);
      },
    })
  );

  // Completion provider.
  context.subscriptions.push(
    vscode.languages.registerCompletionItemProvider(
      DOCUMENT_SELECTOR,
      {
        async provideCompletionItems(document, position, token, ctx) {
          const params = {
            textDocument: { uri: document.uri.toString() },
            position: toLspPosition(position),
            context: {
              triggerKind:
                ctx.triggerKind === vscode.CompletionTriggerKind.TriggerCharacter
                  ? 2
                  : ctx.triggerKind ===
                    vscode.CompletionTriggerKind.TriggerForIncompleteCompletions
                  ? 3
                  : 1,
              triggerCharacter: ctx.triggerCharacter,
            },
          };
          const res = await client.sendRequest(
            "textDocument/completion",
            params,
            token
          );
          return fromLspCompletion(res);
        },
      },
      "."
    )
  );

  // Document formatting provider.
  context.subscriptions.push(
    vscode.languages.registerDocumentFormattingEditProvider(DOCUMENT_SELECTOR, {
      async provideDocumentFormattingEdits(document, options, token) {
        const res = await client.sendRequest(
          "textDocument/formatting",
          {
            textDocument: { uri: document.uri.toString() },
            options: {
              tabSize: options.tabSize,
              insertSpaces: options.insertSpaces,
            },
          },
          token
        );
        if (!Array.isArray(res)) {
          return [];
        }
        return res.map(fromLspTextEdit);
      },
    })
  );

  // Signature help provider.
  context.subscriptions.push(
    vscode.languages.registerSignatureHelpProvider(
      DOCUMENT_SELECTOR,
      {
        async provideSignatureHelp(document, position, token, ctx) {
          const res = await client.sendRequest(
            "textDocument/signatureHelp",
            {
              textDocument: { uri: document.uri.toString() },
              position: toLspPosition(position),
              context: {
                triggerKind:
                  ctx.triggerKind ===
                  vscode.SignatureHelpTriggerKind.TriggerCharacter
                    ? 2
                    : ctx.triggerKind ===
                      vscode.SignatureHelpTriggerKind.ContentChange
                    ? 3
                    : 1,
                triggerCharacter: ctx.triggerCharacter,
                isRetrigger: Boolean(ctx.isRetrigger),
              },
            },
            token
          );
          return fromLspSignatureHelp(res);
        },
      },
      "(",
      ","
    )
  );

  // Code actions provider.
  context.subscriptions.push(
    vscode.languages.registerCodeActionsProvider(DOCUMENT_SELECTOR, {
      async provideCodeActions(document, range, ctx, token) {
        const res = await client.sendRequest(
          "textDocument/codeAction",
          {
            textDocument: { uri: document.uri.toString() },
            range: toLspRange(range),
            context: {
              diagnostics: (ctx.diagnostics || []).map(toLspDiagnostic),
              only: ctx.only ? [ctx.only.value] : undefined,
            },
          },
          token
        );
        return fromLspCodeActions(res);
      },
    })
  );

  // Document symbols provider.
  context.subscriptions.push(
    vscode.languages.registerDocumentSymbolProvider(DOCUMENT_SELECTOR, {
      async provideDocumentSymbols(document, token) {
        const res = await client.sendRequest(
          "textDocument/documentSymbol",
          {
            textDocument: { uri: document.uri.toString() },
          },
          token
        );
        return fromLspDocumentSymbols(res);
      },
    })
  );

  // References provider.
  context.subscriptions.push(
    vscode.languages.registerReferenceProvider(DOCUMENT_SELECTOR, {
      async provideReferences(document, position, ctx, token) {
        const res = await client.sendRequest(
          "textDocument/references",
          {
            textDocument: { uri: document.uri.toString() },
            position: toLspPosition(position),
            context: {
              includeDeclaration: Boolean(ctx && ctx.includeDeclaration),
            },
          },
          token
        );
        return fromLspLocations(res);
      },
    })
  );

  // Inlay hints provider.
  context.subscriptions.push(
    vscode.languages.registerInlayHintsProvider(DOCUMENT_SELECTOR, {
      async provideInlayHints(document, range, token) {
        const res = await client.sendRequest(
          "textDocument/inlayHint",
          {
            textDocument: { uri: document.uri.toString() },
            range: toLspRange(range),
          },
          token
        );
        return fromLspInlayHints(res);
      },
    })
  );

  // Rename provider (with prepareRename support).
  context.subscriptions.push(
    vscode.languages.registerRenameProvider(DOCUMENT_SELECTOR, {
      async prepareRename(document, position, token) {
        const renameCap =
          client.serverCapabilities && client.serverCapabilities.renameProvider;
        if (renameCap && typeof renameCap === "object" && renameCap.prepareProvider) {
          const res = await client.sendRequest(
            "textDocument/prepareRename",
            {
              textDocument: { uri: document.uri.toString() },
              position: toLspPosition(position),
            },
            token
          );
          if (res === null) {
            return null;
          }
          return fromLspPrepareRename(res);
        }
        const wordRange = document.getWordRangeAtPosition(position);
        if (!wordRange) {
          throw new Error("Cannot rename symbol at this position.");
        }
        return wordRange;
      },
      async provideRenameEdits(document, position, newName, token) {
        const res = await client.sendRequest(
          "textDocument/rename",
          {
            textDocument: { uri: document.uri.toString() },
            position: toLspPosition(position),
            newName,
          },
          token
        );
        return fromLspWorkspaceEdit(res);
      },
    })
  );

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
