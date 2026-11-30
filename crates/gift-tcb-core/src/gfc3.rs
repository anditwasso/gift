pub const GFC3_HEADER_LEN: usize = 48;
pub const GFC3_MAGIC: [u8; 8] = *b"GFC3RAW\0";
pub const GFC3_VERSION: u16 = 1;
pub const GFC3_ALLOWED_FLAGS_MASK: u16 = 0x0001;
pub const GFC3_MAX_PAYLOAD_LEN: u32 = 67_108_864;
pub const PREFIX_VARINT4_MAX: u32 = (1u32 << 28) - 1;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Gfc3Error {
    TruncatedHeader,
    InvalidMagic,
    UnsupportedVersion(u16),
    ReservedFlagsSet(u16),
    PayloadTooLarge(u32),
    TruncatedVarint,
    InvalidVarintTag,
    OverlongVarint,
    VarintOverflow,
}

/// `GFC3-v1 Raw` 48-byte little-endian container header.
/// Layout: `magic[8] | version: u16 | flags: u16 | payload_len: u32 | payload_sha256[32]`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Gfc3Header {
    pub version: u16,
    pub flags: u16,
    pub payload_len: u32,
    pub payload_sha256: [u8; 32],
}

impl Gfc3Header {
    pub fn parse(input: &[u8]) -> Result<Self, Gfc3Error> {
        if input.len() < GFC3_HEADER_LEN { return Err(Gfc3Error::TruncatedHeader); }
        if input[0..8] != GFC3_MAGIC { return Err(Gfc3Error::InvalidMagic); }
        let version = u16::from_le_bytes([input[8], input[9]]);
        if version != GFC3_VERSION { return Err(Gfc3Error::UnsupportedVersion(version)); }
        let flags = u16::from_le_bytes([input[10], input[11]]);
        if flags & !GFC3_ALLOWED_FLAGS_MASK != 0 { return Err(Gfc3Error::ReservedFlagsSet(flags)); }
        let payload_len = u32::from_le_bytes([input[12], input[13], input[14], input[15]]);
        if payload_len > GFC3_MAX_PAYLOAD_LEN { return Err(Gfc3Error::PayloadTooLarge(payload_len)); }
        let mut payload_sha256 = [0u8; 32];
        payload_sha256.copy_from_slice(&input[16..48]);
        Ok(Self { version, flags, payload_len, payload_sha256 })
    }

    #[must_use]
    pub const fn quota(&self) -> u64 {
        16u64 * (GFC3_HEADER_LEN as u64 + self.payload_len as u64)
    }

    #[must_use]
    pub fn to_bytes(&self) -> [u8; GFC3_HEADER_LEN] {
        let mut out = [0u8; GFC3_HEADER_LEN];
        out[0..8].copy_from_slice(&GFC3_MAGIC);
        out[8..10].copy_from_slice(&self.version.to_le_bytes());
        out[10..12].copy_from_slice(&self.flags.to_le_bytes());
        out[12..16].copy_from_slice(&self.payload_len.to_le_bytes());
        out[16..48].copy_from_slice(&self.payload_sha256);
        out
    }
}

/// Canonical `PrefixVarint-4` decoder returning `(value, bytes_consumed)`.
/// Rejects low 4 bits all zero (`b0 & 0x0F == 0`) and any overlong encoding.
pub fn decode_prefix_varint4(input: &[u8]) -> Result<(u32, usize), Gfc3Error> {
    let b0 = *input.first().ok_or(Gfc3Error::TruncatedVarint)?;
    if b0 & 0x0F == 0 { return Err(Gfc3Error::InvalidVarintTag); }
    let width = (b0.trailing_zeros() as usize) + 1;
    if input.len() < width { return Err(Gfc3Error::TruncatedVarint); }
    let (val, min_val) = match width {
        1 => (u32::from(b0 >> 1), 0u32),
        2 => (u32::from(b0 >> 2) | (u32::from(input[1]) << 6), 1u32 << 7),
        3 => (
            u32::from(b0 >> 3) | (u32::from(input[1]) << 5) | (u32::from(input[2]) << 13),
            1u32 << 14,
        ),
        4 => (
            u32::from(b0 >> 4)
                | (u32::from(input[1]) << 4)
                | (u32::from(input[2]) << 12)
                | (u32::from(input[3]) << 20),
            1u32 << 21,
        ),
        _ => return Err(Gfc3Error::InvalidVarintTag),
    };
    if val < min_val { return Err(Gfc3Error::OverlongVarint); }
    Ok((val, width))
}

