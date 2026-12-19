//! Just enough Protobuf to speak Spotify's services: a writer and a reader that keep fields
//! by number, like the Android app's `Proto.kt`. The field numbers are documented in the
//! Android repo's `protocol/` notes.

use std::collections::HashMap;

/// Builds a message field by field.
#[derive(Default)]
pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    pub fn new() -> Self {
        Self::default()
    }

    fn varint(&mut self, mut v: u64) {
        while v >= 0x80 {
            self.buf.push((v as u8) | 0x80);
            v >>= 7;
        }
        self.buf.push(v as u8);
    }

    fn tag(&mut self, field: u32, wire: u8) {
        self.varint((u64::from(field) << 3) | u64::from(wire));
    }

    pub fn uint(&mut self, field: u32, v: u64) -> &mut Self {
        self.tag(field, 0);
        self.varint(v);
        self
    }

    /// An `int32`/`int64`/`enum` field. Negative numbers take ten bytes, as Protobuf says.
    pub fn int(&mut self, field: u32, v: i64) -> &mut Self {
        self.uint(field, v as u64)
    }

    pub fn bytes(&mut self, field: u32, v: &[u8]) -> &mut Self {
        self.tag(field, 2);
        self.varint(v.len() as u64);
        self.buf.extend_from_slice(v);
        self
    }

    pub fn string(&mut self, field: u32, v: &str) -> &mut Self {
        self.bytes(field, v.as_bytes())
    }

    pub fn message(&mut self, field: u32, build: impl FnOnce(&mut Writer)) -> &mut Self {
        let mut inner = Writer::new();
        build(&mut inner);
        self.bytes(field, &inner.buf)
    }

    pub fn finish(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.buf)
    }
}

/// Builds a message in one expression.
pub fn message(build: impl FnOnce(&mut Writer)) -> Vec<u8> {
    let mut w = Writer::new();
    build(&mut w);
    w.finish()
}

/// A decoded message. Repeated fields keep every value; single reads take the last one.
#[derive(Debug, Clone, Default)]
pub struct Proto {
    data: HashMap<u32, Vec<Vec<u8>>>,
    numbers: HashMap<u32, u64>,
    fixed32: HashMap<u32, u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the reply is not valid Protobuf")]
pub struct Invalid;

impl Proto {
    pub fn parse(bytes: &[u8]) -> Result<Self, Invalid> {
        let mut p = Proto::default();
        let mut i = 0;
        let read_varint = |i: &mut usize| -> Result<u64, Invalid> {
            let mut v = 0u64;
            let mut shift = 0;
            loop {
                let b = *bytes.get(*i).ok_or(Invalid)?;
                *i += 1;
                v |= u64::from(b & 0x7f) << shift;
                if b < 0x80 {
                    return Ok(v);
                }
                shift += 7;
                if shift > 63 {
                    return Err(Invalid);
                }
            }
        };
        while i < bytes.len() {
            let tag = read_varint(&mut i)?;
            let field = (tag >> 3) as u32;
            if field == 0 {
                return Err(Invalid);
            }
            match tag & 7 {
                0 => {
                    let v = read_varint(&mut i)?;
                    p.numbers.insert(field, v);
                }
                1 => {
                    i = i
                        .checked_add(8)
                        .filter(|&e| e <= bytes.len())
                        .ok_or(Invalid)?
                }
                2 => {
                    let len = read_varint(&mut i)? as usize;
                    let end = i
                        .checked_add(len)
                        .filter(|&e| e <= bytes.len())
                        .ok_or(Invalid)?;
                    p.data
                        .entry(field)
                        .or_default()
                        .push(bytes[i..end].to_vec());
                    i = end;
                }
                5 => {
                    let end = i
                        .checked_add(4)
                        .filter(|&e| e <= bytes.len())
                        .ok_or(Invalid)?;
                    let mut b = [0u8; 4];
                    b.copy_from_slice(&bytes[i..end]);
                    p.fixed32.insert(field, u32::from_le_bytes(b));
                    i = end;
                }
                _ => return Err(Invalid),
            }
        }
        Ok(p)
    }

    pub fn bytes(&self, field: u32) -> Option<&[u8]> {
        self.data.get(&field)?.last().map(Vec::as_slice)
    }

    pub fn all_bytes(&self, field: u32) -> impl Iterator<Item = &[u8]> {
        self.data
            .get(&field)
            .into_iter()
            .flatten()
            .map(Vec::as_slice)
    }

    pub fn text(&self, field: u32) -> Option<String> {
        self.bytes(field)
            .map(|b| String::from_utf8_lossy(b).into_owned())
    }

    pub fn texts(&self, field: u32) -> Vec<String> {
        self.all_bytes(field)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .collect()
    }

    pub fn uint(&self, field: u32) -> Option<u64> {
        self.numbers.get(&field).copied()
    }

    /// An `int32` field.
    pub fn int(&self, field: u32) -> Option<i32> {
        self.uint(field).map(|v| v as i32)
    }

    /// A `sint32` field (zigzag encoded).
    pub fn sint(&self, field: u32) -> Option<i32> {
        self.uint(field)
            .map(|v| ((v >> 1) as i32) ^ -((v & 1) as i32))
    }

    pub fn message(&self, field: u32) -> Option<Proto> {
        Proto::parse(self.bytes(field)?).ok()
    }

    pub fn messages(&self, field: u32) -> Vec<Proto> {
        self.all_bytes(field)
            .filter_map(|b| Proto::parse(b).ok())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_fields() {
        let bytes = message(|w| {
            w.string(1, "client").uint(2, 300).message(3, |m| {
                m.string(1, "a");
                m.string(1, "b");
            });
            w.int(4, -1);
        });
        let p = Proto::parse(&bytes).unwrap();
        assert_eq!(p.text(1).as_deref(), Some("client"));
        assert_eq!(p.uint(2), Some(300));
        assert_eq!(p.message(3).unwrap().texts(1), ["a", "b"]);
        assert_eq!(p.int(4), Some(-1));
    }

    #[test]
    fn reads_zigzag_numbers() {
        let p = Proto::parse(&message(|w| {
            w.uint(1, 3); // -2
            w.uint(2, 4); // 2
        }))
        .unwrap();
        assert_eq!(p.sint(1), Some(-2));
        assert_eq!(p.sint(2), Some(2));
    }

    #[test]
    fn refuses_truncated_messages() {
        assert_eq!(Proto::parse(&[0x0a, 0x05, b'a']).unwrap_err(), Invalid);
    }
}
