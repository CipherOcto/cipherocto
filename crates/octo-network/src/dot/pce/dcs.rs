//! Minimal DCS helpers for the RFC-0859 / RFC-0854p-a canonical records.
//!
//! The RFC-0127 `Blob` encoding is the wire form `[u32_be length][bytes]`;
//! `serialize_blob` is the typed entry point for a field bounded by a
//! caller-supplied limit (16 MiB for PCE proof blobs, 256 KiB for VK records)
//! rather than by the crate-wide 1 MiB DCS byte-vector limit.

use crate::dot::pce::error::PceError;

/// Serialize an RFC-0127 DCS `Blob`, refusing a length above `limit`.
pub fn serialize_blob(bytes: &[u8], limit: usize) -> Result<Vec<u8>, PceError> {
    if bytes.len() > limit {
        return Err(PceError::ProofBlobTooLarge {
            actual: bytes.len(),
            limit,
        });
    }
    let mut out = Vec::with_capacity(4 + bytes.len());
    out.extend((bytes.len() as u32).to_be_bytes());
    out.extend_from_slice(bytes);
    Ok(out)
}

/// Append one DCS struct field: `[u32_be field_id][payload]`.
pub fn push_field(out: &mut Vec<u8>, field_id: u32, payload: &[u8]) {
    out.extend_from_slice(&field_id.to_be_bytes());
    out.extend_from_slice(payload);
}

/// Append a `DVEC<32-byte>` payload (without the enclosing field id).
pub fn push_vec32(out: &mut Vec<u8>, values: &[[u8; 32]]) {
    out.extend_from_slice(&(values.len() as u32).to_be_bytes());
    for value in values {
        out.extend_from_slice(value);
    }
}

/// Cursor over a canonical DCS record with schema-driven field ids.
pub struct Cursor<'a> {
    data: &'a [u8],
    pub offset: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, offset: 0 }
    }

    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.offset)
    }

    pub fn finish(&self) -> Result<(), PceError> {
        if self.offset != self.data.len() {
            return Err(PceError::MalformedProof("trailing DCS bytes".into()));
        }
        Ok(())
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8], PceError> {
        let end = self
            .offset
            .checked_add(n)
            .ok_or_else(|| PceError::MalformedProof("DCS offset overflow".into()))?;
        if end > self.data.len() {
            return Err(PceError::MalformedProof("truncated DCS record".into()));
        }
        let out = &self.data[self.offset..end];
        self.offset = end;
        Ok(out)
    }

    pub fn field_id(&mut self, expected: u32) -> Result<(), PceError> {
        let bytes = self.take(4)?;
        let id = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        if id != expected {
            return Err(PceError::MalformedProof(format!(
                "DCS field {id} where {expected} was expected"
            )));
        }
        Ok(())
    }

    pub fn u8(&mut self) -> Result<u8, PceError> {
        Ok(self.take(1)?[0])
    }

    pub fn u16(&mut self) -> Result<u16, PceError> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    pub fn u32(&mut self) -> Result<u32, PceError> {
        let bytes = self.take(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    pub fn u64(&mut self) -> Result<u64, PceError> {
        let bytes = self.take(8)?;
        Ok(u64::from_be_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]))
    }

    pub fn array32(&mut self) -> Result<[u8; 32], PceError> {
        let bytes = self.take(32)?;
        let mut out = [0u8; 32];
        out.copy_from_slice(bytes);
        Ok(out)
    }

    pub fn array64(&mut self) -> Result<[u8; 64], PceError> {
        let bytes = self.take(64)?;
        let mut out = [0u8; 64];
        out.copy_from_slice(bytes);
        Ok(out)
    }

    /// Read an RFC-0127 DCS `Blob`, refusing a declared length above `limit`
    /// before allocating.
    pub fn blob(&mut self, limit: usize) -> Result<Vec<u8>, PceError> {
        let len = self.u32()? as usize;
        if len > limit {
            return Err(PceError::ProofBlobTooLarge { actual: len, limit });
        }
        Ok(self.take(len)?.to_vec())
    }

    /// Read a `DVEC<32-byte>` bounded by `max_count`, refusing an over-long
    /// count before allocating and a declared length longer than what remains.
    pub fn vec32(&mut self, max_count: usize) -> Result<Vec<[u8; 32]>, PceError> {
        let count = self.u32()? as usize;
        if count > max_count {
            return Err(PceError::MalformedProof(format!(
                "DVEC count {count} exceeds limit {max_count}"
            )));
        }
        if count.saturating_mul(32) > self.remaining() {
            return Err(PceError::MalformedProof("truncated DVEC".into()));
        }
        let mut values = Vec::with_capacity(count);
        for _ in 0..count {
            values.push(self.array32()?);
        }
        Ok(values)
    }

    pub fn option_u64(&mut self) -> Result<Option<u64>, PceError> {
        match self.u8()? {
            0x00 => Ok(None),
            0x01 => Ok(Some(self.u64()?)),
            other => Err(PceError::MalformedProof(format!(
                "invalid option tag {other:#04x}"
            ))),
        }
    }
}
