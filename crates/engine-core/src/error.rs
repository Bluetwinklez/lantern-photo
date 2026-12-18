// Modified from upstream by Bluetwinklez (renamed for Lantern); see NOTICE.
use super::LayerId;
use crate::command_hints;

/// A stable identifier for an engine failure, independent of its wording and arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ErrorCode(&'static str);

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        self.0
    }
}

/// A diagnostic whose English template and named arguments are available separately to the UI.
#[derive(Clone, Debug, PartialEq)]
pub struct ErrorMessage {
    code: ErrorCode,
    template: &'static str,
    params: Vec<(&'static str, String)>,
}

impl ErrorMessage {
    pub fn template(&self) -> &'static str {
        self.template
    }

    pub fn params(&self) -> &[(&'static str, String)] {
        &self.params
    }

    /// Expands a translated template in one pass. Braces in an argument are literal text.
    pub fn render(&self, template: &str) -> String {
        if self.params.is_empty() {
            return template.to_owned();
        }
        let mut rendered = String::with_capacity(template.len());
        let mut rest = template;
        while let Some((before, tail)) = rest.split_once('{') {
            rendered.push_str(before);
            let Some((key, after)) = tail.split_once('}') else {
                rendered.push('{');
                rest = tail;
                break;
            };
            if let Some((_, value)) = self.params.iter().find(|(name, _)| *name == key) {
                rendered.push_str(value);
            } else {
                rendered.push('{');
                rendered.push_str(key);
                rendered.push('}');
            }
            rest = after;
        }
        rendered.push_str(rest);
        rendered
    }
}

impl std::fmt::Display for ErrorMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.params.is_empty() {
            f.write_str(self.template)
        } else {
            f.write_str(&self.render(self.template))
        }
    }
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum EngineError {
    /// Displays with the nearest registered ids, if any ([`command_hints`], #3674).
    #[error("unknown command `{id}`{hint}", id = .0, hint = command_hints::unknown_command_hint(.0))]
    UnknownCommand(String),
    /// A session ran a command before the process installed any command tables.
    #[error(
        "no commands are installed in this process: call `install()` of the engine crate in use, or create the session with `lantern_photo_engine::Session::new()` or a crate's `session()`, which install them"
    )]
    NotInstalled,
    /// An install named other command tables than the one already in place; table `at` differs.
    #[error("different command tables are already installed: table {at} is `{installed}`, not `{requested}`")]
    InstallConflict { at: usize, installed: String, requested: String },
    #[error("command `{0}` is not available right now: {1}")]
    Disabled(String, String),
    #[error("invalid parameters for `{cmd}`: {msg}")]
    BadParams { cmd: String, msg: String },
    #[error("invalid parameters for `file.export.quickExport`: Quick Export does not support .{extension}. Use Export As.")]
    QuickExportFormat { extension: String },
    #[error("no active document")]
    NoDocument,
    #[error("no such layer {0:?}")]
    NoLayer(LayerId),
    /// [`Self::NoLayer`] as a command reports it: with the layers the document does have, as
    /// ids are not positions (#5058).
    #[error("no such layer {}; {known}", id.0)]
    UnknownLayer { id: LayerId, known: String },
    /// Opening a PSD/PSB file requires explicit high-memory confirmation.
    #[error("opening “{name}” requires explicit memory approval: {required} bytes required (soft limit {soft_limit}, hard limit {hard_limit})")]
    PsdApprovalRequired { name: String, required: u64, soft_limit: u64, hard_limit: u64, available_ram: Option<u64> },
    /// The file's estimated memory cannot be admitted within the hard ceiling, which no approval
    /// can raise. The requirement may equal the ceiling when the estimate saturated.
    ///
    /// `free_memory` is the free memory measured when it set the limit, if it did.
    #[error(
        "cannot open “{name}”: its estimated memory requirement of {required_text} ({required} bytes) cannot be admitted within the {limit_text} ({limit} byte) hard limit{scope}{scratch}{advice}",
        required_text = bytes_text(.required), limit_text = bytes_text(.limit), scope = build_limit_scope(build_memory_limit()),
        scratch = unmeasured_scratch_hint(scratch_room_unmeasured()), advice = lantern_photo_io::memory::low_memory_advice(.free_memory)
    )]
    PsdHardBudget { name: String, required: u64, limit: u64, free_memory: Option<u64> },
    /// The file behind an opened handle is not the one whose memory estimate was approved.
    /// The document is discarded and is not opened.
    #[error("“{name}” changed since it was checked; open it again to approve the new file")]
    SourceChanged { name: String },
    #[error("{0}")]
    Reported(ErrorMessage),
    #[error("{0}")]
    Other(String),
    /// A batch or droplet stopped at its nesting or shared playback-step limit. A batch whose
    /// step hits one fails that input instead of saving it unprocessed.
    #[error("{0}")]
    BatchLimit(String),
    /// A background job was cancelled (see [`jobs`]); nothing changed.
    #[error("cancelled")]
    Cancelled,
}

