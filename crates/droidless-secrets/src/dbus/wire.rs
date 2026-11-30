//! The D-Bus wire format: values, their signatures, and their little-endian marshalling.

use std::fmt;

use droidless_core::{Error, Result, Secret, Stage};
use zeroize::Zeroizing;

/// A D-Bus value, of the types the Secret Service uses.
#[derive(Debug, Clone)]
pub(crate) enum Value {
    Byte(u8),
    Bool(bool),
    U32(u32),
    I32(i32),
    U64(u64),
    Str(String),
    Path(String),
    Signature(String),
    /// An `ay`: one allocation, wiped on drop.
    Bytes(Secret),
    /// An array: its element signature, then its elements.
    Array(String, Vec<Value>),
    Struct(Vec<Value>),
    DictEntry(Box<Value>, Box<Value>),
    Variant(Box<Value>),
}

impl Value {
    /// The value's D-Bus type signature, such as `a{sv}`.
    pub(crate) fn signature(&self) -> String {
        match self {
            Self::Byte(_) => "y".into(),
            Self::Bool(_) => "b".into(),
            Self::U32(_) => "u".into(),
            Self::I32(_) => "i".into(),
            Self::U64(_) => "t".into(),
            Self::Str(_) => "s".into(),
            Self::Path(_) => "o".into(),
            Self::Signature(_) => "g".into(),
            Self::Bytes(_) => "ay".into(),
            Self::Array(element, _) => format!("a{element}"),
            Self::Struct(fields) => format!("({})", signature_of(fields)),
            Self::DictEntry(key, value) => format!("{{{}{}}}", key.signature(), value.signature()),
            Self::Variant(_) => "v".into(),
        }
    }
}

/// The signature of a sequence of values: theirs, one after the other.
pub(crate) fn signature_of(values: &[Value]) -> String {
    values.iter().map(Value::signature).collect()
}

/// The alignment of a type, from the first character of its signature.
fn alignment(code: u8) -> usize {
    match code {
        b'y' | b'g' | b'v' => 1,
        b't' | b'(' | b'{' => 8,
        _ => 4,
    }
}

/// Where marshalled bytes go: a buffer, or a counter that measures them first.
trait Sink {
    fn len(&self) -> usize;
    fn put(&mut self, bytes: &[u8]);
    /// Overwrites the four bytes at `at`, written earlier as a placeholder.
    fn patch(&mut self, at: usize, bytes: [u8; 4]);
}

impl Sink for Vec<u8> {
    fn len(&self) -> usize {
        Vec::len(self)
    }

    fn put(&mut self, bytes: &[u8]) {
        self.extend_from_slice(bytes);
    }

    fn patch(&mut self, at: usize, bytes: [u8; 4]) {
        if let Some(slot) = at.checked_add(4).and_then(|end| self.get_mut(at..end)) {
            slot.copy_from_slice(&bytes);
        }
    }
}

struct Counter(usize);

impl Sink for Counter {
    fn len(&self) -> usize {
        self.0
    }

    fn put(&mut self, bytes: &[u8]) {
        self.0 = self.0.saturating_add(bytes.len());
    }

    fn patch(&mut self, _at: usize, _bytes: [u8; 4]) {}
}

/// Writes `values` after what `out` holds, padding each to its alignment from the start of `out`.
///
/// `out` is grown once, to the exact size, before anything is written: a secret is never left
/// behind in a buffer that a growing `Vec` let go of.
pub(crate) fn marshal(values: &[Value], out: &mut Zeroizing<Vec<u8>>) {
    let mut counter = Counter(out.len());
    for value in values {
        write(value, &mut counter);
    }
    let more = counter.0.saturating_sub(out.len());
    out.reserve_exact(more);
    for value in values {
        write(value, &mut **out);
    }
}

fn pad(alignment: usize, out: &mut impl Sink) {
    const ZEROS: [u8; 8] = [0; 8];
    let gap = (alignment - out.len() % alignment) % alignment;
    out.put(ZEROS.get(..gap).unwrap_or_default());
}

