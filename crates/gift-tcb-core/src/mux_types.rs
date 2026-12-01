/// Bounded multiplexer channel identifier (`0..=15`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct MuxChannelId(u8);

impl MuxChannelId {
    pub const MAX: u8 = 15;

    #[must_use]
    pub const fn new(raw: u8) -> Option<Self> {
        if raw <= Self::MAX {
            Some(Self(raw))
        } else {
            None
        }
    }

    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

/// Layer 0 multiplexer frame discriminator.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum MuxFrameKind {
    Control = 0,
    Data = 1,
    Receipt = 2,
    Heartbeat = 3,
}

impl MuxFrameKind {
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Control),
            1 => Some(Self::Data),
            2 => Some(Self::Receipt),
            3 => Some(Self::Heartbeat),
            _ => None,
        }
    }
}

/// Fixed metadata header for a Layer 0 multiplexed frame.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct MuxHeader {
    pub channel: MuxChannelId,
    pub kind: MuxFrameKind,
    pub seq: u64,
    pub payload_len: u32,
}
