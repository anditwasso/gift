//! @spec(SPEC-M7)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Project scaffolding subcommands for `giftc`:
//! - [`cmd_new`]: Create a new Gift project directory from a template (`app`, `lib`,
//!   `service`, `embedded`, `wasm`).
//! - [`cmd_init`]: Initialize a Gift project in an existing directory.
//!
//! Emits strictly valid P-1 22-keyword `.gift` sources, `gift.toml`, `.gitignore`,
//! `.vscode/settings.json` (`giftc lsp`), and `.vscode/launch.json` (`giftc debug --dap`).

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use gift_cli::cli_envelope::{CliDiagnosticEntry, GiftCliJsonEnvelope, GiftExitCode};
use gift_v1_frontend::diagnostic_catalog_ssot::{ERR_E_IO_PATH, ERR_E_IO_SYMLINK};
use serde::Serialize;

const MANIFEST_GIFT_TOML: &str = "gift.toml";
const FILE_GITIGNORE: &str = ".gitignore";
const FILE_SRC_MAIN: &str = "src/main.gift";
const FILE_SRC_LIB: &str = "src/lib.gift";
const FILE_BASIC_TEST: &str = "tests/basic_test.gift";
const FILE_VSCODE_SETTINGS: &str = ".vscode/settings.json";
const FILE_VSCODE_LAUNCH: &str = ".vscode/launch.json";

const DEFAULT_EDITION: &str = "2024";
const DEFAULT_LICENSE: &str = "MPL-2.0";
const CAP_SCRATCH_2K: usize = 2_048;
const CAP_STACK_4K: usize = 4_096;
const CAP_STACK_16K: usize = 16_384;
const CAP_STACK_64K: usize = 65_536;
const CAP_STEP_STACK_EMBEDDED: usize = 512;
const CAP_STEP_FUEL_HOST: u64 = 1_000_000;
const CAP_STEP_FUEL_COMPACT: u64 = 100_000;
const CAP_CALL_DEPTH_HOST: usize = 64;
const CAP_CALL_DEPTH_WASM: usize = 32;
const CAP_CALL_DEPTH_EMBEDDED: usize = 16;
const CAP_THREAD_STACK_SERVER: usize = 2_097_152;
const CAP_PAYLOAD_16M: usize = 16_777_216;
const CAP_COLLECTION_256: usize = 256;
const CAP_INFLIGHT_4K: usize = 4_096;
const CAP_INFLIGHT_WASM: usize = 256;
const CAP_INFLIGHT_EMBEDDED: usize = 16;
const CAP_RETENTION_INBOX_HOST: u64 = 604_800;
const CAP_RETENTION_BROKER_HOST: u64 = 259_200;
const CAP_RETENTION_INBOX_COMPACT: u64 = 172_800;
const CAP_RETENTION_BROKER_COMPACT: u64 = 86_400;
const CAP_CPS_DEPTH_HOST: u32 = 64;
const CAP_CPS_DEPTH_COMPACT: u32 = 8;

const ERR_E_CLI_JSON: &str = "E-CLI-JSON";
const ERR_E_CLI_USAGE: &str = "E-CLI-USAGE";
const ERR_E_IO_MKDIR: &str = "E-IO-MKDIR";
const ERR_E_IO_WRITE: &str = "E-IO-WRITE";
const ERR_E_SCAFFOLD_CWD: &str = "E-SCAFFOLD-CWD";
const ERR_E_SCAFFOLD_DIR_EXISTS: &str = "E-SCAFFOLD-DIR-EXISTS";
const ERR_E_SCAFFOLD_INVALID_NAME: &str = "E-SCAFFOLD-INVALID-NAME";
const ERR_E_SCAFFOLD_UNKNOWN_TEMPLATE: &str = "E-SCAFFOLD-UNKNOWN-TEMPLATE";

const USAGE_NEW: &str =
    "Usage: giftc new <name> [--template <app|lib|service|embedded|wasm>] [--force] [--json]";
const USAGE_INIT: &str = "Usage: giftc init [dir] [--name <name>] [--template <app|lib|service|embedded|wasm>] [--force] [--json]";

/// Target emission profile selected for a Gift project or template.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum BuildTargetKind {
    StdBin,
    StdLib,
    NoStdEmbedded,
    NoStdWasm,
}

/// Supported project scaffolding templates for `giftc new` and `giftc init`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectTemplate {
    App,
    Lib,
    Service,
    Embedded,
    Wasm,
}

