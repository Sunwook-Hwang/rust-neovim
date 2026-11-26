//! Client capabilities and protocol tables (`protocol.lua`).

use super::json::Json;

/// `protocol.SymbolKind`, indexed by value - 1.
pub(crate) const SYMBOL_KIND: &[&str] = &[
    "File",
    "Module",
    "Namespace",
    "Package",
    "Class",
    "Method",
    "Property",
    "Field",
    "Constructor",
    "Enum",
    "Interface",
    "Function",
    "Variable",
    "Constant",
    "String",
    "Number",
    "Boolean",
    "Array",
    "Object",
    "Key",
    "Null",
    "EnumMember",
    "Struct",
    "Event",
    "Operator",
    "TypeParameter",
];

/// `protocol.CompletionItemKind`, indexed by value - 1.
pub(crate) const COMPLETION_ITEM_KIND: &[&str] = &[
    "Text",
    "Method",
    "Function",
    "Constructor",
    "Field",
    "Variable",
    "Class",
    "Interface",
    "Module",
    "Property",
    "Unit",
    "Value",
    "Enum",
    "Keyword",
    "Snippet",
    "Color",
    "File",
    "Reference",
    "Folder",
    "EnumMember",
    "Constant",
    "Struct",
    "Event",
    "Operator",
    "TypeParameter",
];

pub(crate) fn symbol_kind_name(kind: i64) -> Option<&'static str> {
    table_name(SYMBOL_KIND, kind)
}

pub(crate) fn completion_item_kind_name(kind: i64) -> Option<&'static str> {
    table_name(COMPLETION_ITEM_KIND, kind)
}