/// A length on the wire. Lengths past `u32::MAX` cannot be sent: the message is refused as too
/// long before it is, so the saturated value never reaches a peer.
fn length(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

fn write_u32(value: u32, out: &mut impl Sink) {
    pad(4, out);
    out.put(&value.to_le_bytes());
}

fn write_text(text: &str, out: &mut impl Sink) {
    write_u32(length(text.len()), out);
    out.put(text.as_bytes());
    out.put(&[0]);
}

fn write_signature(signature: &str, out: &mut impl Sink) {
    out.put(&[u8::try_from(signature.len()).unwrap_or(u8::MAX)]);
    out.put(signature.as_bytes());
    out.put(&[0]);
}

fn write(value: &Value, out: &mut impl Sink) {
    match value {
        Value::Byte(byte) => out.put(&[*byte]),
        Value::Bool(flag) => write_u32(u32::from(*flag), out),
        Value::U32(number) => write_u32(*number, out),
        Value::I32(number) => {
            pad(4, out);
            out.put(&number.to_le_bytes());
        }
        Value::U64(number) => {
            pad(8, out);
            out.put(&number.to_le_bytes());
        }
        Value::Str(text) | Value::Path(text) => write_text(text, out),
        Value::Signature(signature) => write_signature(signature, out),
        Value::Bytes(secret) => {
            write_u32(length(secret.expose().len()), out);
            out.put(secret.expose());
        }
        Value::Array(element, items) => {
            write_u32(0, out);
            let at = out.len().saturating_sub(4);
            pad(alignment(element.bytes().next().unwrap_or(b'y')), out);
            let start = out.len();
            for item in items {
                write(item, out);
            }
            let written = length(out.len().saturating_sub(start));
            out.patch(at, written.to_le_bytes());
        }
        Value::Struct(fields) => {
            pad(8, out);
            for field in fields {
                write(field, out);
            }
        }
        Value::DictEntry(key, value) => {
            pad(8, out);
            write(key, out);
            write(value, out);
        }
        Value::Variant(inner) => {
            write_signature(&inner.signature(), out);
            write(inner, out);
        }
    }
}

/// The deepest nesting read: arrays, structs, dict entries and variants, one inside the other.
const MAX_DEPTH: usize = 16;
/// The longest array read, in bytes.
const MAX_ARRAY: usize = 4 << 20;
/// The longest signature the protocol allows.
const MAX_SIGNATURE: usize = 255;

pub(crate) fn malformed() -> Error {
    Error::new(Stage::Config, "the D-Bus message is malformed")
        .with_fix("check that DBUS_SESSION_BUS_ADDRESS names a D-Bus session bus, then try again")
}

/// A complete type, parsed from a signature.
#[derive(Debug, PartialEq, Eq)]
enum Type {
    Byte,
    Bool,
    I32,
    U32,
    U64,
    Str,
    Path,
    Signature,
    Variant,
    Array(Box<Type>),
    Struct(Vec<Type>),
    DictEntry(Box<Type>, Box<Type>),
}

impl Type {
    fn signature(&self) -> String {
        match self {
            Self::Byte => "y".into(),
            Self::Bool => "b".into(),
            Self::I32 => "i".into(),
            Self::U32 => "u".into(),
            Self::U64 => "t".into(),
            Self::Str => "s".into(),
            Self::Path => "o".into(),
            Self::Signature => "g".into(),
            Self::Variant => "v".into(),
            Self::Array(element) => format!("a{}", element.signature()),
            Self::Struct(fields) => {
                format!(
                    "({})",
                    fields.iter().map(Self::signature).collect::<String>()
                )
            }
            Self::DictEntry(key, value) => format!("{{{}{}}}", key.signature(), value.signature()),
        }
    }

    fn alignment(&self) -> usize {
        alignment(self.signature().bytes().next().unwrap_or(b'y'))
    }

    fn is_basic(&self) -> bool {
        matches!(
            self,
            Self::Byte
                | Self::Bool
                | Self::I32
                | Self::U32
                | Self::U64
                | Self::Str
                | Self::Path
                | Self::Signature
        )
    }
}

/// One level deeper than `depth`, or an error past `MAX_DEPTH`.
fn deeper(depth: usize) -> Result<usize> {
    let depth = depth.checked_add(1).ok_or_else(malformed)?;
    if depth > MAX_DEPTH {
        return Err(malformed());
    }
    Ok(depth)
}

/// The complete types of a signature, in order.
fn parse_signature(signature: &str) -> Result<Vec<Type>> {
    if signature.len() > MAX_SIGNATURE {
        return Err(malformed());
    }
    let mut codes = signature.as_bytes();
    let mut types = Vec::new();
    while !codes.is_empty() {
        types.push(parse_type(&mut codes, 0)?);
    }
    Ok(types)
}

fn next_code(codes: &mut &[u8]) -> Result<u8> {
    let (&code, rest) = codes.split_first().ok_or_else(malformed)?;
    *codes = rest;
    Ok(code)
}

/// Parses one complete type off the front of `codes`, inside `depth` containers.
fn parse_type(codes: &mut &[u8], depth: usize) -> Result<Type> {
    Ok(match next_code(codes)? {
        b'y' => Type::Byte,
        b'b' => Type::Bool,
        b'i' => Type::I32,
        b'u' => Type::U32,
        b't' => Type::U64,
        b's' => Type::Str,
        b'o' => Type::Path,
        b'g' => Type::Signature,
        b'v' => Type::Variant,
        b'a' => {
            let depth = deeper(depth)?;
            if codes.first() == Some(&b'{') {
                next_code(codes)?;
                let entry_depth = deeper(depth)?;
                let key = parse_type(codes, entry_depth)?;
                let value = parse_type(codes, entry_depth)?;
                if !key.is_basic() || next_code(codes)? != b'}' {
                    return Err(malformed());
                }
                Type::Array(Box::new(Type::DictEntry(Box::new(key), Box::new(value))))
            } else {
                Type::Array(Box::new(parse_type(codes, depth)?))
            }
        }
        b'(' => {
            let depth = deeper(depth)?;
            let mut fields = Vec::new();
            while codes.first() != Some(&b')') {
                fields.push(parse_type(codes, depth)?);
            }
            next_code(codes)?;
            if fields.is_empty() {
                return Err(malformed());
            }
            Type::Struct(fields)
        }
        _ => return Err(malformed()),
    })
}

/// Reads values off a message, checking every length against the bytes that are there.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    big_endian: bool,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8], big_endian: bool) -> Self {
        Self {
            bytes,
            at: 0,
            big_endian,
        }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self.at.checked_add(len).ok_or_else(malformed)?;
        let taken = self.bytes.get(self.at..end).ok_or_else(malformed)?;
        self.at = end;
        Ok(taken)
    }

    /// Skips the padding up to `alignment`, which must be zeros.
    fn align(&mut self, alignment: usize) -> Result<()> {
        let gap = (alignment - self.at % alignment) % alignment;
        if self.take(gap)?.iter().any(|&byte| byte != 0) {
            return Err(malformed());
        }
        Ok(())
    }

    /// `N` bytes as they are on the wire.
    fn fixed_order<const N: usize>(&mut self) -> Result<[u8; N]> {
        self.take(N)?.try_into().map_err(|_| malformed())
    }

    /// An `N`-byte number's bytes, aligned and in little-endian order.
    fn fixed<const N: usize>(&mut self) -> Result<[u8; N]> {
        self.align(N)?;
        let mut bytes: [u8; N] = self.fixed_order()?;
        if self.big_endian {
            bytes.reverse();
        }
        Ok(bytes)
    }

    fn byte(&mut self) -> Result<u8> {
        self.take(1)?.first().copied().ok_or_else(malformed)
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.fixed()?))
    }

    fn length(&mut self) -> Result<usize> {
        usize::try_from(self.u32()?).map_err(|_| malformed())
    }

    /// The bytes of a string or a signature, then its NUL: UTF-8, with no NUL inside.
    fn text_of(&mut self, len: usize) -> Result<String> {
        let bytes = self.take(len)?;
        if self.byte()? != 0 || bytes.contains(&0) {
            return Err(malformed());
        }
        String::from_utf8(bytes.to_vec()).map_err(|_| malformed())
    }

    fn signature(&mut self) -> Result<String> {
        let len = usize::from(self.byte()?);
        let signature = self.text_of(len)?;
        parse_signature(&signature)?;
        Ok(signature)
    }

    fn value(&mut self, ty: &Type, depth: usize) -> Result<Value> {
        Ok(match ty {
            Type::Byte => Value::Byte(self.byte()?),
            Type::Bool => match self.u32()? {
                0 => Value::Bool(false),
                1 => Value::Bool(true),
                _ => return Err(malformed()),
            },
            Type::I32 => Value::I32(i32::from_le_bytes(self.fixed()?)),
            Type::U32 => Value::U32(self.u32()?),
            Type::U64 => Value::U64(u64::from_le_bytes(self.fixed()?)),
            Type::Str => {
                let len = self.length()?;
                Value::Str(self.text_of(len)?)
            }
            Type::Path => {
                let len = self.length()?;
                let path = self.text_of(len)?;
                if !is_object_path(&path) {
                    return Err(malformed());
                }
                Value::Path(path)
            }
            Type::Signature => Value::Signature(self.signature()?),
            Type::Array(element) => self.array(element, depth)?,
            Type::Struct(fields) => {
                let depth = deeper(depth)?;
                self.align(8)?;
                let values = fields.iter().map(|field| self.value(field, depth));
                Value::Struct(values.collect::<Result<_>>()?)
            }
            Type::DictEntry(key, value) => {
                let depth = deeper(depth)?;
                self.align(8)?;
                let key = self.value(key, depth)?;
                Value::DictEntry(Box::new(key), Box::new(self.value(value, depth)?))
            }
            Type::Variant => {
                let depth = deeper(depth)?;
                let mut types = parse_signature(&self.signature()?)?.into_iter();
                let (Some(inner), None) = (types.next(), types.next()) else {
                    return Err(malformed());
                };
                Value::Variant(Box::new(self.value(&inner, depth)?))
            }
        })
    }

    /// An array: its length is checked against `MAX_ARRAY` and the bytes left before anything is
    /// read, and its elements are collected as they are read, never into a buffer sized by it.
    fn array(&mut self, element: &Type, depth: usize) -> Result<Value> {
        let depth = deeper(depth)?;
        let len = self.length()?;
        if len > MAX_ARRAY {
            return Err(malformed());
        }
        if *element == Type::Byte {
            return Ok(Value::Bytes(Secret::new(self.take(len)?.to_vec())));
        }
        self.align(element.alignment())?;
        let end = self.at.checked_add(len).ok_or_else(malformed)?;
        if end > self.bytes.len() {
            return Err(malformed());
        }
        let mut items = Vec::new();
        while self.at < end {
            items.push(self.value(element, depth)?);
        }
        if self.at != end {
            return Err(malformed());
        }
        Ok(Value::Array(element.signature(), items))
    }
}