impl ProjectTemplate {
    /// Parses a template name (`app`, `lib`, `service`, `embedded`, `wasm`).
    ///
    /// # Errors
    /// Returns an `ERR_E_SCAFFOLD_UNKNOWN_TEMPLATE` diagnostic for unrecognized names.
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "app" => Ok(Self::App),
            "lib" => Ok(Self::Lib),
            "service" => Ok(Self::Service),
            "embedded" => Ok(Self::Embedded),
            "wasm" => Ok(Self::Wasm),
            other => Err(format!(
                "{ERR_E_SCAFFOLD_UNKNOWN_TEMPLATE}: unknown template `{other}`; expected one of `app`, `lib`, `service`, `embedded`, `wasm`"
            )),
        }
    }

    /// Returns the canonical lowercase CLI identifier for this template.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Lib => "lib",
            Self::Service => "service",
            Self::Embedded => "embedded",
            Self::Wasm => "wasm",
        }
    }

    /// Returns the canonical [`BuildTargetKind`] for this scaffolding template.
    #[must_use]
    pub const fn build_target_kind(self) -> BuildTargetKind {
        match self {
            Self::App | Self::Service => BuildTargetKind::StdBin,
            Self::Lib => BuildTargetKind::StdLib,
            Self::Embedded => BuildTargetKind::NoStdEmbedded,
            Self::Wasm => BuildTargetKind::NoStdWasm,
        }
    }

    /// Returns the canonical entry `.gift` path for this template.
    #[must_use]
    pub const fn entry_rel(self) -> &'static str {
        match self {
            Self::App | Self::Service => FILE_SRC_MAIN,
            Self::Lib | Self::Embedded | Self::Wasm => FILE_SRC_LIB,
        }
    }
}

/// Deterministic summary returned by [`scaffold_project`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScaffoldResult {
    pub project_dir: PathBuf,
    pub created_files: Vec<String>,
    pub template: ProjectTemplate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ParseOutcome<T> {
    Help,
    Parsed(T),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct NewCliArgs {
    name: String,
    template: ProjectTemplate,
    force: bool,
    json: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct InitCliArgs {
    dir: Option<PathBuf>,
    name: Option<String>,
    template: ProjectTemplate,
    force: bool,
    json: bool,
}

fn is_reserved_project_name(lower: &str) -> bool {
    matches!(
        lower,
        "std"
            | "core"
            | "alloc"
            | "gift"
            | "giftc"
            | "test"
            | "tests"
            | "src"
            | "target"
            | "con"
            | "prn"
            | "aux"
            | "nul"
            | "type"
            | "fn"
            | "port"
            | "unit"
            | "bind"
            | "always"
            | "keep"
            | "never"
            | "when"
            | "else"
            | "check"
            | "match"
            | "for"
            | "decide"
            | "true"
            | "false"
            | "in"
            | "by"
            | "within"
            | "round"
            | "break"
            | "continue"
    )
}

/// Validates a Gift project name against ASCII `[a-zA-Z_][a-zA-Z0-9_-]*` and
/// rejects path traversal (`..`, `/`, `\`) and reserved identifiers.
///
/// # Errors
/// Returns an `ERR_E_SCAFFOLD_INVALID_NAME` diagnostic when validation fails.
pub fn validate_project_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err(format!(
            "{ERR_E_SCAFFOLD_INVALID_NAME}: project name must not be empty"
        ));
    }
    if name.contains("..") || name.contains('/') || name.contains('\\') {
        return Err(format!(
            "{ERR_E_SCAFFOLD_INVALID_NAME}: project name `{name}` must not contain path separators or `..`"
        ));
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return Err(format!(
            "{ERR_E_SCAFFOLD_INVALID_NAME}: project name must not be empty"
        ));
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return Err(format!(
            "{ERR_E_SCAFFOLD_INVALID_NAME}: project name `{name}` must start with an ASCII letter or `_`"
        ));
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return Err(format!(
            "{ERR_E_SCAFFOLD_INVALID_NAME}: project name `{name}` may only contain ASCII letters, digits, `_`, or `-`"
        ));
    }
    let lower = name.to_ascii_lowercase();
    if is_reserved_project_name(&lower) {
        return Err(format!(
            "{ERR_E_SCAFFOLD_INVALID_NAME}: `{name}` is a reserved project or keyword name"
        ));
    }
    Ok(())
}

fn dir_is_non_empty(dir: &Path) -> Result<bool, String> {
    let mut entries = fs::read_dir(dir).map_err(|err| {
        format!(
            "{ERR_E_IO_PATH}: failed to inspect directory `{}`: {err}",
            dir.display()
        )
    })?;
    match entries.next() {
        Some(Ok(_)) => Ok(true),
        Some(Err(err)) => Err(format!(
            "{ERR_E_IO_PATH}: failed to read entry in `{}`: {err}",
            dir.display()
        )),
        None => Ok(false),
    }
}

