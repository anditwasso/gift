//! @spec(docs/architecture/ARCHITECTURE_STANDARD.md#14)
//! Canonical Single Source of Truth (SSOT) for Gift wire-format magic tags,
//! manifest filenames, and standard protocol byte limits.

pub const WIRE_MAGIC_GFC1: &str = "GFC1";
pub const WIRE_MAGIC_GFI1: &str = "GFI1";
pub const WIRE_MAGIC_GSP2: &str = "GSP2";
pub const WIRE_MAGIC_GFTSPAN1: &str = "GFTSPAN1";
pub const WIRE_MAGIC_GFTSPAN2: &str = "GFTSPAN2";
pub const WIRE_MAGIC_GFTREC01: &str = "GFTREC01";
pub const WIRE_MAGIC_GFTPC001: &str = "GFTPC001";
pub const WIRE_MAGIC_GFCBOR1: &str = "GFCBOR1";
pub const WIRE_MAGIC_GFVM1: &str = "GFVM1";

pub const MANIFEST_GIFT_TOML: &str = "gift.toml";
pub const MANIFEST_GIFT_LOCK: &str = "gift.lock";
pub const MANIFEST_CARGO_TOML: &str = "Cargo.toml";
pub const MANIFEST_LIMITS_TOML: &str = "limits.toml";

pub const BUF_CAP_2K: usize = 2_048;
pub const BUF_CAP_4K: usize = 4_096;
pub const BUF_CAP_16K: usize = 16_384;
pub const BUF_CAP_64K: usize = 65_536;