/// `/`, or `/` then elements of `[A-Za-z0-9_]` joined by `/`.
fn is_object_path(path: &str) -> bool {
    path == "/"
        || path.strip_prefix('/').is_some_and(|rest| {
            rest.split('/').all(|element| {
                !element.is_empty()
                    && element
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            })
        })
}

/// Reads values of `signature` from little-endian `bytes`, which they must fill exactly. Messages
/// are read whole by `decode`; this reads a body alone, for the tests.
#[cfg(test)]
pub(crate) fn unmarshal(signature: &str, bytes: &[u8]) -> Result<Vec<Value>> {
    read_values(signature, bytes, false)
}

/// Reads values of `signature` from `bytes` in either byte order; a peer may send big-endian.
fn read_values(signature: &str, bytes: &[u8], big_endian: bool) -> Result<Vec<Value>> {
    let types = parse_signature(signature)?;
    let mut reader = Reader::new(bytes, big_endian);
    let values = types
        .iter()
        .map(|ty| reader.value(ty, 0))
        .collect::<Result<Vec<_>>>()?;
    if reader.at != bytes.len() {
        return Err(malformed());
    }
    Ok(values)
}

/// The fixed start of every message: byte order, type, flags, version, body length, serial and
/// the length of the header fields.
pub(crate) const FIXED: usize = 16;
/// The longest message sent or read, in bytes.
const MAX_MESSAGE: usize = 16 << 20;