fn write_scaffold_file(root: &Path, rel_path: &str, content: &str) -> Result<(), String> {
    let dest = root.join(rel_path);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            format!(
                "{ERR_E_IO_MKDIR}: failed to create directory `{}`: {err}",
                parent.display()
            )
        })?;
    }
    if let Ok(meta) = fs::symlink_metadata(&dest)
        && meta.file_type().is_symlink()
    {
        return Err(format!(
            "{ERR_E_IO_SYMLINK}: refusing to overwrite symlink `{}`",
            dest.display()
        ));
    }
    fs::write(&dest, content).map_err(|err| {
        format!(
            "{ERR_E_IO_WRITE}: failed to write `{}`: {err}",
            dest.display()
        )
    })
}

fn render_gift_toml(name: &str, template: ProjectTemplate) -> String {
    let entry = template.entry_rel();
    let header = format!(
        "[package]\n\
         name = \"{name}\"\n\
         version = \"0.1.0\"\n\
         edition = \"{DEFAULT_EDITION}\"\n\
         entry = \"{entry}\"\n\
         license = \"{DEFAULT_LICENSE}\"\n\n"
    );

    let limits = match template.build_target_kind() {
        BuildTargetKind::StdBin | BuildTargetKind::StdLib => format!(
            "[limits.core_m0]\n\
             max_step_fuel = {CAP_STEP_FUEL_HOST}\n\
             max_scratch_bytes = {CAP_STACK_64K}\n\
             max_call_depth = {CAP_CALL_DEPTH_HOST}\n\n\
             [limits.targets.server]\n\
             ptr_bytes = 8\n\
             thread_stack_bytes = {CAP_THREAD_STACK_SERVER}\n\n\
             [limits.codec]\n\
             zone_a_max_depth = 32\n\
             zone_c_max_depth = 256\n\
             max_payload_bytes = {CAP_PAYLOAD_16M}\n\
             max_collection_len = {CAP_STACK_64K}\n\n\
             [limits.runtime]\n\
             max_cps_recursion_depth = {CAP_CPS_DEPTH_HOST}\n\
             inbox_retention_secs = {CAP_RETENTION_INBOX_HOST}\n\
             broker_topic_retention_secs = {CAP_RETENTION_BROKER_HOST}\n\
             max_inflight_effects = {CAP_INFLIGHT_4K}\n"
        ),
        BuildTargetKind::NoStdEmbedded => format!(
            "[limits.core_m0]\n\
             max_step_stack_bytes = {CAP_STEP_STACK_EMBEDDED}\n\
             max_step_fuel = {CAP_STEP_FUEL_COMPACT}\n\
             max_scratch_bytes = {CAP_SCRATCH_2K}\n\
             max_call_depth = {CAP_CALL_DEPTH_EMBEDDED}\n\n\
             [limits.targets.embedded]\n\
             ptr_bytes = 4\n\
             thread_stack_bytes = {CAP_STACK_4K}\n\
             max_step_stack_bytes = {CAP_STEP_STACK_EMBEDDED}\n\
             max_heap_bytes = 0\n\n\
             [limits.codec]\n\
             zone_a_max_depth = 16\n\
             zone_c_max_depth = 32\n\
             max_payload_bytes = {CAP_STACK_4K}\n\
             max_collection_len = {CAP_COLLECTION_256}\n\n\
             [limits.runtime]\n\
             max_cps_recursion_depth = {CAP_CPS_DEPTH_COMPACT}\n\
             inbox_retention_secs = {CAP_RETENTION_INBOX_COMPACT}\n\
             broker_topic_retention_secs = {CAP_RETENTION_BROKER_COMPACT}\n\
             max_inflight_effects = {CAP_INFLIGHT_EMBEDDED}\n"
        ),
        BuildTargetKind::NoStdWasm => format!(
            "[limits.core_m0]\n\
             max_step_fuel = {CAP_STEP_FUEL_COMPACT}\n\
             max_scratch_bytes = {CAP_STACK_16K}\n\
             max_call_depth = {CAP_CALL_DEPTH_WASM}\n\n\
             [limits.targets.wasm32]\n\
             ptr_bytes = 4\n\
             thread_stack_bytes = {CAP_STACK_64K}\n\n\
             [limits.codec]\n\
             zone_a_max_depth = 16\n\
             zone_c_max_depth = 64\n\
             max_payload_bytes = {CAP_STACK_64K}\n\
             max_collection_len = {CAP_STACK_4K}\n\n\
             [limits.runtime]\n\
             max_cps_recursion_depth = {CAP_CPS_DEPTH_COMPACT}\n\
             inbox_retention_secs = {CAP_RETENTION_INBOX_COMPACT}\n\
             broker_topic_retention_secs = {CAP_RETENTION_BROKER_COMPACT}\n\
             max_inflight_effects = {CAP_INFLIGHT_WASM}\n"
        ),
    };

    format!("{header}{limits}")
}