fn table_name(table: &[&'static str], value: i64) -> Option<&'static str> {
    usize::try_from(value - 1)
        .ok()
        .and_then(|i| table.get(i).copied())
}

/// `get_value_set(constants.CodeActionKind)`: the kind values, sorted.
const CODE_ACTION_KINDS: &[&str] = &[
    "",
    "quickfix",
    "refactor",
    "refactor.extract",
    "refactor.inline",
    "refactor.rewrite",
    "source",
    "source.organizeImports",
];

fn obj(entries: Vec<(&str, Json)>) -> Json {
    Json::Object(
        entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

fn strs(items: &[&str]) -> Json {
    Json::Array(items.iter().map(|s| Json::Str(s.to_string())).collect())
}

fn range(n: i64) -> Json {
    Json::Array((1..=n).map(Json::Int).collect())
}

fn t() -> Json {
    Json::Bool(true)
}

fn f() -> Json {
    Json::Bool(false)
}

fn dynamic(on: bool) -> Json {
    obj(vec![("dynamicRegistration", Json::Bool(on))])
}

fn properties(items: &[&str]) -> Json {
    obj(vec![("properties", strs(items))])
}

fn value_set(set: Json) -> Json {
    obj(vec![("valueSet", set)])
}

/// `vim.lsp.protocol.make_client_capabilities()`.
pub(crate) fn make_client_capabilities() -> Json {
    let markup = || strs(&["markdown", "plaintext"]);
    let diagnostic_tags = || value_set(range(2));
    let text_document = obj(vec![
        (
            "diagnostic",
            obj(vec![
                ("dynamicRegistration", t()),
                ("tagSupport", diagnostic_tags()),
                ("dataSupport", t()),
                ("relatedInformation", t()),
                ("relatedDocumentSupport", t()),
            ]),
        ),
        (
            "inlayHint",
            obj(vec![
                ("dynamicRegistration", t()),
                (
                    "resolveSupport",
                    properties(&[
                        "textEdits",
                        "tooltip",
                        "command",
                        "label.location",
                        "label.tooltip",
                        "label.command",
                    ]),
                ),
            ]),
        ),
        (
            "semanticTokens",
            obj(vec![
                ("dynamicRegistration", f()),
                (
                    "tokenTypes",
                    strs(&[
                        "namespace",
                        "type",
                        "class",
                        "enum",
                        "interface",
                        "struct",
                        "typeParameter",
                        "parameter",
                        "variable",
                        "property",
                        "enumMember",
                        "event",
                        "function",
                        "method",
                        "macro",
                        "keyword",
                        "modifier",
                        "comment",
                        "string",
                        "number",
                        "regexp",
                        "operator",
                        "decorator",
                    ]),
                ),
                (
                    "tokenModifiers",
                    strs(&[
                        "declaration",
                        "definition",
                        "readonly",
                        "static",
                        "deprecated",
                        "abstract",
                        "async",
                        "modification",
                        "documentation",
                        "defaultLibrary",
                    ]),
                ),
                ("formats", strs(&["relative"])),
                (
                    "requests",
                    obj(vec![("range", t()), ("full", obj(vec![("delta", t())]))]),
                ),
                ("overlappingTokenSupport", t()),
                ("multilineTokenSupport", t()),
                ("serverCancelSupport", f()),
                ("augmentsSyntaxTokens", t()),
            ]),
        ),
        (
            "synchronization",
            obj(vec![
                ("dynamicRegistration", f()),
                ("willSave", t()),
                ("willSaveWaitUntil", t()),
                ("didSave", t()),
            ]),
        ),
        (
            "codeAction",
            obj(vec![
                ("dynamicRegistration", t()),
                (
                    "codeActionLiteralSupport",
                    obj(vec![("codeActionKind", value_set(strs(CODE_ACTION_KINDS)))]),
                ),
                ("isPreferredSupport", t()),
                ("dataSupport", t()),
                ("resolveSupport", properties(&["edit", "command"])),
                ("disabledSupport", t()),
                ("honorsChangeAnnotations", t()),
            ]),
        ),
        (
            "codeLens",
            obj(vec![
                ("dynamicRegistration", f()),
                ("resolveSupport", properties(&["command"])),
            ]),
        ),
        (
            "foldingRange",
            obj(vec![
                ("dynamicRegistration", f()),
                ("lineFoldingOnly", t()),
                (
                    "foldingRangeKind",
                    value_set(strs(&["comment", "imports", "region"])),
                ),
                ("foldingRange", obj(vec![("collapsedText", t())])),
            ]),
        ),
        ("formatting", dynamic(true)),
        (
            "rangeFormatting",
            obj(vec![("dynamicRegistration", t()), ("rangesSupport", t())]),
        ),
        (
            "completion",
            obj(vec![
                ("dynamicRegistration", f()),
                (
                    "completionItem",
                    obj(vec![
                        ("snippetSupport", t()),
                        ("commitCharactersSupport", f()),
                        ("preselectSupport", f()),
                        ("deprecatedSupport", t()),
                        ("documentationFormat", markup()),
                        ("insertReplaceSupport", t()),
                        (
                            "resolveSupport",
                            properties(&["additionalTextEdits", "command", "documentation"]),
                        ),
                        ("tagSupport", value_set(range(1))),
                        ("labelDetailsSupport", t()),
                    ]),
                ),
                ("completionItemKind", value_set(range(25))),
                (
                    "completionList",
                    obj(vec![(
                        "itemDefaults",
                        strs(&["editRange", "insertTextFormat", "insertTextMode", "data"]),
                    )]),
                ),
                ("contextSupport", t()),
            ]),
        ),
        ("declaration", obj(vec![("linkSupport", t())])),
        (
            "definition",
            obj(vec![("linkSupport", t()), ("dynamicRegistration", t())]),
        ),
        (
            "documentLink",
            obj(vec![("dynamicRegistration", f()), ("tooltipSupport", f())]),
        ),
        ("implementation", obj(vec![("linkSupport", t())])),
        ("inlineCompletion", dynamic(false)),
        ("typeDefinition", obj(vec![("linkSupport", t())])),
        (
            "hover",
            obj(vec![
                ("dynamicRegistration", t()),
                ("contentFormat", markup()),
            ]),
        ),
        (
            "signatureHelp",
            obj(vec![
                ("dynamicRegistration", f()),
                (
                    "signatureInformation",
                    obj(vec![
                        ("activeParameterSupport", t()),
                        ("noActiveParameterSupport", t()),
                        ("documentationFormat", markup()),
                        (
                            "parameterInformation",
                            obj(vec![("labelOffsetSupport", t())]),
                        ),
                    ]),
                ),
            ]),
        ),
        ("references", dynamic(false)),
        ("documentHighlight", dynamic(false)),
        (
            "documentSymbol",
            obj(vec![
                ("dynamicRegistration", f()),
                ("symbolKind", value_set(range(26))),
                ("hierarchicalDocumentSymbolSupport", t()),
                ("tagSupport", value_set(range(1))),
            ]),
        ),
        (
            "rename",
            obj(vec![
                ("dynamicRegistration", t()),
                ("prepareSupport", t()),
                ("honorsChangeAnnotations", t()),
            ]),
        ),
        (
            "publishDiagnostics",
            obj(vec![
                ("relatedInformation", t()),
                ("tagSupport", diagnostic_tags()),
                ("dataSupport", t()),
            ]),
        ),
        ("callHierarchy", dynamic(false)),
        ("colorProvider", dynamic(true)),
        ("selectionRange", dynamic(false)),
        ("linkedEditingRange", dynamic(false)),
        ("onTypeFormatting", dynamic(false)),
    ]);
    // Upstream advertises dynamic file watching only where its watcher is
    // recursive (`sysname == 'Darwin' or 'Windows_NT'`).
    let watch_dynamic = cfg!(any(target_os = "macos", windows));
    let workspace = obj(vec![
        (
            "symbol",
            obj(vec![
                ("dynamicRegistration", f()),
                ("symbolKind", value_set(range(26))),
            ]),
        ),
        ("configuration", t()),
        ("didChangeConfiguration", dynamic(false)),
        ("workspaceFolders", t()),
        ("applyEdit", t()),
        (
            "workspaceEdit",
            obj(vec![
                ("resourceOperations", strs(&["rename", "create", "delete"])),
                ("normalizesLineEndings", t()),
                ("changeAnnotationSupport", obj(vec![("groupsOnLabel", t())])),
            ]),
        ),
        ("semanticTokens", obj(vec![("refreshSupport", t())])),
        (
            "didChangeWatchedFiles",
            obj(vec![
                ("dynamicRegistration", Json::Bool(watch_dynamic)),
                ("relativePatternSupport", t()),
            ]),
        ),
        ("codeLens", obj(vec![("refreshSupport", t())])),
        ("inlayHint", obj(vec![("refreshSupport", t())])),
        ("diagnostics", obj(vec![("refreshSupport", t())])),
        (
            "fileOperations",
            obj(vec![
                ("dynamicRegistration", f()),
                ("didCreate", f()),
                ("willCreate", f()),
                ("didRename", f()),
                ("willRename", f()),
                ("didDelete", f()),
                ("willDelete", f()),
            ]),
        ),
    ]);
    let window = obj(vec![
        ("workDoneProgress", t()),
        (
            "showMessage",
            obj(vec![(
                "messageActionItem",
                obj(vec![("additionalPropertiesSupport", t())]),
            )]),
        ),
        ("showDocument", obj(vec![("support", t())])),
    ]);
    obj(vec![
        (
            "general",
            obj(vec![(
                "positionEncodings",
                strs(&["utf-8", "utf-16", "utf-32"]),
            )]),
        ),
        ("textDocument", text_document),
        ("workspace", workspace),
        ("window", window),
    ])
}

/// `protocol.TextDocumentSyncKind` values (None, Full, Incremental).
const TEXT_DOCUMENT_SYNC_KINDS: std::ops::RangeInclusive<i64> = 0..=2;

/// `vim.lsp.protocol.resolve_capabilities`: normalizes `textDocumentSync`.
/// `Err` is the message upstream passes to `vim.notify` at ERROR level.
pub(crate) fn resolve_capabilities(mut caps: Json) -> Result<Json, String> {
    let sync = |open_close: bool, change: i64| {
        obj(vec![
            ("openClose", Json::Bool(open_close)),
            ("change", Json::Int(change)),
            ("willSave", f()),
            ("willSaveWaitUntil", f()),
            ("save", obj(vec![("includeText", f())])),
        ])
    };
    let replacement = match caps.get("textDocumentSync") {
        None => sync(false, 0),
        Some(Json::Int(kind)) if TEXT_DOCUMENT_SYNC_KINDS.contains(kind) => sync(true, *kind),
        Some(Json::Int(_) | Json::Float(_)) => {
            return Err("Invalid server TextDocumentSyncKind for textDocumentSync".to_string());
        }
        Some(Json::Object(_) | Json::Array(_)) => return Ok(caps),
        Some(other) => {
            return Err(format!(
                "Invalid type for textDocumentSync: \"{}\"",
                lua_type(other)
            ));
        }
    };
    let Json::Object(map) = &mut caps else {
        return Err("Invalid type for server capabilities".to_string());
    };
    map.retain(|(k, _)| k != "textDocumentSync");
    map.push(("textDocumentSync".to_string(), replacement));
    Ok(caps)
}

fn lua_type(value: &Json) -> &'static str {
    match value {
        Json::Null => "userdata",
        Json::Bool(_) => "boolean",
        Json::Int(_) | Json::Float(_) => "number",
        Json::Str(_) => "string",
        Json::Array(_) | Json::Object(_) => "table",
    }
}

/// `vim.tbl_get(value, ...keys)`. A JSON `null` is returned as-is: upstream
/// sees `vim.NIL`, which is truthy.
pub(crate) fn tbl_get<'a>(value: &'a Json, keys: &[&str]) -> Option<&'a Json> {
    keys.iter().try_fold(value, |v, k| v.get(k))
}

/// Lua truthiness of an optional value: absent and `false` are falsy;
/// `vim.NIL` (JSON null) is truthy.
pub(crate) fn truthy(value: Option<&Json>) -> bool {
    !matches!(value, None | Some(Json::Bool(false)))
}

/// `protocol._provider_to_client_registration`.
pub(crate) fn provider_to_client_registration(provider: &str) -> Option<&'static [&'static str]> {
    Some(match provider {
        "callHierarchyProvider" => &["textDocument", "callHierarchy"],
        "codeActionProvider" => &["textDocument", "codeAction"],
        "codeLensProvider" => &["textDocument", "codeLens"],
        "colorProvider" => &["textDocument", "colorProvider"],
        "completionProvider" => &["textDocument", "completion"],
        "declarationProvider" => &["textDocument", "declaration"],
        "definitionProvider" => &["textDocument", "definition"],
        "diagnosticProvider" => &["textDocument", "diagnostic"],
        "documentFormattingProvider" => &["textDocument", "formatting"],
        "documentHighlightProvider" => &["textDocument", "documentHighlight"],
        "documentLinkProvider" => &["textDocument", "documentLink"],
        "documentOnTypeFormattingProvider" => &["textDocument", "onTypeFormatting"],
        "documentRangeFormattingProvider" => &["textDocument", "rangeFormatting"],
        "documentSymbolProvider" => &["textDocument", "documentSymbol"],
        "executeCommandProvider" => &["workspace", "executeCommand"],
        "foldingRangeProvider" => &["textDocument", "foldingRange"],
        "hoverProvider" => &["textDocument", "hover"],
        "implementationProvider" => &["textDocument", "implementation"],
        "inlayHintProvider" => &["textDocument", "inlayHint"],
        "inlineCompletionProvider" => &["textDocument", "inlineCompletion"],
        "inlineValueProvider" => &["textDocument", "inlineValue"],
        "linkedEditingRangeProvider" => &["textDocument", "linkedEditingRange"],
        "monikerProvider" => &["textDocument", "moniker"],
        "referencesProvider" => &["textDocument", "references"],
        "renameProvider" => &["textDocument", "rename"],
        "selectionRangeProvider" => &["textDocument", "selectionRange"],
        "semanticTokensProvider" => &["textDocument", "semanticTokens"],
        "signatureHelpProvider" => &["textDocument", "signatureHelp"],
        "textDocumentSync" => &["textDocument", "synchronization"],
        "typeDefinitionProvider" => &["textDocument", "typeDefinition"],
        "typeHierarchyProvider" => &["textDocument", "typeHierarchy"],
        "workspace/didChangeConfiguration" => &["workspace", "didChangeConfiguration"],
        "workspace/didChangeWatchedFiles" => &["workspace", "didChangeWatchedFiles"],
        "workspace/didCreateFiles" => &["workspace", "fileOperations", "didCreate"],
        "workspace/didDeleteFiles" => &["workspace", "fileOperations", "didDelete"],
        "workspace/didRenameFiles" => &["workspace", "fileOperations", "didRename"],
        "workspace/textDocumentContent" => &["workspace", "textDocumentContent"],
        "workspace/willCreateFiles" => &["workspace", "fileOperations", "willCreate"],
        "workspace/willDeleteFiles" => &["workspace", "fileOperations", "willDelete"],
        "workspace/willRenameFiles" => &["workspace", "fileOperations", "willRename"],
        "workspaceSymbolProvider" => &["workspace", "symbol"],
        _ => return None,
    })
}