/// Where this build's hard memory limit comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BuildMemoryLimit {
    /// Measured from the computer's memory (64-bit desktop).
    Measured,
    /// The 32-bit desktop build: its cap, or the computer's memory if lower.
    Desktop32Bit,
    /// Fixed by the browser build.
    FixedWeb,
}

/// This build's memory-limit source, from its target.
fn build_memory_limit() -> BuildMemoryLimit {
    memory_limit_for(cfg!(target_arch = "wasm32"), cfg!(target_pointer_width = "32"))
}

/// The limit source for a target. The wasm32 check comes first: wasm32 is also 32-bit.
fn memory_limit_for(is_wasm32: bool, is_32_bit: bool) -> BuildMemoryLimit {
    if is_wasm32 {
        BuildMemoryLimit::FixedWeb
    } else if is_32_bit {
        BuildMemoryLimit::Desktop32Bit
    } else {
        BuildMemoryLimit::Measured
    }
}

/// The text after "hard limit": where the limit comes from and, where another build could open
/// the file, where to get it. Its sentences stand apart so the action isn't lost in the cause.
fn build_limit_scope(limit: BuildMemoryLimit) -> String {
    let releases = crate::build_info::RELEASES;
    match limit {
        BuildMemoryLimit::Measured => " on this machine".to_owned(),
        BuildMemoryLimit::Desktop32Bit => format!(
            " on this machine. This 32-bit build of Lantern Photo can use at most 2 GiB of memory for a file, or less if the computer has less memory free. The 64-bit build may be able to open it: download it from {releases}"
        ),
        BuildMemoryLimit::FixedWeb => format!(" of the browser version of Lantern Photo. To open it, download the desktop app from {releases}"),
    }
}

/// The current scratch configuration, not the admission-time cause of a refusal.
fn scratch_room_unmeasured() -> bool {
    let stats = lantern_photo_raster::spill::stats();
    stats.free_space_unmeasured && stats.size_cap_bytes.is_none()
}

/// Configuration guidance only: the refusal can instead be bound by a caller or build limit,
/// or by memory that cannot spill. Current scratch stats cannot identify that cause.
fn unmeasured_scratch_hint(unmeasured: bool) -> &'static str {
    if unmeasured {
        ". Current scratch configuration: free space can't be measured and no Scratch Size Limit is set. To configure scratch capacity, set a Scratch Size Limit in Preferences > Scratch Disks, or use a disk whose free space can be measured. Scratch capacity cannot override caller or build limits, or replace memory that cannot spill to disk"
    } else {
        ""
    }
}

/// A size for people, next to the exact byte count: "21.5 GiB", "900 MiB", "17 B".
fn bytes_text(bytes: &u64) -> String {
    const GIB: u64 = 1 << 30;
    const MIB: u64 = 1 << 20;
    if *bytes >= GIB {
        format!("{:.1} GiB", *bytes as f64 / GIB as f64)
    } else if *bytes >= MIB {
        format!("{} MiB", bytes / MIB)
    } else {
        format!("{bytes} B")
    }
}

pub type Result<T> = std::result::Result<T, EngineError>;

impl EngineError {
    /// Creates a diagnostic with no arguments. Keep `code` stable when editing its English text.
    pub fn message(code: &'static str, template: &'static str) -> Self {
        Self::message_with(code, template, [])
    }

