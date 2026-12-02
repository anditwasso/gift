// SPDX-License-Identifier: MPL-2.0
"use strict";

const vscode = require("vscode");

const LANGUAGE_ID = "gift";
const DOCUMENT_SELECTOR = [
  { language: LANGUAGE_ID, scheme: "file" },
  { language: LANGUAGE_ID, scheme: "untitled" },
];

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
 * Register all VS Code language feature providers backed by `client`.
 * @param {vscode.ExtensionContext} context
 * @param {import("./rpc").GiftLspClient} client
 */
function registerLanguageProviders(context, client) {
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
}

module.exports = {
  LANGUAGE_ID,
  DOCUMENT_SELECTOR,
  toLspPosition,
  fromLspPosition,
  toLspRange,
  fromLspRange,
  fromLspSeverity,
  toLspSeverity,
  fromLspDiagnostic,
  toLspDiagnostic,
  fromLspMarkup,
  fromLspHover,
  fromLspLocationOrLink,
  fromLspDefinition,
  fromLspCompletionKind,
  fromLspTextEdit,
  fromLspCompletionItem,
  fromLspCompletion,
  fromLspSignatureHelp,
  fromLspWorkspaceEdit,
  fromLspCodeActions,
  fromLspSymbolKind,
  fromLspDocumentSymbol,
  fromLspDocumentSymbols,
  fromLspLocations,
  fromLspInlayHints,
  fromLspPrepareRename,
  registerLanguageProviders,
};