fn render_gitignore() -> String {
    String::from(
        "# Gift build and verification artifacts\n\
         /target/\n\
         /.gift-cache/\n\
         *.gfc1.json\n",
    )
}

fn render_entry_source(name: &str, template: ProjectTemplate) -> (&'static str, String) {
    match template {
        ProjectTemplate::App => (
            FILE_SRC_MAIN,
            format!(
                "// Gift application `{name}` (P-1 canonical 22-keyword surface)\n\
                 \n\
                 type CounterError =\n\
                   | NegativeValue\n\
                 \n\
                 type Counter(\n\
                   value: Int,\n\
                 )\n\
                 \n\
                 fn new_counter(value: Int) -> Outcome<Counter, CounterError> {{\n\
                 check value >= 0 else .NegativeValue\n\
                   Ok(Counter(value: value))\n\
                 }}\n\
                 \n\
                 fn main() -> Int {{\n\
                 bind _start = new_counter(1)\n\
                   0\n\
                 }}\n"
            ),
        ),
        ProjectTemplate::Lib => (
            FILE_SRC_LIB,
            format!(
                "// Gift library `{name}` (P-1 canonical 22-keyword surface)\n\
                 \n\
                 type BalanceError =\n\
                   | NegativeCredit\n\
                 \n\
                 type Balance(\n\
                   cents: Int,\n\
                 )\n\
                 \n\
                 fn credit(account: Balance, delta: Int) -> Outcome<Balance, BalanceError> {{\n\
                 check delta >= 0 else .NegativeCredit\n\
                   Ok(Balance(cents: account.cents + delta))\n\
                 }}\n"
            ),
        ),
        ProjectTemplate::Service => (
            FILE_SRC_MAIN,
            format!(
                "// Gift service `{name}` (Zone A/B pure logic + Zone C port boundary)\n\
                 \n\
                 type ServiceError =\n\
                   | InvalidAmount\n\
                   | ClockUnavailable\n\
                 \n\
                 port ServiceClock {{\n\
                   fn now_ms() -> Outcome<Int, ServiceError> within 50ms\n\
                 }}\n\
                 \n\
                 fn handle_request(amount: Int) -> Outcome<Int, ServiceError> ! ServiceClock {{\n\
                 check amount > 0 else .InvalidAmount\n\
                   bind ts = ServiceClock.now_ms()?\n\
                   Ok(ts + amount)\n\
                 }}\n\
                 \n\
                 fn main() -> Int {{\n\
                   0\n\
                 }}\n"
            ),
        ),
        ProjectTemplate::Embedded => (
            FILE_SRC_LIB,
            format!(
                "// Gift embedded controller `{name}` (Zone A #![no_std] deterministic core)\n\
                 \n\
                 unit PwmUs\n\
                 \n\
                 type ActuatorError =\n\
                   | PulseOutOfRange\n\
                 \n\
                 type ActuatorState(\n\
                   pulse_us: Int,\n\
                 )\n\
                 \n\
                 fn clamp_pulse(cmd_us: Int) -> Outcome<ActuatorState, ActuatorError> {{\n\
                 check cmd_us >= 1000 && cmd_us <= 2000 else .PulseOutOfRange\n\
                   Ok(ActuatorState(pulse_us: cmd_us))\n\
                 }}\n"
            ),
        ),
        ProjectTemplate::Wasm => (
            FILE_SRC_LIB,
            format!(
                "// Gift Wasm validator `{name}` (Zone A #![no_std] deterministic client kernel)\n\
                 \n\
                 type ValidationError =\n\
                   | LengthOutOfBounds\n\
                 \n\
                 type InputPayload(\n\
                   length: Int,\n\
                 )\n\
                 \n\
                 fn validate_payload(len: Int) -> Outcome<InputPayload, ValidationError> {{\n\
                 check len >= 0 && len <= 1024 else .LengthOutOfBounds\n\
                   Ok(InputPayload(length: len))\n\
                 }}\n"
            ),
        ),
    }
}

fn render_basic_test(name: &str) -> String {
    format!(
        "// Basic P-1 test suite for `{name}`\n\
         \n\
         fn test_identity() -> Bool {{\n\
           bind expected = 1\n\
           expected == 1\n\
         }}\n"
    )
}