/// `protocol._request_name_to_server_capability`. Self-mapped methods
/// (where the path is just the method) return `[method]`.
pub(crate) fn request_name_to_server_capability(method: &str) -> Option<Vec<&str>> {
    const SELF_MAPPED: &[&str] = &[
        "client/registerCapability",
        "client/unregisterCapability",
        "$/cancelRequest",
        "$/logTrace",
        "$/progress",
        "$/setTrace",
        "exit",
        "initialize",
        "initialized",
        "notebookDocument/didChange",
        "notebookDocument/didClose",
        "notebookDocument/didOpen",
        "notebookDocument/didSave",
        "shutdown",
        "telemetry/event",
        "textDocument/publishDiagnostics",
        "typeHierarchy/subtypes",
        "typeHierarchy/supertypes",
        "window/logMessage",
        "window/showDocument",
        "window/showMessage",
        "window/showMessageRequest",
        "window/workDoneProgress/cancel",
        "window/workDoneProgress/create",
        "workspace/applyEdit",
        "workspace/codeLens/refresh",
        "workspace/configuration",
        "workspace/diagnostic/refresh",
        "workspace/didChangeConfiguration",
        "workspace/didChangeWatchedFiles",
        "workspace/foldingRange/refresh",
        "workspace/inlayHint/refresh",
        "workspace/inlineValue/refresh",
        "workspace/semanticTokens/refresh",
        "workspace/textDocumentContent/refresh",
    ];
    if let Some(m) = SELF_MAPPED.iter().find(|m| **m == method) {
        return Some(vec![m]);
    }
    let path: &[&str] = match method {
        "callHierarchy/incomingCalls" | "callHierarchy/outgoingCalls" => &["callHierarchyProvider"],
        "codeAction/resolve" => &["codeActionProvider", "resolveProvider"],
        "codeLens/resolve" => &["codeLensProvider", "resolveProvider"],
        "completionItem/resolve" => &["completionProvider", "resolveProvider"],
        "documentLink/resolve" => &["documentLinkProvider", "resolveProvider"],
        "inlayHint/resolve" => &["inlayHintProvider", "resolveProvider"],
        "textDocument/codeAction" => &["codeActionProvider"],
        "textDocument/codeLens" => &["codeLensProvider"],
        "textDocument/colorPresentation" | "textDocument/documentColor" => &["colorProvider"],
        "textDocument/completion" => &["completionProvider"],
        "textDocument/declaration" => &["declarationProvider"],
        "textDocument/definition" => &["definitionProvider"],
        "textDocument/diagnostic" => &["diagnosticProvider"],
        "textDocument/didChange" => &["textDocumentSync"],
        "textDocument/didClose" | "textDocument/didOpen" => &["textDocumentSync", "openClose"],
        "textDocument/didSave" => &["textDocumentSync", "save"],
        "textDocument/documentHighlight" => &["documentHighlightProvider"],
        "textDocument/documentLink" => &["documentLinkProvider"],
        "textDocument/documentSymbol" => &["documentSymbolProvider"],
        "textDocument/foldingRange" => &["foldingRangeProvider"],
        "textDocument/formatting" => &["documentFormattingProvider"],
        "textDocument/hover" => &["hoverProvider"],
        "textDocument/implementation" => &["implementationProvider"],
        "textDocument/inlayHint" => &["inlayHintProvider"],
        "textDocument/inlineCompletion" => &["inlineCompletionProvider"],
        "textDocument/inlineValue" => &["inlineValueProvider"],
        "textDocument/linkedEditingRange" => &["linkedEditingRangeProvider"],
        "textDocument/moniker" => &["monikerProvider"],
        "textDocument/onTypeFormatting" => &["documentOnTypeFormattingProvider"],
        "textDocument/prepareCallHierarchy" => &["callHierarchyProvider"],
        "textDocument/prepareRename" => &["renameProvider", "prepareProvider"],
        "textDocument/prepareTypeHierarchy" => &["typeHierarchyProvider"],
        "textDocument/rangeFormatting" => &["documentRangeFormattingProvider"],
        "textDocument/rangesFormatting" => &["documentRangeFormattingProvider", "rangesSupport"],
        "textDocument/references" => &["referencesProvider"],
        "textDocument/rename" => &["renameProvider"],
        "textDocument/selectionRange" => &["selectionRangeProvider"],
        "textDocument/semanticTokens/full" | "textDocument/semanticTokens" => {
            &["semanticTokensProvider"]
        }
        "textDocument/semanticTokens/full/delta" => &["semanticTokensProvider", "full", "delta"],
        "textDocument/semanticTokens/range" => &["semanticTokensProvider", "range"],
        "textDocument/signatureHelp" => &["signatureHelpProvider"],
        "textDocument/typeDefinition" => &["typeDefinitionProvider"],
        "textDocument/willSave" => &["textDocumentSync", "willSave"],
        "textDocument/willSaveWaitUntil" => &["textDocumentSync", "willSaveWaitUntil"],
        "workspaceSymbol/resolve" => &["workspaceSymbolProvider", "resolveProvider"],
        "workspace/diagnostic" => &["diagnosticProvider", "workspaceDiagnostics"],
        "workspace/didChangeWorkspaceFolders" => {
            &["workspace", "workspaceFolders", "changeNotifications"]
        }
        "workspace/didCreateFiles" => &["workspace", "fileOperations", "didCreate"],
        "workspace/didDeleteFiles" => &["workspace", "fileOperations", "didDelete"],
        "workspace/didRenameFiles" => &["workspace", "fileOperations", "didRename"],
        "workspace/executeCommand" => &["executeCommandProvider"],
        "workspace/symbol" => &["workspaceSymbolProvider"],
        "workspace/textDocumentContent" => &["workspace", "textDocumentContent"],
        "workspace/willCreateFiles" => &["workspace", "fileOperations", "willCreate"],
        "workspace/willDeleteFiles" => &["workspace", "fileOperations", "willDelete"],
        "workspace/willRenameFiles" => &["workspace", "fileOperations", "willRename"],
        "workspace/workspaceFolders" => &["workspace", "workspaceFolders"],
        _ => return None,
    };
    Some(path.to_vec())
}