/// What a message is. Kinds this client does not know are kept, to be skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    MethodCall,
    MethodReturn,
    Error,
    Signal,
    Other(u8),
}

impl Kind {
    fn code(self) -> u8 {
        match self {
            Self::MethodCall => 1,
            Self::MethodReturn => 2,
            Self::Error => 3,
            Self::Signal => 4,
            Self::Other(code) => code,
        }
    }

    fn from_code(code: u8) -> Self {
        match code {
            1 => Self::MethodCall,
            2 => Self::MethodReturn,
            3 => Self::Error,
            4 => Self::Signal,
            other => Self::Other(other),
        }
    }
}

/// A message's header: its kind, serial and the header fields this client reads or writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Header {
    pub(crate) kind: Kind,
    pub(crate) serial: u32,
    pub(crate) path: Option<String>,
    pub(crate) interface: Option<String>,
    pub(crate) member: Option<String>,
    pub(crate) error_name: Option<String>,
    pub(crate) reply_serial: Option<u32>,
    pub(crate) destination: Option<String>,
    /// Set by the bus on every message it delivers.
    pub(crate) sender: Option<String>,
}

impl Header {
    pub(crate) fn new(kind: Kind, serial: u32) -> Self {
        Self {
            kind,
            serial,
            path: None,
            interface: None,
            member: None,
            error_name: None,
            reply_serial: None,
            destination: None,
            sender: None,
        }
    }
}