fn render_vscode_settings() -> String {
    String::from(
        "{\n\
         \"gift.lsp.path\": \"giftc\",\n\
         \"gift.lsp.args\": [\"lsp\"],\n\
         \"editor.formatOnSave\": true\n\
         }\n",
    )
}

fn render_vscode_launch(name: &str, entry_rel: &str) -> String {
    format!(
        "{{\n\
           \"version\": \"0.2.0\",\n\
           \"configurations\": [\n\
             {{\n\
               \"name\": \"Debug {name} (giftc DAP)\",\n\
               \"type\": \"gift\",\n\
               \"request\": \"launch\",\n\
               \"program\": \"${{workspaceFolder}}/{entry_rel}\",\n\
               \"adapterExecutable\": \"giftc\",\n\
               \"adapterArgs\": [\"debug\", \"--dap\"]\n\
             }}\n\
           ]\n\
         }}\n"
    )
}

/// Scaffolds a new deterministic Gift project in `target_dir` using `template`.
///
/// Fails closed if `name` is invalid, `target_dir` is a symlink or file, or
/// `target_dir` is a non-empty directory and `force` is `false`.
///
/// # Errors
/// Returns a structured `ERR_E_SCAFFOLD_*` or `ERR_E_IO_*` diagnostic string.
pub fn scaffold_project(
    target_dir: &Path,
    name: &str,
    template: ProjectTemplate,
    force: bool,
) -> Result<ScaffoldResult, String> {
    validate_project_name(name)?;

    if let Ok(meta) = fs::symlink_metadata(target_dir) {
        if meta.file_type().is_symlink() {
            return Err(format!(
                "{ERR_E_IO_SYMLINK}: target path `{}` must not be a symlink",
                target_dir.display()
            ));
        }
        if !meta.is_dir() {
            return Err(format!(
                "{ERR_E_IO_PATH}: target path `{}` already exists and is not a directory",
                target_dir.display()
            ));
        }
        if !force && dir_is_non_empty(target_dir)? {
            return Err(format!(
                "{ERR_E_SCAFFOLD_DIR_EXISTS}: target directory `{}` is not empty (pass `--force` to overwrite)",
                target_dir.display()
            ));
        }
    } else {
        fs::create_dir_all(target_dir).map_err(|err| {
            format!(
                "{ERR_E_IO_MKDIR}: failed to create project directory `{}`: {err}",
                target_dir.display()
            )
        })?;
    }

    let (entry_rel, entry_src) = render_entry_source(name, template);
    let mut files: BTreeMap<&'static str, String> = BTreeMap::new();
    files.insert(MANIFEST_GIFT_TOML, render_gift_toml(name, template));
    files.insert(FILE_GITIGNORE, render_gitignore());
    files.insert(entry_rel, entry_src);
    files.insert(FILE_BASIC_TEST, render_basic_test(name));
    files.insert(FILE_VSCODE_SETTINGS, render_vscode_settings());
    files.insert(FILE_VSCODE_LAUNCH, render_vscode_launch(name, entry_rel));

    let mut created_files = Vec::with_capacity(files.len());
    for (rel_path, content) in &files {
        write_scaffold_file(target_dir, rel_path, content)?;
        created_files.push((*rel_path).to_owned());
    }

    Ok(ScaffoldResult {
        project_dir: target_dir.to_path_buf(),
        created_files,
        template,
    })
}

fn parse_new_args(args: &[String]) -> Result<ParseOutcome<NewCliArgs>, String> {
    let mut name: Option<String> = None;
    let mut template = ProjectTemplate::App;
    let mut force = false;
    let mut json = false;

    let mut idx: usize = 0;
    while let Some(arg) = args.get(idx) {
        match arg.as_str() {
            "-h" | "--help" => return Ok(ParseOutcome::Help),
            "--force" => {
                force = true;
                idx += 1;
            }
            "--json" => {
                json = true;
                idx += 1;
            }
            "--template" | "-t" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err(format!(
                        "{ERR_E_CLI_USAGE}: `--template` requires a value\n{USAGE_NEW}"
                    ));
                };
                template = ProjectTemplate::parse(val)?;
                idx += 2;
            }
            other if other.starts_with('-') => {
                return Err(format!(
                    "{ERR_E_CLI_USAGE}: unknown option `{other}`\n{USAGE_NEW}"
                ));
            }
            positional => {
                if name.is_some() {
                    return Err(format!(
                        "{ERR_E_CLI_USAGE}: unexpected extra argument `{positional}`\n{USAGE_NEW}"
                    ));
                }
                name = Some(positional.to_owned());
                idx += 1;
            }
        }
    }

    let Some(project_name) = name else {
        return Err(format!(
            "{ERR_E_CLI_USAGE}: missing required `<name>` argument\n{USAGE_NEW}"
        ));
    };

    Ok(ParseOutcome::Parsed(NewCliArgs {
        name: project_name,
        template,
        force,
        json,
    }))
}

