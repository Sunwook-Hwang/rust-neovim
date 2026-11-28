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

fn obj(entries: Vec<(&str, Json)>) -> Json {
    Json::Object(
        entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

fn f() -> Json {
    Json::Bool(false)
}

macro_rules! client_capabilities_json {
    ($watch_dynamic:literal) => {
        concat!(
            r#"{"general":{"positionEncodings":["utf-8","utf-16","utf-32"]},"#,
            r#""textDocument":{"#,
            r#""diagnostic":{"dynamicRegistration":true,"tagSupport":{"valueSet":[1,2]},"dataSupport":true,"relatedInformation":true,"relatedDocumentSupport":true},"#,
            r#""inlayHint":{"dynamicRegistration":true,"resolveSupport":{"properties":["textEdits","tooltip","command","label.location","label.tooltip","label.command"]}},"#,
            r#""semanticTokens":{"dynamicRegistration":false,"tokenTypes":["namespace","type","class","enum","interface","struct","typeParameter","parameter","variable","property","enumMember","event","function","method","macro","keyword","modifier","comment","string","number","regexp","operator","decorator"],"tokenModifiers":["declaration","definition","readonly","static","deprecated","abstract","async","modification","documentation","defaultLibrary"],"formats":["relative"],"requests":{"range":true,"full":{"delta":true}},"overlappingTokenSupport":true,"multilineTokenSupport":true,"serverCancelSupport":false,"augmentsSyntaxTokens":true},"#,
            r#""synchronization":{"dynamicRegistration":false,"willSave":true,"willSaveWaitUntil":true,"didSave":true},"#,
            r#""codeAction":{"dynamicRegistration":true,"codeActionLiteralSupport":{"codeActionKind":{"valueSet":["","quickfix","refactor","refactor.extract","refactor.inline","refactor.rewrite","source","source.organizeImports"]}},"isPreferredSupport":true,"dataSupport":true,"resolveSupport":{"properties":["edit","command"]},"disabledSupport":true,"honorsChangeAnnotations":true},"#,
            r#""codeLens":{"dynamicRegistration":false,"resolveSupport":{"properties":["command"]}},"#,
            r#""foldingRange":{"dynamicRegistration":false,"lineFoldingOnly":true,"foldingRangeKind":{"valueSet":["comment","imports","region"]},"foldingRange":{"collapsedText":true}},"#,
            r#""formatting":{"dynamicRegistration":true},"#,
            r#""rangeFormatting":{"dynamicRegistration":true,"rangesSupport":true},"#,
            r#""completion":{"dynamicRegistration":false,"completionItem":{"snippetSupport":true,"commitCharactersSupport":false,"preselectSupport":false,"deprecatedSupport":true,"documentationFormat":["markdown","plaintext"],"insertReplaceSupport":true,"resolveSupport":{"properties":["additionalTextEdits","command","documentation"]},"tagSupport":{"valueSet":[1]},"labelDetailsSupport":true},"completionItemKind":{"valueSet":[1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25]},"completionList":{"itemDefaults":["editRange","insertTextFormat","insertTextMode","data"]},"contextSupport":true},"#,
            r#""declaration":{"linkSupport":true},"#,
            r#""definition":{"linkSupport":true,"dynamicRegistration":true},"#,
            r#""documentLink":{"dynamicRegistration":false,"tooltipSupport":false},"#,
            r#""implementation":{"linkSupport":true},"#,
            r#""inlineCompletion":{"dynamicRegistration":false},"#,
            r#""typeDefinition":{"linkSupport":true},"#,
            r#""hover":{"dynamicRegistration":true,"contentFormat":["markdown","plaintext"]},"#,
            r#""signatureHelp":{"dynamicRegistration":false,"signatureInformation":{"activeParameterSupport":true,"noActiveParameterSupport":true,"documentationFormat":["markdown","plaintext"],"parameterInformation":{"labelOffsetSupport":true}}},"#,
            r#""references":{"dynamicRegistration":false},"#,
            r#""documentHighlight":{"dynamicRegistration":false},"#,
            r#""documentSymbol":{"dynamicRegistration":false,"symbolKind":{"valueSet":[1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26]},"hierarchicalDocumentSymbolSupport":true,"tagSupport":{"valueSet":[1]}},"#,
            r#""rename":{"dynamicRegistration":true,"prepareSupport":true,"honorsChangeAnnotations":true},"#,
            r#""publishDiagnostics":{"relatedInformation":true,"tagSupport":{"valueSet":[1,2]},"dataSupport":true},"#,
            r#""callHierarchy":{"dynamicRegistration":false},"#,
            r#""colorProvider":{"dynamicRegistration":true},"#,
            r#""selectionRange":{"dynamicRegistration":false},"#,
            r#""linkedEditingRange":{"dynamicRegistration":false},"#,
            r#""onTypeFormatting":{"dynamicRegistration":false}},"#,
            r#""workspace":{"#,
            r#""symbol":{"dynamicRegistration":false,"symbolKind":{"valueSet":[1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26]}},"#,
            r#""configuration":true,"#,
            r#""didChangeConfiguration":{"dynamicRegistration":false},"#,
            r#""workspaceFolders":true,"#,
            r#""applyEdit":true,"#,
            r#""workspaceEdit":{"resourceOperations":["rename","create","delete"],"normalizesLineEndings":true,"changeAnnotationSupport":{"groupsOnLabel":true}},"#,
            r#""semanticTokens":{"refreshSupport":true},"#,
            r#""didChangeWatchedFiles":{"dynamicRegistration":"#,
            $watch_dynamic,
            r#","relativePatternSupport":true},"#,
            r#""codeLens":{"refreshSupport":true},"#,
            r#""inlayHint":{"refreshSupport":true},"#,
            r#""diagnostics":{"refreshSupport":true},"#,
            r#""fileOperations":{"dynamicRegistration":false,"didCreate":false,"willCreate":false,"didRename":false,"willRename":false,"didDelete":false,"willDelete":false}},"#,
            r#""window":{"workDoneProgress":true,"showMessage":{"messageActionItem":{"additionalPropertiesSupport":true}},"showDocument":{"support":true}}}"#,
        )
    };
}

/// Static JSON payload for `vim.lsp.protocol.make_client_capabilities()`,
/// parsed via `Json::parse` to avoid ~14 KiB of constructor codegen.
#[cfg(any(target_os = "macos", windows))]
const CLIENT_CAPABILITIES_JSON: &str = client_capabilities_json!("true");
#[cfg(not(any(target_os = "macos", windows)))]
const CLIENT_CAPABILITIES_JSON: &str = client_capabilities_json!("false");

/// `vim.lsp.protocol.make_client_capabilities()`.
pub(crate) fn make_client_capabilities() -> Json {
    Json::parse(CLIENT_CAPABILITIES_JSON.as_bytes()).expect("valid static client capabilities JSON")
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
    const TABLE: &[(&str, &[&str])] = &[
        ("callHierarchyProvider", &["textDocument", "callHierarchy"]),
        ("codeActionProvider", &["textDocument", "codeAction"]),
        ("codeLensProvider", &["textDocument", "codeLens"]),
        ("colorProvider", &["textDocument", "colorProvider"]),
        ("completionProvider", &["textDocument", "completion"]),
        ("declarationProvider", &["textDocument", "declaration"]),
        ("definitionProvider", &["textDocument", "definition"]),
        ("diagnosticProvider", &["textDocument", "diagnostic"]),
        (
            "documentFormattingProvider",
            &["textDocument", "formatting"],
        ),
        (
            "documentHighlightProvider",
            &["textDocument", "documentHighlight"],
        ),
        ("documentLinkProvider", &["textDocument", "documentLink"]),
        (
            "documentOnTypeFormattingProvider",
            &["textDocument", "onTypeFormatting"],
        ),
        (
            "documentRangeFormattingProvider",
            &["textDocument", "rangeFormatting"],
        ),
        (
            "documentSymbolProvider",
            &["textDocument", "documentSymbol"],
        ),
        ("executeCommandProvider", &["workspace", "executeCommand"]),
        ("foldingRangeProvider", &["textDocument", "foldingRange"]),
        ("hoverProvider", &["textDocument", "hover"]),
        (
            "implementationProvider",
            &["textDocument", "implementation"],
        ),
        ("inlayHintProvider", &["textDocument", "inlayHint"]),
        (
            "inlineCompletionProvider",
            &["textDocument", "inlineCompletion"],
        ),
        ("inlineValueProvider", &["textDocument", "inlineValue"]),
        (
            "linkedEditingRangeProvider",
            &["textDocument", "linkedEditingRange"],
        ),
        ("monikerProvider", &["textDocument", "moniker"]),
        ("referencesProvider", &["textDocument", "references"]),
        ("renameProvider", &["textDocument", "rename"]),
        (
            "selectionRangeProvider",
            &["textDocument", "selectionRange"],
        ),
        (
            "semanticTokensProvider",
            &["textDocument", "semanticTokens"],
        ),
        ("signatureHelpProvider", &["textDocument", "signatureHelp"]),
        ("textDocumentSync", &["textDocument", "synchronization"]),
        (
            "typeDefinitionProvider",
            &["textDocument", "typeDefinition"],
        ),
        ("typeHierarchyProvider", &["textDocument", "typeHierarchy"]),
        (
            "workspace/didChangeConfiguration",
            &["workspace", "didChangeConfiguration"],
        ),
        (
            "workspace/didChangeWatchedFiles",
            &["workspace", "didChangeWatchedFiles"],
        ),
        (
            "workspace/didCreateFiles",
            &["workspace", "fileOperations", "didCreate"],
        ),
        (
            "workspace/didDeleteFiles",
            &["workspace", "fileOperations", "didDelete"],
        ),
        (
            "workspace/didRenameFiles",
            &["workspace", "fileOperations", "didRename"],
        ),
        (
            "workspace/textDocumentContent",
            &["workspace", "textDocumentContent"],
        ),
        (
            "workspace/willCreateFiles",
            &["workspace", "fileOperations", "willCreate"],
        ),
        (
            "workspace/willDeleteFiles",
            &["workspace", "fileOperations", "willDelete"],
        ),
        (
            "workspace/willRenameFiles",
            &["workspace", "fileOperations", "willRename"],
        ),
        ("workspaceSymbolProvider", &["workspace", "symbol"]),
    ];
    TABLE.iter().find(|&&(k, _)| k == provider).map(|&(_, v)| v)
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
    const TABLE: &[(&str, &[&str])] = &[
        ("callHierarchy/incomingCalls", &["callHierarchyProvider"]),
        ("callHierarchy/outgoingCalls", &["callHierarchyProvider"]),
        (
            "codeAction/resolve",
            &["codeActionProvider", "resolveProvider"],
        ),
        ("codeLens/resolve", &["codeLensProvider", "resolveProvider"]),
        (
            "completionItem/resolve",
            &["completionProvider", "resolveProvider"],
        ),
        (
            "documentLink/resolve",
            &["documentLinkProvider", "resolveProvider"],
        ),
        (
            "inlayHint/resolve",
            &["inlayHintProvider", "resolveProvider"],
        ),
        ("textDocument/codeAction", &["codeActionProvider"]),
        ("textDocument/codeLens", &["codeLensProvider"]),
        ("textDocument/colorPresentation", &["colorProvider"]),
        ("textDocument/documentColor", &["colorProvider"]),
        ("textDocument/completion", &["completionProvider"]),
        ("textDocument/declaration", &["declarationProvider"]),
        ("textDocument/definition", &["definitionProvider"]),
        ("textDocument/diagnostic", &["diagnosticProvider"]),
        ("textDocument/didChange", &["textDocumentSync"]),
        ("textDocument/didClose", &["textDocumentSync", "openClose"]),
        ("textDocument/didOpen", &["textDocumentSync", "openClose"]),
        ("textDocument/didSave", &["textDocumentSync", "save"]),
        (
            "textDocument/documentHighlight",
            &["documentHighlightProvider"],
        ),
        ("textDocument/documentLink", &["documentLinkProvider"]),
        ("textDocument/documentSymbol", &["documentSymbolProvider"]),
        ("textDocument/foldingRange", &["foldingRangeProvider"]),
        ("textDocument/formatting", &["documentFormattingProvider"]),
        ("textDocument/hover", &["hoverProvider"]),
        ("textDocument/implementation", &["implementationProvider"]),
        ("textDocument/inlayHint", &["inlayHintProvider"]),
        (
            "textDocument/inlineCompletion",
            &["inlineCompletionProvider"],
        ),
        ("textDocument/inlineValue", &["inlineValueProvider"]),
        (
            "textDocument/linkedEditingRange",
            &["linkedEditingRangeProvider"],
        ),
        ("textDocument/moniker", &["monikerProvider"]),
        (
            "textDocument/onTypeFormatting",
            &["documentOnTypeFormattingProvider"],
        ),
        (
            "textDocument/prepareCallHierarchy",
            &["callHierarchyProvider"],
        ),
        (
            "textDocument/prepareRename",
            &["renameProvider", "prepareProvider"],
        ),
        (
            "textDocument/prepareTypeHierarchy",
            &["typeHierarchyProvider"],
        ),
        (
            "textDocument/rangeFormatting",
            &["documentRangeFormattingProvider"],
        ),
        (
            "textDocument/rangesFormatting",
            &["documentRangeFormattingProvider", "rangesSupport"],
        ),
        ("textDocument/references", &["referencesProvider"]),
        ("textDocument/rename", &["renameProvider"]),
        ("textDocument/selectionRange", &["selectionRangeProvider"]),
        (
            "textDocument/semanticTokens/full",
            &["semanticTokensProvider"],
        ),
        ("textDocument/semanticTokens", &["semanticTokensProvider"]),
        (
            "textDocument/semanticTokens/full/delta",
            &["semanticTokensProvider", "full", "delta"],
        ),
        (
            "textDocument/semanticTokens/range",
            &["semanticTokensProvider", "range"],
        ),
        ("textDocument/signatureHelp", &["signatureHelpProvider"]),
        ("textDocument/typeDefinition", &["typeDefinitionProvider"]),
        ("textDocument/willSave", &["textDocumentSync", "willSave"]),
        (
            "textDocument/willSaveWaitUntil",
            &["textDocumentSync", "willSaveWaitUntil"],
        ),
        (
            "workspaceSymbol/resolve",
            &["workspaceSymbolProvider", "resolveProvider"],
        ),
        (
            "workspace/diagnostic",
            &["diagnosticProvider", "workspaceDiagnostics"],
        ),
        (
            "workspace/didChangeWorkspaceFolders",
            &["workspace", "workspaceFolders", "changeNotifications"],
        ),
        (
            "workspace/didCreateFiles",
            &["workspace", "fileOperations", "didCreate"],
        ),
        (
            "workspace/didDeleteFiles",
            &["workspace", "fileOperations", "didDelete"],
        ),
        (
            "workspace/didRenameFiles",
            &["workspace", "fileOperations", "didRename"],
        ),
        ("workspace/executeCommand", &["executeCommandProvider"]),
        ("workspace/symbol", &["workspaceSymbolProvider"]),
        (
            "workspace/textDocumentContent",
            &["workspace", "textDocumentContent"],
        ),
        (
            "workspace/willCreateFiles",
            &["workspace", "fileOperations", "willCreate"],
        ),
        (
            "workspace/willDeleteFiles",
            &["workspace", "fileOperations", "willDelete"],
        ),
        (
            "workspace/willRenameFiles",
            &["workspace", "fileOperations", "willRename"],
        ),
        (
            "workspace/workspaceFolders",
            &["workspace", "workspaceFolders"],
        ),
    ];
    TABLE
        .iter()
        .find(|&&(k, _)| k == method)
        .map(|&(_, path)| path.to_vec())
}

/// `protocol._method_supports_dynamic_registration`.
pub(crate) fn method_supports_dynamic_registration(method: &str) -> bool {
    const METHODS: &[&str] = &[
        "notebookDocument/didChange",
        "notebookDocument/didClose",
        "notebookDocument/didOpen",
        "notebookDocument/didSave",
        "textDocument/codeAction",
        "textDocument/codeLens",
        "textDocument/colorPresentation",
        "textDocument/completion",
        "textDocument/declaration",
        "textDocument/definition",
        "textDocument/diagnostic",
        "textDocument/didChange",
        "textDocument/didClose",
        "textDocument/didOpen",
        "textDocument/didSave",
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
        "textDocument/rangesFormatting",
        "textDocument/references",
        "textDocument/rename",
        "textDocument/selectionRange",
        "textDocument/semanticTokens/full",
        "textDocument/semanticTokens/full/delta",
        "textDocument/semanticTokens/range",
        "textDocument/signatureHelp",
        "textDocument/typeDefinition",
        "textDocument/willSave",
        "textDocument/willSaveWaitUntil",
        "workspace/didChangeConfiguration",
        "workspace/didChangeWatchedFiles",
        "workspace/didChangeWorkspaceFolders",
        "workspace/didCreateFiles",
        "workspace/didDeleteFiles",
        "workspace/didRenameFiles",
        "workspace/executeCommand",
        "workspace/symbol",
        "workspace/textDocumentContent",
        "workspace/willCreateFiles",
        "workspace/willDeleteFiles",
        "workspace/willRenameFiles",
    ];
    METHODS.contains(&method)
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