/// `protocol._method_supports_dynamic_registration`.
pub(crate) fn method_supports_dynamic_registration(method: &str) -> bool {
    matches!(
        method,
        "notebookDocument/didChange"
            | "notebookDocument/didClose"
            | "notebookDocument/didOpen"
            | "notebookDocument/didSave"
            | "textDocument/codeAction"
            | "textDocument/codeLens"
            | "textDocument/colorPresentation"
            | "textDocument/completion"
            | "textDocument/declaration"
            | "textDocument/definition"
            | "textDocument/diagnostic"
            | "textDocument/didChange"
            | "textDocument/didClose"
            | "textDocument/didOpen"
            | "textDocument/didSave"
            | "textDocument/documentColor"
            | "textDocument/documentHighlight"
            | "textDocument/documentLink"
            | "textDocument/documentSymbol"
            | "textDocument/foldingRange"
            | "textDocument/formatting"
            | "textDocument/hover"
            | "textDocument/implementation"
            | "textDocument/inlayHint"
            | "textDocument/inlineCompletion"
            | "textDocument/inlineValue"
            | "textDocument/linkedEditingRange"
            | "textDocument/moniker"
            | "textDocument/onTypeFormatting"
            | "textDocument/prepareCallHierarchy"
            | "textDocument/prepareTypeHierarchy"
            | "textDocument/rangeFormatting"
            | "textDocument/rangesFormatting"
            | "textDocument/references"
            | "textDocument/rename"
            | "textDocument/selectionRange"
            | "textDocument/semanticTokens/full"
            | "textDocument/semanticTokens/full/delta"
            | "textDocument/semanticTokens/range"
            | "textDocument/signatureHelp"
            | "textDocument/typeDefinition"
            | "textDocument/willSave"
            | "textDocument/willSaveWaitUntil"
            | "workspace/didChangeConfiguration"
            | "workspace/didChangeWatchedFiles"
            | "workspace/didChangeWorkspaceFolders"
            | "workspace/didCreateFiles"
            | "workspace/didDeleteFiles"
            | "workspace/didRenameFiles"
            | "workspace/executeCommand"
            | "workspace/symbol"
            | "workspace/textDocumentContent"
            | "workspace/willCreateFiles"
            | "workspace/willDeleteFiles"
            | "workspace/willRenameFiles"
    )
}