fn parse_init_args(args: &[String]) -> Result<ParseOutcome<InitCliArgs>, String> {
    let mut dir: Option<PathBuf> = None;
    let mut name: Option<String> = None;
    let mut template = ProjectTemplate::App;
    let mut force = false;
    let mut json = false;

    let mut idx: usize = 0;
    while let Some(arg) = args.get(idx) {
        match arg.as_str() {
            "-h" | "--help" => return Ok(ParseOutcome::Help),
            "--force" => {
                force = true;
                idx += 1;
            }
            "--json" => {
                json = true;
                idx += 1;
            }
            "--template" | "-t" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err(format!(
                        "{ERR_E_CLI_USAGE}: `--template` requires a value\n{USAGE_INIT}"
                    ));
                };
                template = ProjectTemplate::parse(val)?;
                idx += 2;
            }
            "--name" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err(format!(
                        "{ERR_E_CLI_USAGE}: `--name` requires a value\n{USAGE_INIT}"
                    ));
                };
                name = Some(val.clone());
                idx += 2;
            }
            other if other.starts_with('-') => {
                return Err(format!(
                    "{ERR_E_CLI_USAGE}: unknown option `{other}`\n{USAGE_INIT}"
                ));
            }
            positional => {
                if dir.is_some() {
                    return Err(format!(
                        "{ERR_E_CLI_USAGE}: unexpected extra argument `{positional}`\n{USAGE_INIT}"
                    ));
                }
                dir = Some(PathBuf::from(positional));
                idx += 1;
            }
        }
    }

    Ok(ParseOutcome::Parsed(InitCliArgs {
        dir,
        name,
        template,
        force,
        json,
    }))
}

fn emit_json_success(command: &str, result: &ScaffoldResult) -> ExitCode {
    let envelope = GiftCliJsonEnvelope::ok_json(command, result);
    match envelope.to_pretty_json() {
        Ok(rendered) => {
            if writeln!(io::stdout(), "{rendered}").is_err() {
                return GiftExitCode::UsageOrIo.to_exit_code();
            }
            GiftExitCode::Ok.to_exit_code()
        }
        Err(err) => {
            let _ = writeln!(io::stderr(), "{ERR_E_CLI_JSON}: {err}");
            GiftExitCode::UsageOrIo.to_exit_code()
        }
    }
}

fn emit_error(command: &str, json: bool, exit_code: GiftExitCode, message: &str) -> ExitCode {
    let code = message
        .split_once(':')
        .map_or(ERR_E_CLI_USAGE, |(prefix, _)| prefix.trim());
    if json {
        let diag = CliDiagnosticEntry::new(code, "error", message.to_owned());
        let envelope = GiftCliJsonEnvelope::err_json(command, serde_json::Value::Null, vec![diag]);
        if let Ok(rendered) = envelope.to_pretty_json() {
            let _ = writeln!(io::stdout(), "{rendered}");
        } else {
            let _ = writeln!(io::stderr(), "{message}");
        }
    } else {
        let _ = writeln!(io::stderr(), "{message}");
    }
    exit_code.to_exit_code()
}

/// CLI handler for `giftc new <name> [--template <t>] [--force] [--json]`.
pub fn cmd_new(args: &[String]) -> ExitCode {
    let parsed = match parse_new_args(args) {
        Ok(ParseOutcome::Help) => {
            let _ = writeln!(io::stdout(), "{USAGE_NEW}");
            return GiftExitCode::Ok.to_exit_code();
        }
        Ok(ParseOutcome::Parsed(cfg)) => cfg,
        Err(err) => {
            let wants_json = args.iter().any(|a| a == "--json");
            return emit_error("new", wants_json, GiftExitCode::UsageOrIo, &err);
        }
    };

    let cwd = match env::current_dir() {
        Ok(dir) => dir,
        Err(err) => {
            return emit_error(
                "new",
                parsed.json,
                GiftExitCode::UsageOrIo,
                &format!("{ERR_E_SCAFFOLD_CWD}: failed to determine current directory: {err}"),
            );
        }
    };
    let target_dir = cwd.join(&parsed.name);

    match scaffold_project(&target_dir, &parsed.name, parsed.template, parsed.force) {
        Ok(result) => {
            if parsed.json {
                emit_json_success("new", &result)
            } else {
                let _ = writeln!(
                    io::stdout(),
                    "Created Gift `{}` project `{}` at {} ({} files)",
                    result.template.as_str(),
                    parsed.name,
                    result.project_dir.display(),
                    result.created_files.len()
                );
                GiftExitCode::Ok.to_exit_code()
            }
        }
        Err(err) => emit_error("new", parsed.json, GiftExitCode::Failure, &err),
    }
}