const FIELD_INVALID: u8 = 0;
const FIELD_PATH: u8 = 1;
const FIELD_INTERFACE: u8 = 2;
const FIELD_MEMBER: u8 = 3;
const FIELD_ERROR_NAME: u8 = 4;
const FIELD_REPLY_SERIAL: u8 = 5;
const FIELD_DESTINATION: u8 = 6;
const FIELD_SENDER: u8 = 7;
const FIELD_SIGNATURE: u8 = 8;

/// A message read off the wire: its header, and its body still in the bytes it came in.
pub(crate) struct Message {
    pub(crate) header: Header,
    signature: String,
    bytes: Zeroizing<Vec<u8>>,
    body_start: usize,
    big_endian: bool,
}

impl fmt::Debug for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The body may hold a secret.
        f.debug_struct("Message")
            .field("header", &self.header)
            .field("signature", &self.signature)
            .finish_non_exhaustive()
    }
}

impl Message {
    /// The body's values, read now: a message that is skipped is never read past its header.
    pub(crate) fn body(&self) -> Result<Vec<Value>> {
        let body = self.bytes.get(self.body_start..).ok_or_else(malformed)?;
        read_values(&self.signature, body, self.big_endian)
    }
}

fn big_endian(order: u8) -> Result<bool> {
    match order {
        b'l' => Ok(false),
        b'B' => Ok(true),
        _ => Err(malformed()),
    }
}

/// The whole length of a message from its fixed start, checked against the limits.
pub(crate) fn message_length(fixed: &[u8; FIXED]) -> Result<usize> {
    let [order, ..] = *fixed;
    let mut reader = Reader::new(fixed, big_endian(order)?);
    reader.take(4)?;
    let body = reader.length()?;
    reader.u32()?;
    let fields = reader.length()?;
    if fields > MAX_ARRAY {
        return Err(malformed());
    }
    let header = FIXED.checked_add(fields).ok_or_else(malformed)?;
    let length = header
        .checked_next_multiple_of(8)
        .and_then(|header| header.checked_add(body))
        .ok_or_else(malformed)?;
    if length > MAX_MESSAGE {
        return Err(malformed());
    }
    Ok(length)
}

