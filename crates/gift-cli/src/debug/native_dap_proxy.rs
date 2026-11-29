//! @spec(SPEC-M7)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Mode B Native Rust-0 Debugger Proxy (`lldb-dap` / `gdb -i=dap`) with
//! deterministic `GFTSPAN2` bidirectional `.gift` <-> `.rs` source-map
//! translation for DAP 1.68 `setBreakpoints` requests and `stackTrace`
//! responses (consuming `target/gift_spans.bin` with safe fallback).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use gift_v1_frontend::wire_contracts::{
    GftSpanTable, SpanFileEntry, SpanWireDiagnostic, SpanWireFormat, WireError, decode_gftspan,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Supported native DWARF/DAP debugger backends for Mode B Rust-0 binaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum NativeDebuggerBackend {
    /// LLVM `lldb-dap` native DAP 1.68 adapter.
    LldbDap,
    /// GNU GDB 14+ native DAP adapter (`gdb -i=dap`).
    GdbDap,
}

impl NativeDebuggerBackend {
    /// Returns the executable name for this native debugger backend.
    #[must_use]
    pub const fn binary_name(&self) -> &'static str {
        match self {
            Self::LldbDap => "lldb-dap",
            Self::GdbDap => "gdb",
        }
    }

    /// Returns the CLI flags required to launch this backend in DAP stdio mode.
    #[must_use]
    pub const fn dap_args(&self) -> &'static [&'static str] {
        match self {
            Self::LldbDap => &[],
            Self::GdbDap => &["-i=dap"],
        }
    }
}

/// Single `GFTSPAN2` line mapping linking a `.gift` source coordinate to its
/// emitted Rust-0 `.rs` coordinate.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NativeSpanEntry {
    pub gift_file: String,
    pub gift_line: u32,
    pub rust_file: String,
    pub rust_line: u32,
}

/// Bidirectional `GFTSPAN2` DAP proxy translating `.gift` breakpoints into
/// emitted Rust-0 `.rs` coordinates and reverse-mapping native `stackTrace`
/// frames back to original `.gift` files and lines.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NativeDapProxy {
    gift_to_rust: BTreeMap<(String, u32), (String, u32)>,
    rust_to_gift: BTreeMap<(String, u32), (String, u32)>,
    span_format: Option<SpanWireFormat>,
    legacy_diagnostics: Vec<SpanWireDiagnostic>,
}

impl NativeDapProxy {
    /// Creates an empty [`NativeDapProxy`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds a deterministic [`NativeDapProxy`] from a slice of [`NativeSpanEntry`] items.
    #[must_use]
    pub fn from_entries(entries: &[NativeSpanEntry]) -> Self {
        let mut proxy = Self::new();
        for entry in entries {
            proxy.insert(entry.clone());
        }
        proxy
    }

    /// Builds a deterministic [`NativeDapProxy`] directly from a decoded canonical
    /// `GFTSPAN2` [`GftSpanTable`].
    #[must_use]
    pub fn from_gftspan2_table(table: &GftSpanTable) -> Self {
        let mut proxy = Self::new();
        proxy.span_format = Some(SpanWireFormat::GftSpan2);

        let files_by_id: BTreeMap<u32, &SpanFileEntry> =
            table.files.iter().map(|f| (f.file_id, f)).collect();

        // First pass: generic source spans (kind == 0).
        // Second pass: explicit bidirectional `.gift` <-> `.rs` declaration mappings (kind == 1)
        // take precedence over generic spans on the same line.
        for target_kind in [0u8, 1u8] {
            for entry in &table.entries {
                if entry.kind != target_kind {
                    continue;
                }
                let Some(gift_file_entry) = files_by_id.get(&entry.file_id) else {
                    continue;
                };
                if gift_file_entry.kind != 0 {
                    continue;
                }
                let rust_file = resolve_paired_rust_file(&files_by_id, gift_file_entry);
                let gift_line = entry.sugar_origin.max(1);
                let rust_line = if entry.kind == 1 && entry.pass_origin > 0 {
                    entry.pass_origin
                } else {
                    gift_line
                };
                proxy.insert(NativeSpanEntry {
                    gift_file: gift_file_entry.path.clone(),
                    gift_line,
                    rust_file,
                    rust_line,
                });
            }
        }

        proxy
    }