/// CLI handler for `giftc init [dir] [--name <name>] [--template <t>] [--force] [--json]`.
pub fn cmd_init(args: &[String]) -> ExitCode {
    let parsed = match parse_init_args(args) {
        Ok(ParseOutcome::Help) => {
            let _ = writeln!(io::stdout(), "{USAGE_INIT}");
            return GiftExitCode::Ok.to_exit_code();
        }
        Ok(ParseOutcome::Parsed(cfg)) => cfg,
        Err(err) => {
            let wants_json = args.iter().any(|a| a == "--json");
            return emit_error("init", wants_json, GiftExitCode::UsageOrIo, &err);
        }
    };

    let target_dir = match parsed.dir {
        Some(dir) => dir,
        None => match env::current_dir() {
            Ok(dir) => dir,
            Err(err) => {
                return emit_error(
                    "init",
                    parsed.json,
                    GiftExitCode::UsageOrIo,
                    &format!("{ERR_E_SCAFFOLD_CWD}: failed to determine current directory: {err}"),
                );
            }
        },
    };

    let derived_name = match parsed.name {
        Some(explicit) => explicit,
        None => match target_dir.file_name().and_then(|n| n.to_str()) {
            Some(base) => base.to_owned(),
            None => {
                return emit_error(
                    "init",
                    parsed.json,
                    GiftExitCode::UsageOrIo,
                    &format!(
                        "{ERR_E_SCAFFOLD_INVALID_NAME}: cannot derive project name from `{}`; pass `--name <name>`",
                        target_dir.display()
                    ),
                );
            }
        },
    };

    match scaffold_project(&target_dir, &derived_name, parsed.template, parsed.force) {
        Ok(result) => {
            if parsed.json {
                emit_json_success("init", &result)
            } else {
                let _ = writeln!(
                    io::stdout(),
                    "Initialized Gift `{}` project `{}` at {} ({} files)",
                    result.template.as_str(),
                    derived_name,
                    result.project_dir.display(),
                    result.created_files.len()
                );
                GiftExitCode::Ok.to_exit_code()
            }
        }
        Err(err) => emit_error("init", parsed.json, GiftExitCode::Failure, &err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_v1_frontend::canonical_ir::P1CanonicalFrontend;

    fn unique_temp_dir(label: &str) -> PathBuf {
        let pid = std::process::id();
        env::temp_dir().join(format!("gift_scaffold_test_{label}_{pid}"))
    }

    #[test]
    fn all_five_templates_generate_valid_p1_sources_and_vscode_configs() {
        let frontend = P1CanonicalFrontend::new();
        let templates = [
            (ProjectTemplate::App, FILE_SRC_MAIN, BuildTargetKind::StdBin),
            (ProjectTemplate::Lib, FILE_SRC_LIB, BuildTargetKind::StdLib),
            (
                ProjectTemplate::Service,
                FILE_SRC_MAIN,
                BuildTargetKind::StdBin,
            ),
            (
                ProjectTemplate::Embedded,
                FILE_SRC_LIB,
                BuildTargetKind::NoStdEmbedded,
            ),
            (
                ProjectTemplate::Wasm,
                FILE_SRC_LIB,
                BuildTargetKind::NoStdWasm,
            ),
        ];

        for (template, expected_entry, expected_target) in templates {
            let label = template.as_str();
            let dir = unique_temp_dir(label);
            let _ = fs::remove_dir_all(&dir);

            assert_eq!(template.build_target_kind(), expected_target);
            let project_name = format!("demo_{label}");
            let result = scaffold_project(&dir, &project_name, template, false)
                .expect("scaffold_project must succeed on fresh dir");
            assert_eq!(result.template, template);
            assert!(
                result
                    .created_files
                    .contains(&MANIFEST_GIFT_TOML.to_owned())
            );
            assert!(result.created_files.contains(&FILE_GITIGNORE.to_owned()));
            assert!(result.created_files.contains(&expected_entry.to_owned()));
            assert!(result.created_files.contains(&FILE_BASIC_TEST.to_owned()));
            assert!(
                result
                    .created_files
                    .contains(&FILE_VSCODE_SETTINGS.to_owned())
            );
            assert!(
                result
                    .created_files
                    .contains(&FILE_VSCODE_LAUNCH.to_owned())
            );

            // Verify generated gift.toml parses cleanly and obeys all Class-1 laws.
            let toml_src =
                fs::read_to_string(dir.join(MANIFEST_GIFT_TOML)).expect("read generated gift.toml");
            let manifest = gift_v1_frontend::workspace_manifest::parse_gift_toml(&toml_src)
                .expect("generated gift.toml must parse cleanly");
            manifest
                .limits
                .validate_class1_laws()
                .expect("generated gift.toml must satisfy Class-1 laws");

            // Verify generated entry and test `.gift` files parse and check cleanly under P-1.
            for rel in [expected_entry, FILE_BASIC_TEST] {
                let src = fs::read_to_string(dir.join(rel)).expect("read generated .gift");
                assert!(
                    !src.contains(".Err("),
                    "template `{label}` file `{rel}` must not emit deprecated `.Err(`"
                );
                let cst = frontend.parse_p1_cst(&src).expect("valid P-1 CST");
                assert!(
                    cst.diagnostics.is_empty(),
                    "template `{label}` file `{rel}` had parse diagnostics: {:?}",
                    cst.diagnostics
                );
                frontend
                    .check_p1_end_to_end(&project_name, &src)
                    .unwrap_or_else(|diags| {
                        panic!(
                            "template `{label}` file `{rel}` failed P-1 end-to-end check: {}",
                            diags.join("\n")
                        )
                    });
            }

            let settings =
                fs::read_to_string(dir.join(FILE_VSCODE_SETTINGS)).expect("read settings.json");
            assert!(settings.contains("\"giftc\""));
            assert!(settings.contains("\"lsp\""));

            let launch =
                fs::read_to_string(dir.join(FILE_VSCODE_LAUNCH)).expect("read launch.json");
            assert!(launch.contains("\"giftc\""));
            assert!(launch.contains("\"--dap\""));

            let _ = fs::remove_dir_all(&dir);
        }

        // Verify `giftc init` initializes an existing empty directory with valid gift.toml and P-1 source.
        let init_dir = unique_temp_dir("init_embedded");
        let _ = fs::remove_dir_all(&init_dir);
        fs::create_dir_all(&init_dir).expect("create init temp dir");
        assert_eq!(
            cmd_init(&[
                init_dir.display().to_string(),
                "--name".to_owned(),
                "init_sensor".to_owned(),
                "--template".to_owned(),
                "embedded".to_owned(),
                "--json".to_owned(),
            ]),
            ExitCode::SUCCESS
        );
        let init_toml =
            fs::read_to_string(init_dir.join(MANIFEST_GIFT_TOML)).expect("read init gift.toml");
        let init_manifest = gift_v1_frontend::workspace_manifest::parse_gift_toml(&init_toml)
            .expect("init gift.toml must parse");
        init_manifest
            .limits
            .validate_class1_laws()
            .expect("init gift.toml must satisfy Class-1 laws");
        assert!(init_dir.join(FILE_SRC_LIB).is_file());
        let _ = fs::remove_dir_all(&init_dir);
    }

    #[test]
    fn rejects_invalid_project_names_and_non_empty_dirs_without_force() {
        for bad in [
            "",
            "123bad",
            "../escape",
            "a/b",
            "a\\b",
            "fn",
            "std",
            "gift",
        ] {
            let err = validate_project_name(bad).expect_err("invalid name must fail closed");
            assert!(
                err.starts_with(ERR_E_SCAFFOLD_INVALID_NAME),
                "unexpected error for `{bad}`: {err}"
            );
        }

        let dir = unique_temp_dir("non_empty");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        fs::write(dir.join("existing.txt"), "keep").expect("seed existing file");

        let err = scaffold_project(&dir, "valid_app", ProjectTemplate::App, false)
            .expect_err("non-empty dir without --force must fail closed");
        assert!(
            err.starts_with(ERR_E_SCAFFOLD_DIR_EXISTS),
            "unexpected error: {err}"
        );

        let forced = scaffold_project(&dir, "valid_app", ProjectTemplate::App, true)
            .expect("--force must succeed on non-empty dir");
        assert_eq!(forced.template, ProjectTemplate::App);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cli_help_and_usage_errors_return_canonical_exit_codes() {
        assert_eq!(cmd_new(&["--help".to_owned()]), ExitCode::SUCCESS);
        assert_eq!(cmd_init(&["-h".to_owned()]), ExitCode::SUCCESS);
        assert_eq!(
            cmd_new(&["--unknown-flag".to_owned()]),
            GiftExitCode::UsageOrIo.to_exit_code()
        );
        assert_eq!(
            cmd_init(&["--template".to_owned(), "invalid_tpl".to_owned()]),
            GiftExitCode::UsageOrIo.to_exit_code()
        );
    }
}