/// Reads a whole message, of the length `message_length` gave.
pub(crate) fn decode(bytes: Zeroizing<Vec<u8>>) -> Result<Message> {
    let big_endian = big_endian(*bytes.first().ok_or_else(malformed)?)?;
    let mut reader = Reader::new(&bytes, big_endian);
    let [_, kind, _, version] = reader.fixed_order::<4>()?;
    let body_length = reader.length()?;
    let serial = reader.u32()?;
    if version != 1 || kind == 0 || serial == 0 {
        return Err(malformed());
    }
    let mut header = Header::new(Kind::from_code(kind), serial);
    let mut signature = String::new();
    let field_type = Type::Array(Box::new(Type::Struct(vec![Type::Byte, Type::Variant])));
    let Value::Array(_, fields) = reader.value(&field_type, 0)? else {
        return Err(malformed());
    };
    for field in fields {
        let Value::Struct(parts) = field else {
            return Err(malformed());
        };
        let [Value::Byte(code), Value::Variant(value)] =
            <[Value; 2]>::try_from(parts).map_err(|_| malformed())?
        else {
            return Err(malformed());
        };
        match (code, *value) {
            (FIELD_PATH, Value::Path(path)) => header.path = Some(path),
            (FIELD_INTERFACE, Value::Str(text)) => header.interface = Some(text),
            (FIELD_MEMBER, Value::Str(text)) => header.member = Some(text),
            (FIELD_ERROR_NAME, Value::Str(text)) => header.error_name = Some(text),
            (FIELD_REPLY_SERIAL, Value::U32(number)) => header.reply_serial = Some(number),
            (FIELD_DESTINATION, Value::Str(text)) => header.destination = Some(text),
            (FIELD_SENDER, Value::Str(text)) => header.sender = Some(text),
            (FIELD_SIGNATURE, Value::Signature(text)) => signature = text,
            (FIELD_INVALID..=FIELD_SIGNATURE, _) => return Err(malformed()),
            _ => {}
        }
    }
    reader.align(8)?;
    let body_start = reader.at;
    if body_start.checked_add(body_length) != Some(bytes.len()) {
        return Err(malformed());
    }
    Ok(Message {
        header,
        signature,
        bytes,
        body_start,
        big_endian,
    })
}

fn field(code: u8, value: Value) -> Value {
    Value::Struct(vec![Value::Byte(code), Value::Variant(Box::new(value))])
}

/// Whether every signature in `values`, those inside variants included, fits its length byte.
fn signatures_fit(values: &[Value]) -> bool {
    values.iter().all(|value| match value {
        Value::Variant(inner) => {
            inner.signature().len() <= MAX_SIGNATURE && signatures_fit(std::slice::from_ref(inner))
        }
        Value::Array(_, items) | Value::Struct(items) => signatures_fit(items),
        Value::DictEntry(key, value) => {
            signatures_fit(std::slice::from_ref(key)) && signatures_fit(std::slice::from_ref(value))
        }
        _ => true,
    })
}

/// A whole message: the header, then `body` with its signature, little-endian.
pub(crate) fn encode(header: &Header, body: &[Value]) -> Result<Zeroizing<Vec<u8>>> {
    if signature_of(body).len() > MAX_SIGNATURE || !signatures_fit(body) {
        return Err(Error::new(
            Stage::Config,
            "a D-Bus message droidless would send has a signature over 255 bytes",
        )
        .with_fix("this is a bug in droidless; please report it"));
    }
    let mut body_bytes = Zeroizing::new(Vec::new());
    marshal(body, &mut body_bytes);
    let text = |code, text: &Option<String>| text.clone().map(|text| field(code, Value::Str(text)));
    let signature = signature_of(body);
    let fields = [
        header
            .path
            .clone()
            .map(|path| field(FIELD_PATH, Value::Path(path))),
        text(FIELD_INTERFACE, &header.interface),
        text(FIELD_MEMBER, &header.member),
        text(FIELD_ERROR_NAME, &header.error_name),
        header
            .reply_serial
            .map(|serial| field(FIELD_REPLY_SERIAL, Value::U32(serial))),
        text(FIELD_DESTINATION, &header.destination),
        text(FIELD_SENDER, &header.sender),
        (!signature.is_empty()).then(|| field(FIELD_SIGNATURE, Value::Signature(signature))),
    ];
    let mut bytes = Zeroizing::new(Vec::new());
    marshal(
        &[
            Value::Byte(b'l'),
            Value::Byte(header.kind.code()),
            Value::Byte(0),
            Value::Byte(1),
            Value::U32(length(body_bytes.len())),
            Value::U32(header.serial),
            Value::Array("(yv)".into(), fields.into_iter().flatten().collect()),
        ],
        &mut bytes,
    );
    pad(8, &mut *bytes);
    if bytes.len().saturating_add(body_bytes.len()) > MAX_MESSAGE {
        return Err(Error::new(
            Stage::Config,
            "a D-Bus message droidless would send is over 16 MiB",
        )
        .with_fix("store a smaller value"));
    }
    bytes.reserve_exact(body_bytes.len());
    bytes.extend_from_slice(&body_bytes);
    Ok(bytes)
}

#[cfg(test)]
#[path = "wire_test.rs"]
mod tests;