    /// Decodes a `target/gift_spans.bin` wire payload (`GFTSPAN2` primary path or explicit
    /// legacy `GFTSPAN1` compatibility path with observable diagnostics) into a [`NativeDapProxy`].
    pub fn from_wire_bytes(bytes: &[u8]) -> Result<Self, WireError> {
        let decoded = decode_gftspan(bytes)?;
        if let Some(gft2) = &decoded.gftspan2 {
            return Ok(Self::from_gftspan2_table(gft2));
        }

        let mut proxy = Self::new();
        proxy.span_format = Some(decoded.format);
        proxy.legacy_diagnostics = decoded.diagnostics;
        for record in &decoded.table.entries {
            let gift_file = format!("file_{}.gift", record.file_id);
            let rust_file = format!("src/file_{}.rs", record.file_id);
            let line = record.line.max(1);
            proxy.insert(NativeSpanEntry {
                gift_file,
                gift_line: line,
                rust_file,
                rust_line: line,
            });
        }
        Ok(proxy)
    }

    /// Loads a [`NativeDapProxy`] directly from a `gift_spans.bin` file on disk.
    pub fn from_spans_bin_file(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|err| {
            format!(
                "failed to read GFTSPAN2 source map '{}': {err}",
                path.display()
            )
        })?;
        Self::from_wire_bytes(&bytes).map_err(|err| {
            format!(
                "failed to decode GFTSPAN2 source map '{}': {err}",
                path.display()
            )
        })
    }

    /// Prefers `workspace_root/target/gift_spans.bin` (canonical `GFTSPAN2` byte contract),
    /// safely degrading to `fallback_entries` when the artifact is absent or unreadable.
    #[must_use]
    pub fn load_or_fallback(workspace_root: &Path, fallback_entries: &[NativeSpanEntry]) -> Self {
        let spans_path = workspace_root.join("target").join("gift_spans.bin");
        if spans_path.is_file()
            && let Ok(proxy) = Self::from_spans_bin_file(&spans_path)
        {
            return proxy;
        }
        Self::from_entries(fallback_entries)
    }

    /// Returns the wire format decoded when loaded from a binary span contract, if any.
    #[must_use]
    pub const fn span_format(&self) -> Option<SpanWireFormat> {
        self.span_format
    }

    /// Returns any observable deprecation diagnostics emitted while decoding a legacy `GFTSPAN1` file.
    #[must_use]
    pub fn legacy_diagnostics(&self) -> &[SpanWireDiagnostic] {
        &self.legacy_diagnostics
    }

    /// Inserts a single bidirectional `GFTSPAN2` mapping entry.
    pub fn insert(&mut self, entry: NativeSpanEntry) {
        self.gift_to_rust.insert(
            (entry.gift_file.clone(), entry.gift_line),
            (entry.rust_file.clone(), entry.rust_line),
        );
        self.rust_to_gift.insert(
            (entry.rust_file, entry.rust_line),
            (entry.gift_file, entry.gift_line),
        );
    }

    /// Returns the number of indexed `.gift` -> `.rs` mappings.
    #[must_use]
    pub fn len(&self) -> usize {
        self.gift_to_rust.len()
    }

    /// Returns `true` when no `GFTSPAN2` mappings are loaded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.gift_to_rust.is_empty()
    }

    /// Translates a `.gift` breakpoint coordinate `(gift_file, gift_line)` into
    /// its corresponding emitted Rust-0 `(rust_file, rust_line)`.
    #[must_use]
    pub fn translate_gift_breakpoint_to_rust(
        &self,
        gift_file: &str,
        gift_line: u32,
    ) -> Option<(String, u32)> {
        self.gift_to_rust
            .get(&(gift_file.to_owned(), gift_line))
            .cloned()
    }

    /// Reverse-maps a native Rust-0 stack frame `(rust_file, rust_line)` back to
    /// its original `.gift` coordinate `(gift_file, gift_line)`.
    #[must_use]
    pub fn translate_rust_frame_to_gift(
        &self,
        rust_file: &str,
        rust_line: u32,
    ) -> Option<(String, u32)> {
        self.rust_to_gift
            .get(&(rust_file.to_owned(), rust_line))
            .cloned()
    }

    /// Rewrites a DAP 1.68 `setBreakpoints` payload (either a full request
    /// envelope with `arguments` or a direct `arguments` object) from `.gift`
    /// source coordinates to emitted Rust-0 `.rs` coordinates.
    #[must_use]
    pub fn rewrite_set_breakpoints_request(&self, body: &Value) -> Value {
        let mut cloned = body.clone();
        if let Some(args) = cloned.get_mut("arguments") {
            self.rewrite_set_breakpoints_args_in_place(args);
        } else {
            self.rewrite_set_breakpoints_args_in_place(&mut cloned);
        }
        cloned
    }

    /// Rewrites a DAP 1.68 `stackTrace` response payload (either a full response
    /// envelope with `body.stackFrames` or a direct body object with
    /// `stackFrames`) from emitted Rust-0 `.rs` frames back to `.gift` frames.
    #[must_use]
    pub fn rewrite_stack_trace_response(&self, body: &Value) -> Value {
        let mut cloned = body.clone();
        if let Some(inner_body) = cloned.get_mut("body") {
            self.rewrite_stack_frames_in_place(inner_body);
        } else {
            self.rewrite_stack_frames_in_place(&mut cloned);
        }
        cloned
    }

    /// Builds a deterministic Mode B native DAP launch specification for the
    /// selected backend (`lldb-dap` or `gdb -i=dap`) targeting `binary_path`.
    #[must_use]
    pub fn build_launch_spec(backend: NativeDebuggerBackend, binary_path: &str) -> Value {
        let args: Vec<&str> = backend.dap_args().to_vec();
        let launch_arguments = match backend {
            NativeDebuggerBackend::LldbDap => json!({
                "type": "lldb-dap",
                "request": "launch",
                "program": binary_path,
                "stopOnEntry": true,
                "initCommands": []
            }),
            NativeDebuggerBackend::GdbDap => json!({
                "type": "gdb",
                "request": "launch",
                "program": binary_path,
                "stopAtBeginningOfMainSubprogram": true
            }),
        };

        json!({
            "backend": backend.binary_name(),
            "command": backend.binary_name(),
            "args": args,
            "protocol": "dap-1.68",
            "transport": "stdio",
            "sourcemap_format": "GFTSPAN2",
            "binary_path": binary_path,
            "launch_arguments": launch_arguments
        })
    }

    fn rewrite_set_breakpoints_args_in_place(&self, args: &mut Value) {
        let Some(gift_file) = args
            .get("source")
            .and_then(|s| s.get("path"))
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            return;
        };

        let mut mapped_rust_file: Option<String> = None;

        if let Some(bps) = args.get_mut("breakpoints").and_then(Value::as_array_mut) {
            for bp in bps.iter_mut() {
                let Some(line_u64) = bp.get("line").and_then(Value::as_u64) else {
                    continue;
                };
                let Ok(gift_line) = u32::try_from(line_u64) else {
                    continue;
                };
                if let Some((rust_file, rust_line)) =
                    self.translate_gift_breakpoint_to_rust(&gift_file, gift_line)
                {
                    if mapped_rust_file.is_none() {
                        mapped_rust_file = Some(rust_file);
                    }
                    if let Some(obj) = bp.as_object_mut() {
                        obj.insert(String::from("line"), json!(rust_line));
                    }
                }
            }
        }

        if let Some(lines) = args.get_mut("lines").and_then(Value::as_array_mut) {
            for entry in lines.iter_mut() {
                let Some(line_u64) = entry.as_u64() else {
                    continue;
                };
                let Ok(gift_line) = u32::try_from(line_u64) else {
                    continue;
                };
                if let Some((rust_file, rust_line)) =
                    self.translate_gift_breakpoint_to_rust(&gift_file, gift_line)
                {
                    if mapped_rust_file.is_none() {
                        mapped_rust_file = Some(rust_file);
                    }
                    *entry = json!(rust_line);
                }
            }
        }

        if let Some(rust_file) = mapped_rust_file
            && let Some(src_obj) = args.get_mut("source").and_then(Value::as_object_mut)
        {
            src_obj.insert(String::from("path"), json!(rust_file));
            if let Some(name) = file_basename(&rust_file) {
                src_obj.insert(String::from("name"), json!(name));
            }
        }
    }

    fn rewrite_stack_frames_in_place(&self, body: &mut Value) {
        let Some(frames) = body.get_mut("stackFrames").and_then(Value::as_array_mut) else {
            return;
        };

        for frame in frames.iter_mut() {
            let rust_file = frame
                .get("source")
                .and_then(|s| s.get("path"))
                .and_then(Value::as_str)
                .map(str::to_owned);
            let rust_line = frame
                .get("line")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok());

            let (Some(rust_file), Some(rust_line)) = (rust_file, rust_line) else {
                continue;
            };

            if let Some((gift_file, gift_line)) =
                self.translate_rust_frame_to_gift(&rust_file, rust_line)
                && let Some(frame_obj) = frame.as_object_mut()
            {
                frame_obj.insert(String::from("line"), json!(gift_line));
                if let Some(src_obj) = frame_obj.get_mut("source").and_then(Value::as_object_mut) {
                    src_obj.insert(String::from("path"), json!(gift_file));
                    if let Some(name) = file_basename(&gift_file) {
                        src_obj.insert(String::from("name"), json!(name));
                    }
                }
            }
        }
    }
}