/// `protocol._method_supports_static_registration`.
pub(crate) const STATIC_REGISTRATION_METHODS: &[&str] = &[
    "textDocument/codeAction",
    "textDocument/codeLens",
    "textDocument/colorPresentation",
    "textDocument/completion",
    "textDocument/declaration",
    "textDocument/definition",
    "textDocument/diagnostic",
    "textDocument/didChange",
    "textDocument/documentColor",
    "textDocument/documentHighlight",
    "textDocument/documentLink",
    "textDocument/documentSymbol",
    "textDocument/foldingRange",
    "textDocument/formatting",
    "textDocument/hover",
    "textDocument/implementation",
    "textDocument/inlayHint",
    "textDocument/inlineCompletion",
    "textDocument/inlineValue",
    "textDocument/linkedEditingRange",
    "textDocument/moniker",
    "textDocument/onTypeFormatting",
    "textDocument/prepareCallHierarchy",
    "textDocument/prepareTypeHierarchy",
    "textDocument/rangeFormatting",
    "textDocument/references",
    "textDocument/rename",
    "textDocument/selectionRange",
    "textDocument/semanticTokens/full",
    "textDocument/signatureHelp",
    "textDocument/typeDefinition",
    "workspace/executeCommand",
    "workspace/symbol",
];

