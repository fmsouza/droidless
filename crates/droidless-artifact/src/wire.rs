//! The protocol buffer wire format, read from untrusted bytes.
#![cfg_attr(
    not(test),
    expect(dead_code, reason = "the bundle reader of the next task reads it")
)]

/// The value of one field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Value<'a> {
    Varint(u64),
    Fixed64(u64),
    Bytes(&'a [u8]),
    Fixed32(u32),
}

/// The fields of one message, in order.
#[derive(Debug, Clone)]
pub(crate) struct Fields<'a> {
    rest: &'a [u8],
}

/// The fields of the message in `bytes`: each is `(field number, value)`, or the reason the bytes
/// are not a message. After an error the iterator ends.
pub(crate) fn fields(bytes: &[u8]) -> Fields<'_> {
    Fields { rest: bytes }
}

impl<'a> Iterator for Fields<'a> {
    type Item = Result<(u32, Value<'a>), String>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.rest.is_empty() {
            return None;
        }
        let read = self.field();
        if read.is_err() {
            self.rest = &[];
        }
        Some(read)
    }
}

impl<'a> Fields<'a> {
    fn field(&mut self) -> Result<(u32, Value<'a>), String> {
        let key = self.varint()?;
        let field = u32::try_from(key >> 3)
            .map_err(|_| "a field number does not fit in 32 bits".to_owned())?;
        if field == 0 {
            return Err("a field has the field number 0".to_owned());
        }
        let value = match key & 7 {
            0 => Value::Varint(self.varint()?),
            1 => Value::Fixed64(u64::from_le_bytes(self.array()?)),
            2 => {
                let length = self.varint()?;
                let length = usize::try_from(length)
                    .ok()
                    .filter(|length| *length <= self.rest.len())
                    .ok_or_else(|| "a length runs past the end of the message".to_owned())?;
                Value::Bytes(self.take(length)?)
            }
            5 => Value::Fixed32(u32::from_le_bytes(self.array()?)),
            3 | 4 => return Err("a group (wire type 3 or 4) is not supported".to_owned()),
            other => return Err(format!("wire type {other} does not exist")),
        };
        Ok((field, value))
    }

    /// A varint of at most 10 bytes that fits in 64 bits.
    fn varint(&mut self) -> Result<u64, String> {
        let mut value = 0u64;
        for (index, byte) in self.rest.iter().copied().enumerate() {
            let shift = 7 * index as u32;
            let low = u64::from(byte & 0x7f);
            if index == 9 {
                if byte & 0x80 != 0 {
                    return Err("a varint is longer than 10 bytes".to_owned());
                }
                if low > 1 {
                    return Err("a varint does not fit in 64 bits".to_owned());
                }
            }
            value |= low << shift;
            if byte & 0x80 == 0 {
                self.take(index + 1)?;
                return Ok(value);
            }
        }
        Err("a varint is cut short by the end of the message".to_owned())
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], String> {
        let (taken, rest) = self
            .rest
            .split_at_checked(length)
            .ok_or_else(|| "a length runs past the end of the message".to_owned())?;
        self.rest = rest;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let taken = self.take(N)?;
        <[u8; N]>::try_from(taken).map_err(|_| "a fixed-size value is cut short".to_owned())
    }
}

#[cfg(test)]
#[path = "wire_test.rs"]
mod tests;