fn resolve_paired_rust_file(
    files_by_id: &BTreeMap<u32, &SpanFileEntry>,
    gift_file: &SpanFileEntry,
) -> String {
    if let Some(next_entry) = files_by_id.get(&gift_file.file_id.saturating_add(1))
        && next_entry.kind == 2
    {
        return next_entry.path.clone();
    }
    let gift_stem = Path::new(&gift_file.path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("module");
    for candidate in files_by_id.values() {
        if candidate.kind == 2
            && Path::new(&candidate.path)
                .file_stem()
                .and_then(|s| s.to_str())
                == Some(gift_stem)
        {
            return candidate.path.clone();
        }
    }
    format!("src/{gift_stem}.rs")
}

fn file_basename(path: &str) -> Option<String> {
    Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::{NativeDapProxy, NativeDebuggerBackend, NativeSpanEntry};
    use serde_json::json;

    fn sample_proxy() -> NativeDapProxy {
        NativeDapProxy::from_entries(&[
            NativeSpanEntry {
                gift_file: String::from("src/ledger.gift"),
                gift_line: 14,
                rust_file: String::from("target/rust0/src/ledger.rs"),
                rust_line: 82,
            },
            NativeSpanEntry {
                gift_file: String::from("src/ledger.gift"),
                gift_line: 21,
                rust_file: String::from("target/rust0/src/ledger.rs"),
                rust_line: 109,
            },
        ])
    }

    #[test]
    fn backend_binary_names_and_dap_args_match_native_adapters() {
        assert_eq!(NativeDebuggerBackend::LldbDap.binary_name(), "lldb-dap");
        assert!(NativeDebuggerBackend::LldbDap.dap_args().is_empty());

        assert_eq!(NativeDebuggerBackend::GdbDap.binary_name(), "gdb");
        assert_eq!(NativeDebuggerBackend::GdbDap.dap_args(), &["-i=dap"]);
    }

    #[test]
    fn bidirectional_span_lookup_translates_gift_and_rust_coordinates() {
        let proxy = sample_proxy();
        assert_eq!(proxy.len(), 2);
        assert!(!proxy.is_empty());

        assert_eq!(
            proxy.translate_gift_breakpoint_to_rust("src/ledger.gift", 14),
            Some((String::from("target/rust0/src/ledger.rs"), 82))
        );
        assert_eq!(
            proxy.translate_rust_frame_to_gift("target/rust0/src/ledger.rs", 109),
            Some((String::from("src/ledger.gift"), 21))
        );
        assert_eq!(
            proxy.translate_gift_breakpoint_to_rust("src/ledger.gift", 999),
            None
        );
        assert_eq!(
            proxy.translate_rust_frame_to_gift("src/runtime_glue.rs", 12),
            None
        );
    }

    #[test]
    fn rewrite_set_breakpoints_request_maps_gift_to_rust_in_envelope_and_direct_args() {
        let proxy = sample_proxy();

        let request = json!({
            "seq": 3,
            "type": "request",
            "command": "setBreakpoints",
            "arguments": {
                "source": {
                    "name": "ledger.gift",
                    "path": "src/ledger.gift"
                },
                "breakpoints": [
                    { "line": 14, "condition": "amount > 0" },
                    { "line": 21 },
                    { "line": 99 }
                ],
                "lines": [14, 21]
            }
        });

        let rewritten = proxy.rewrite_set_breakpoints_request(&request);
        assert_eq!(
            rewritten["arguments"]["source"]["path"],
            json!("target/rust0/src/ledger.rs")
        );
        assert_eq!(rewritten["arguments"]["source"]["name"], json!("ledger.rs"));
        assert_eq!(rewritten["arguments"]["breakpoints"][0]["line"], json!(82));
        assert_eq!(
            rewritten["arguments"]["breakpoints"][0]["condition"],
            json!("amount > 0")
        );
        assert_eq!(rewritten["arguments"]["breakpoints"][1]["line"], json!(109));
        // Unmapped line preserved verbatim.
        assert_eq!(rewritten["arguments"]["breakpoints"][2]["line"], json!(99));
        assert_eq!(rewritten["arguments"]["lines"], json!([82, 109]));

        // Direct arguments payload (without outer request envelope) also rewrites cleanly.
        let direct_args = json!({
            "source": { "path": "src/ledger.gift" },
            "breakpoints": [{ "line": 14 }]
        });
        let rewritten_direct = proxy.rewrite_set_breakpoints_request(&direct_args);
        assert_eq!(
            rewritten_direct["source"]["path"],
            json!("target/rust0/src/ledger.rs")
        );
        assert_eq!(rewritten_direct["breakpoints"][0]["line"], json!(82));
    }

    #[test]
    fn rewrite_stack_trace_response_maps_rust_frames_back_to_gift() {
        let proxy = sample_proxy();

        let response = json!({
            "seq": 7,
            "type": "response",
            "request_seq": 6,
            "success": true,
            "command": "stackTrace",
            "body": {
                "stackFrames": [
                    {
                        "id": 1,
                        "name": "settle_transfer",
                        "source": {
                            "name": "ledger.rs",
                            "path": "target/rust0/src/ledger.rs"
                        },
                        "line": 82,
                        "column": 5
                    },
                    {
                        "id": 2,
                        "name": "std::rt::lang_start",
                        "source": {
                            "name": "rt.rs",
                            "path": "/rustc/library/std/src/rt.rs"
                        },
                        "line": 166,
                        "column": 1
                    }
                ],
                "totalFrames": 2
            }
        });

        let rewritten = proxy.rewrite_stack_trace_response(&response);
        let frames = &rewritten["body"]["stackFrames"];
        assert_eq!(frames[0]["source"]["path"], json!("src/ledger.gift"));
        assert_eq!(frames[0]["source"]["name"], json!("ledger.gift"));
        assert_eq!(frames[0]["line"], json!(14));
        // Unmapped runtime frame remains untouched.
        assert_eq!(
            frames[1]["source"]["path"],
            json!("/rustc/library/std/src/rt.rs")
        );
        assert_eq!(frames[1]["line"], json!(166));
    }

    #[test]
    fn build_launch_spec_produces_deterministic_lldb_and_gdb_specs() {
        let lldb = NativeDapProxy::build_launch_spec(
            NativeDebuggerBackend::LldbDap,
            "target/debug/ledger_app",
        );
        assert_eq!(lldb["backend"], json!("lldb-dap"));
        assert_eq!(lldb["command"], json!("lldb-dap"));
        assert_eq!(lldb["args"], json!([]));
        assert_eq!(lldb["sourcemap_format"], json!("GFTSPAN2"));
        assert_eq!(
            lldb["launch_arguments"]["program"],
            json!("target/debug/ledger_app")
        );

        let gdb = NativeDapProxy::build_launch_spec(
            NativeDebuggerBackend::GdbDap,
            "target/debug/ledger_app",
        );
        assert_eq!(gdb["backend"], json!("gdb"));
        assert_eq!(gdb["command"], json!("gdb"));
        assert_eq!(gdb["args"], json!(["-i=dap"]));
        assert_eq!(
            gdb["launch_arguments"]["stopAtBeginningOfMainSubprogram"],
            json!(true)
        );
    }

    #[test]
    fn consumes_gftspan2_wire_bytes_and_supports_file_load_with_safe_fallback() {
        use gift_v1_frontend::wire_contracts::{
            GFTSPAN1_VERSION, GFTSPAN2_FLAG_HAS_DEFSYM, GftSpanTable, SpanFileEntry, SpanRecord,
            SpanTable, SpanWireEntry, SpanWireFormat, WARN_WIRE_GFTSPAN1_LEGACY,
            encode_gftspan2_table,
        };
        use std::fs;
        use std::sync::atomic::{AtomicU64, Ordering};

        static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

        let table = GftSpanTable {
            flags: GFTSPAN2_FLAG_HAS_DEFSYM,
            build_hash: [0xAB; 32],
            files: vec![
                SpanFileEntry {
                    file_id: 0,
                    kind: 0,
                    path: String::from("src/ledger.gift"),
                },
                SpanFileEntry {
                    file_id: 1,
                    kind: 2,
                    path: String::from("src/ledger.rs"),
                },
            ],
            entries: vec![SpanWireEntry {
                ir_node_id: 1,
                file_id: 0,
                byte_start: 10,
                byte_end: 48,
                sugar_origin: 14,
                pass_origin: 82,
                zone: 0,
                kind: 1,
                reserved: 0,
                def_sym_id: 0,
            }],
            def_syms: vec![String::from("ledger::settle_transfer")],
        };

        let wire_bytes = encode_gftspan2_table(&table).expect("GFTSPAN2 should encode");
        let proxy =
            NativeDapProxy::from_wire_bytes(&wire_bytes).expect("proxy must decode GFTSPAN2");
        assert_eq!(proxy.span_format(), Some(SpanWireFormat::GftSpan2));
        assert!(proxy.legacy_diagnostics().is_empty());
        assert_eq!(
            proxy.translate_gift_breakpoint_to_rust("src/ledger.gift", 14),
            Some((String::from("src/ledger.rs"), 82))
        );
        assert_eq!(
            proxy.translate_rust_frame_to_gift("src/ledger.rs", 82),
            Some((String::from("src/ledger.gift"), 14))
        );

        // Disk loading prefers target/gift_spans.bin and safely degrades when absent.
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "gift_dap_proxy_gftspan2_{}_{seq}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let fallback = vec![NativeSpanEntry {
            gift_file: String::from("src/fallback.gift"),
            gift_line: 7,
            rust_file: String::from("src/fallback.rs"),
            rust_line: 33,
        }];
        let degraded = NativeDapProxy::load_or_fallback(&root, &fallback);
        assert_eq!(degraded.span_format(), None);
        assert_eq!(
            degraded.translate_gift_breakpoint_to_rust("src/fallback.gift", 7),
            Some((String::from("src/fallback.rs"), 33))
        );

        fs::create_dir_all(root.join("target")).expect("create temp target dir");
        fs::write(root.join("target/gift_spans.bin"), &wire_bytes).expect("write gift_spans.bin");
        let loaded = NativeDapProxy::load_or_fallback(&root, &fallback);
        assert_eq!(loaded.span_format(), Some(SpanWireFormat::GftSpan2));
        assert_eq!(
            loaded.translate_gift_breakpoint_to_rust("src/ledger.gift", 14),
            Some((String::from("src/ledger.rs"), 82))
        );
        let _ = fs::remove_dir_all(&root);

        // Legacy GFTSPAN1 inbound compatibility emits observable deprecation diagnostic.
        let legacy_bytes = SpanTable {
            version: GFTSPAN1_VERSION,
            entries: vec![SpanRecord {
                file_id: 0,
                start_byte: 0,
                end_byte: 12,
                line: 5,
                col: 1,
            }],
        }
        .encode_gftspan1_legacy()
        .expect("legacy GFTSPAN1 should encode");
        let legacy_proxy = NativeDapProxy::from_wire_bytes(&legacy_bytes)
            .expect("proxy must decode legacy GFTSPAN1");
        assert_eq!(
            legacy_proxy.span_format(),
            Some(SpanWireFormat::LegacyGftSpan1)
        );
        assert_eq!(legacy_proxy.legacy_diagnostics().len(), 1);
        assert_eq!(
            legacy_proxy.legacy_diagnostics()[0].code,
            WARN_WIRE_GFTSPAN1_LEGACY
        );
    }
}