    /// Creates a diagnostic with named substitution arguments.
    pub fn message_with<const N: usize>(code: &'static str, template: &'static str, params: [(&'static str, String); N]) -> Self {
        Self::Reported(ErrorMessage { code: ErrorCode(code), template, params: Vec::from(params) })
    }

    pub fn code(&self) -> ErrorCode {
        ErrorCode(match self {
            Self::UnknownCommand(_) => "error.unknown_command",
            Self::NotInstalled => "error.not_installed",
            Self::InstallConflict { .. } => "error.install_conflict",
            Self::Disabled(..) => "error.command_disabled",
            Self::BadParams { .. } => "error.bad_params",
            Self::QuickExportFormat { .. } => "error.quick_export_format",
            Self::NoDocument => "error.no_document",
            Self::NoLayer(_) => "error.no_layer_id",
            Self::UnknownLayer { .. } => "error.unknown_layer",
            Self::PsdApprovalRequired { .. } => "error.open_memory_approval",
            Self::PsdHardBudget { .. } => "error.open_memory_limit",
            Self::SourceChanged { .. } => "error.open_source_changed",
            Self::Reported(message) => return message.code,
            Self::Other(_) => "error.other",
            Self::BatchLimit(_) => "error.batch_limit",
            Self::Cancelled => "error.cancelled",
        })
    }

    /// Whether an approval-required error also carries the unknown-capacity warning: capacity was
    /// unknown when the estimate was made and the estimate is above the warning threshold. A
    /// fresh measurement or a known capacity never sets it, and no number is invented for a
    /// capacity that could not be measured.
    pub fn uncertain_capacity_warning(&self) -> bool {
        match self {
            Self::PsdApprovalRequired { required, available_ram, .. } => lantern_photo_io::memory::uncertain_capacity_warning(*required, *available_ram),
            _ => false,
        }
    }
}

/// Maps an io open/import failure to the engine's typed errors, preserving the memory fields the
/// UI, control channel and agents need to answer or explain it.
pub fn io_open_error(name: &str, error: lantern_photo_io::IoError) -> EngineError {
    use lantern_photo_io::IoError;
    match error {
        IoError::PsdApprovalRequired { required, soft_limit, hard_limit, available_ram } => {
            EngineError::PsdApprovalRequired { name: name.to_string(), required, soft_limit, hard_limit, available_ram }
        }
        IoError::PsdImportBudget { required, limit, free_memory } => EngineError::PsdHardBudget { name: name.to_string(), required, limit, free_memory },
        IoError::SourceChanged => EngineError::SourceChanged { name: name.to_string() },
        error => EngineError::Other(format!("{name}: {error}")),
    }
}

/// [`io_open_error`] for Open As: `name` is the real file name and `as_ext` the format asked for,
/// so a file that cannot be read as it says so instead of naming a made-up `<stem>.<as>` file.
pub(crate) fn io_open_as_error(name: &str, as_ext: &str, error: lantern_photo_io::IoError) -> EngineError {
    match io_open_error(name, error) {
        EngineError::Other(message) => open_as_failure(name, as_ext, message.strip_prefix(&format!("{name}: ")).unwrap_or(&message)),
        other => other,
    }
}

/// The Open As wording for a failure: `"<name>" could not be opened as <FORMAT>: <detail>`.
pub(crate) fn open_as_failure(name: &str, as_ext: &str, detail: &str) -> EngineError {
    let format = as_ext.trim_start_matches('.').to_ascii_uppercase();
    EngineError::message_with(
        "error.open_as_format",
        "\"{name}\" could not be opened as {format}: {detail}",
        [("name", name.to_owned()), ("format", format), ("detail", detail.to_owned())],
    )
}

impl From<lantern_photo_raster::AllocationError> for EngineError {
    fn from(error: lantern_photo_raster::AllocationError) -> Self {
        Self::message_with(
            "error.allocation",
            "not enough memory for this operation ({detail}); the document was not changed",
            [("detail", error.to_string())],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_arguments_are_named_and_inserted_once() {
        let error = EngineError::message_with(
            "error.test.input",
            "{name}: {detail}",
            [("name", "sample {detail}".into()), ("detail", "reason {name}".into())],
        );
        assert_eq!(error.code().as_str(), "error.test.input");
        assert_eq!(error.to_string(), "sample {detail}: reason {name}");
        let EngineError::Reported(message) = error else { panic!("expected a diagnostic") };
        assert_eq!(message.params()[0], ("name", "sample {detail}".to_string()));
        assert_eq!(message.render("{detail} ({name})"), "reason {name} (sample {detail})");
    }

    fn hard(free_memory: Option<u64>) -> EngineError {
        EngineError::PsdHardBudget { name: "big.psd".into(), required: 9000, limit: 4000, free_memory }
    }

    #[test]
    fn hard_budget_message_tells_the_user_to_free_memory_when_it_was_measured() {
        let message = hard(Some(900 << 20)).to_string();
        assert!(message.ends_with("Close other apps and try again"), "{message}");
        assert!(message.contains("900 MiB"), "{message}");

        let message = hard(Some(0)).to_string();
        assert!(message.contains("measured no free memory"), "{message}");

        let message = hard(None).to_string();
        assert!(message.contains(&build_limit_scope(build_memory_limit())), "{message}");
        assert!(!message.contains("Close other apps"), "{message}");
    }

    #[test]
    fn io_open_error_carries_the_free_memory_through() {
        for free_memory in [None, Some(0), Some(3 << 30)] {
            let error = lantern_photo_io::IoError::PsdImportBudget { required: 9000, limit: 4000, free_memory };
            match io_open_error("big.psd", error) {
                EngineError::PsdHardBudget { required: 9000, limit: 4000, free_memory: carried, .. } => assert_eq!(carried, free_memory),
                other => panic!("expected the typed hard refusal, got {other:?}"),
            }
        }
    }

    #[test]
    fn hard_budget_scope_text_per_build() {
        assert_eq!(build_limit_scope(BuildMemoryLimit::Measured), " on this machine");
        let releases = crate::build_info::RELEASES;
        assert_eq!(
            build_limit_scope(BuildMemoryLimit::Desktop32Bit),
            format!(
                " on this machine. This 32-bit build of Lantern Photo can use at most 2 GiB of memory for a file, or less if the computer has less memory free. The 64-bit build may be able to open it: download it from {releases}"
            )
        );
        assert_eq!(
            build_limit_scope(BuildMemoryLimit::FixedWeb),
            format!(" of the browser version of Lantern Photo. To open it, download the desktop app from {releases}")
        );
    }

    #[test]
    fn unmeasured_scratch_hint_only_when_unmeasured() {
        assert_eq!(unmeasured_scratch_hint(false), "");
        let hint = unmeasured_scratch_hint(true);
        assert!(hint.starts_with(". Current scratch configuration:"), "{hint}");
        assert!(hint.contains("Scratch Size Limit in Preferences > Scratch Disks") && hint.contains("disk whose free space can be measured"), "{hint}");
    }

    #[test]
    fn scratch_configuration_hint_does_not_promise_to_raise_a_binding_limit() {
        let hint = unmeasured_scratch_hint(true);
        // A caller-bound refusal can carry the same live scratch state as a capacity refusal.
        // The note must describe that state without attributing this file's refusal to it.
        assert!(hint.contains("cannot override caller or build limits"), "{hint}");
        assert!(hint.contains("memory that cannot spill to disk"), "{hint}");
        assert!(!hint.contains("for this file") && !hint.contains("so it adds no room"), "{hint}");
    }

    #[test]
    fn hard_budget_message_names_file_numbers_and_scope() {
        let text = EngineError::PsdHardBudget { name: "big.psd".into(), required: 23_049_071_616, limit: 2_147_483_648, free_memory: None }.to_string();
        for part in ["big.psd", "21.5 GiB", "23049071616 bytes", "2.0 GiB", "2147483648 byte", "hard limit"] {
            assert!(text.contains(part), "{text}");
        }
        assert!(text.contains(&build_limit_scope(build_memory_limit())), "{text}");
    }

    #[test]
    fn bytes_text_picks_a_readable_unit() {
        assert_eq!(bytes_text(&17), "17 B");
        assert_eq!(bytes_text(&(900 << 20)), "900 MiB");
        assert_eq!(bytes_text(&(2 << 30)), "2.0 GiB");
        assert_eq!(bytes_text(&23_049_071_616), "21.5 GiB");
        assert!(bytes_text(&u64::MAX).ends_with(" GiB"));
    }

    #[test]
    fn memory_limit_follows_the_target() {
        assert_eq!(memory_limit_for(true, true), BuildMemoryLimit::FixedWeb);
        assert_eq!(memory_limit_for(true, false), BuildMemoryLimit::FixedWeb);
        assert_eq!(memory_limit_for(false, true), BuildMemoryLimit::Desktop32Bit);
        assert_eq!(memory_limit_for(false, false), BuildMemoryLimit::Measured);
    }

    #[test]
    fn two_gib_in_the_text_matches_the_cap() {
        assert_eq!(lantern_photo_io::memory::NATIVE_32BIT_PEAK_CAP, 2 << 30);
    }
}