/// `protocol._methods_with_no_registration_options`.
pub(crate) fn method_has_no_registration_options(method: &str) -> bool {
    method == "workspace/didChangeWorkspaceFolders"
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Structural equality: object key order is ignored, `{}` and `[]` are not.
    pub(crate) fn same(a: &Json, b: &Json) -> bool {
        match (a, b) {
            (Json::Object(x), Json::Object(y)) => {
                x.len() == y.len() && x.iter().all(|(k, v)| b.get(k).is_some_and(|w| same(v, w)))
            }
            (Json::Array(x), Json::Array(y)) => {
                x.len() == y.len() && x.iter().zip(y).all(|(v, w)| same(v, w))
            }
            (Json::Int(n), Json::Float(f)) | (Json::Float(f), Json::Int(n)) => *n as f64 == *f,
            _ => a == b,
        }
    }

    #[test]
    fn client_capabilities_match_upstream_golden() {
        // Dumped from the C oracle by tests/lsp_rs/gen_fixtures.sh (macOS).
        let golden = include_str!("../../../../../tests/lsp_rs/fixtures/client_capabilities.json");
        let golden = Json::parse(golden.trim().as_bytes()).unwrap();
        let mine = make_client_capabilities();
        if cfg!(target_os = "macos") {
            assert!(same(&mine, &golden), "{}", mine.encode());
        }
        assert_eq!(
            tbl_get(&mine, &["textDocument", "synchronization", "didSave"]),
            Some(&Json::Bool(true))
        );
    }

    #[test]
    fn resolve_capabilities_normalizes_text_document_sync() {
        let resolved = resolve_capabilities(Json::Object(vec![])).unwrap();
        assert_eq!(
            tbl_get(&resolved, &["textDocumentSync", "change"]),
            Some(&Json::Int(0))
        );
        assert_eq!(
            tbl_get(&resolved, &["textDocumentSync", "openClose"]),
            Some(&Json::Bool(false))
        );
        let numeric = Json::parse(br#"{"textDocumentSync":2,"hoverProvider":true}"#).unwrap();
        let resolved = resolve_capabilities(numeric).unwrap();
        assert_eq!(
            tbl_get(&resolved, &["textDocumentSync", "openClose"]),
            Some(&Json::Bool(true))
        );
        assert_eq!(
            tbl_get(&resolved, &["textDocumentSync", "change"]),
            Some(&Json::Int(2))
        );
        assert!(resolve_capabilities(Json::parse(br#"{"textDocumentSync":7}"#).unwrap()).is_err());
        assert_eq!(
            resolve_capabilities(Json::parse(br#"{"textDocumentSync":"x"}"#).unwrap()),
            Err("Invalid type for textDocumentSync: \"string\"".to_string())
        );
    }

    #[test]
    fn kind_tables_are_one_based() {
        assert_eq!(symbol_kind_name(1), Some("File"));
        assert_eq!(symbol_kind_name(26), Some("TypeParameter"));
        assert_eq!(symbol_kind_name(0), None);
        assert_eq!(completion_item_kind_name(15), Some("Snippet"));
        assert_eq!(completion_item_kind_name(26), None);
    }

    #[test]
    fn capability_paths_follow_protocol_lua() {
        assert_eq!(
            request_name_to_server_capability("textDocument/didOpen"),
            Some(vec!["textDocumentSync", "openClose"])
        );
        assert_eq!(
            request_name_to_server_capability("workspace/configuration"),
            Some(vec!["workspace/configuration"])
        );
        assert_eq!(request_name_to_server_capability("fake/method"), None);
        assert!(method_supports_dynamic_registration("textDocument/hover"));
        assert!(!method_supports_dynamic_registration("initialize"));
    }
}