/// Canonical `PrefixVarint-4` encoder writing into `out` and returning bytes written.
pub fn encode_prefix_varint4(value: u32, out: &mut [u8; 4]) -> Result<usize, Gfc3Error> {
    if value < (1 << 7) {
        out[0] = ((value as u8) << 1) | 0b1;
        Ok(1)
    } else if value < (1 << 14) {
        out[0] = (((value & 0x3F) as u8) << 2) | 0b10;
        out[1] = (value >> 6) as u8;
        Ok(2)
    } else if value < (1 << 21) {
        out[0] = (((value & 0x1F) as u8) << 3) | 0b100;
        out[1] = (value >> 5) as u8;
        out[2] = (value >> 13) as u8;
        Ok(3)
    } else if value <= PREFIX_VARINT4_MAX {
        out[0] = (((value & 0x0F) as u8) << 4) | 0b1000;
        out[1] = (value >> 4) as u8;
        out[2] = (value >> 12) as u8;
        out[3] = (value >> 20) as u8;
        Ok(4)
    } else {
        Err(Gfc3Error::VarintOverflow)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        decode_prefix_varint4, encode_prefix_varint4, Gfc3Error, Gfc3Header, GFC3_MAX_PAYLOAD_LEN,
        GFC3_VERSION, PREFIX_VARINT4_MAX,
    };

    #[test]
    fn header_parse_quota_and_rejections() {
        let hdr = Gfc3Header {
            version: GFC3_VERSION,
            flags: 1,
            payload_len: 1024,
            payload_sha256: [0xAB; 32],
        };
        let mut raw = hdr.to_bytes();
        let parsed = Gfc3Header::parse(&raw).expect("valid header");
        assert_eq!(parsed, hdr);
        assert_eq!(parsed.quota(), 16 * (48 + 1024));

        raw[0] = b'X';
        assert_eq!(Gfc3Header::parse(&raw), Err(Gfc3Error::InvalidMagic));
        raw[0] = b'G';

        raw[10..12].copy_from_slice(&0x0002u16.to_le_bytes());
        assert_eq!(Gfc3Header::parse(&raw), Err(Gfc3Error::ReservedFlagsSet(2)));
        raw[10..12].copy_from_slice(&0u16.to_le_bytes());

        raw[12..16].copy_from_slice(&(GFC3_MAX_PAYLOAD_LEN + 1).to_le_bytes());
        assert_eq!(
            Gfc3Header::parse(&raw),
            Err(Gfc3Error::PayloadTooLarge(GFC3_MAX_PAYLOAD_LEN + 1))
        );
    }

    #[test]
    fn prefix_varint4_canonical_and_rejections() {
        for &v in &[0u32, 127, 128, 16_383, 16_384, 2_097_151, 2_097_152, PREFIX_VARINT4_MAX] {
            let mut buf = [0u8; 4];
            let n = encode_prefix_varint4(v, &mut buf).expect("encode");
            assert_eq!(decode_prefix_varint4(&buf[..n]), Ok((v, n)));
        }
        assert_eq!(decode_prefix_varint4(&[0x00, 0x01, 0x02, 0x03]), Err(Gfc3Error::InvalidVarintTag));
        assert_eq!(decode_prefix_varint4(&[0xF0, 0x01, 0x02, 0x03]), Err(Gfc3Error::InvalidVarintTag));
        assert_eq!(decode_prefix_varint4(&[0x02, 0x00]), Err(Gfc3Error::OverlongVarint));
        assert_eq!(decode_prefix_varint4(&[0xFE, 0x01]), Err(Gfc3Error::OverlongVarint));
        assert_eq!(decode_prefix_varint4(&[0xFC, 0xFF, 0x00]), Err(Gfc3Error::OverlongVarint));
        assert_eq!(decode_prefix_varint4(&[0xF8, 0xFF, 0xFF, 0x01]), Err(Gfc3Error::OverlongVarint));
    }
}
