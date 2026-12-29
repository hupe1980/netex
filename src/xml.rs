//! Documents as a stream of events, within limits. Nothing here holds more than one event.

use std::{
    borrow::Cow,
    fmt,
    io::{self, BufReader, Read},
    sync::atomic::{AtomicBool, Ordering},
};

use quick_xml::{
    Reader,
    escape::resolve_predefined_entity,
    events::{BytesStart, Event as Raw},
};

use crate::limits;

const NAMESPACE: &str = "http://www.netex.org.uk/netex";
const ROOT: &str = "PublicationDelivery";

/// Why a document could not be read to its end.
#[derive(Debug)]
pub(crate) enum Fault {
    /// The document is at fault.
    Unreadable(String),
    /// The caller asked to stop.
    Stopped,
}

fn fault(reason: impl fmt::Display) -> Fault {
    Fault::Unreadable(reason.to_string())
}

/// The reason at the bottom of an error; those above only say that there is one.
fn because(error: impl Into<quick_xml::Error>) -> Fault {
    let error = error.into();
    if matches!(error, quick_xml::Error::Encoding(_)) {
        return fault("there are bytes that are not UTF-8");
    }
    let mut reason: &dyn std::error::Error = &error;
    while let Some(source) = reason.source() {
        reason = source;
    }
    let reason = reason.to_string();
    // Positions inside of a tag say nothing to a person; the report has line and column.
    let text = reason
        .strip_prefix("position ")
        .and_then(|rest| rest.split_once(": "))
        .map_or(reason.as_str(), |(_, text)| text);
    fault(shorten(text))
}

pub(crate) enum Event<'a> {
    /// A start tag, and whether it is its own end tag.
    Start(BytesStart<'a>, bool),
    /// An end tag.
    End,
    /// Text as written, or a part of it when comments or references lie inside. Its line breaks may be `\r\n`.
    Text(Cow<'a, str>),
    /// What a reference in a text stands for.
    Reference(Cow<'a, str>),
    /// Something without meaning here: a comment, the declaration, a processing instruction.
    Other,
    /// The end of the document.
    Eof,
}

/// The input below the tokenizer: bounded, and stopped from outside.
struct Guard<'a, R> {
    inner: R,
    stop: &'a AtomicBool,
    /// Bytes left for the event being read.
    token: u64,
    /// Bytes left for the document.
    document: u64,
    crossed: Option<Crossed>,
}

#[derive(Clone, Copy)]
enum Crossed {
    Token,
    Document,
    Stop,
}

impl<R: Read> Read for Guard<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let crossed = if self.stop.load(Ordering::Relaxed) {
            Some(Crossed::Stop)
        } else if self.token == 0 {
            Some(Crossed::Token)
        } else if self.document == 0 {
            Some(Crossed::Document)
        } else {
            None
        };
        if crossed.is_some() {
            self.crossed = crossed;
            return Err(io::Error::other("limit"));
        }
        let read = self.inner.read(buf)?;
        self.token = self.token.saturating_sub(read as u64);
        self.document = self.document.saturating_sub(read as u64);
        Ok(read)
    }
}

pub(crate) struct Xml<'a, R> {
    reader: Reader<BufReader<Guard<'a, R>>>,
    buffer: Vec<u8>,
    depth: usize,
    root: bool,
    start: u64,
}

impl<'a, R: Read> Xml<'a, R> {
    pub(crate) fn new(inner: R, stop: &'a AtomicBool) -> Self {
        let guard = Guard {
            inner,
            stop,
            token: limits::TOKEN_BYTES,
            document: limits::DOCUMENT_BYTES,
            crossed: None,
        };
        Self {
            reader: Reader::from_reader(BufReader::with_capacity(64 << 10, guard)),
            buffer: Vec::new(),
            depth: 0,
            root: false,
            start: 0,
        }
    }

    /// Where the last event began, in bytes from the beginning of the document or from behind its byte order mark.
    pub(crate) fn start(&self) -> u64 {
        self.start
    }

    /// Bytes read so far.
    pub(crate) fn position(&self) -> u64 {
        self.reader.buffer_position()
    }

    pub(crate) fn next(&mut self) -> Result<Event<'_>, Fault> {
        self.buffer.clear();
        self.start = self.reader.buffer_position();
        self.reader.get_mut().get_mut().token = limits::TOKEN_BYTES;
        let event = match self.reader.read_event_into(&mut self.buffer) {
            Ok(event) => event,
            Err(error) => {
                return Err(match self.reader.get_ref().get_ref().crossed {
                    Some(Crossed::Stop) => Fault::Stopped,
                    Some(Crossed::Token) => fault(format_args!(
                        "one tag or text is longer than {} MiB",
                        limits::TOKEN_BYTES >> 20
                    )),
                    Some(Crossed::Document) => fault(format_args!(
                        "the document is larger than {} GiB",
                        limits::DOCUMENT_BYTES >> 30
                    )),
                    None => because(error),
                });
            }
        };
        Ok(match event {
            Raw::Start(tag) => {
                check_open(self.depth, &mut self.root, &tag)?;
                self.depth += 1;
                Event::Start(tag, false)
            }
            Raw::Empty(tag) => {
                check_open(self.depth, &mut self.root, &tag)?;
                Event::Start(tag, true)
            }
            Raw::End(_) => {
                self.depth = self.depth.saturating_sub(1);
                Event::End
            }
            Raw::Text(text) if self.depth > 0 => {
                check_characters(&text)?;
                Event::Text(text.into_inner())
            }
            Raw::Text(text) if text.chars().all(char::is_whitespace) => Event::Other,
            Raw::Text(_) => return Err(fault("there is text outside of the root element")),
            Raw::CData(text) => {
                check_characters(&text)?;
                Event::Text(text.into_inner())
            }
            Raw::GeneralRef(name) => {
                if let Some(character) = name.resolve_char_ref().map_err(because)? {
                    let text = character.to_string();
                    check_characters(&text)?;
                    Event::Reference(Cow::Owned(text))
                } else if let Some(text) = resolve_predefined_entity(&name) {
                    Event::Reference(Cow::Borrowed(text))
                } else {
                    return Err(fault(format_args!(
                        "the entity &{}; is not one of XML's own",
                        shorten(&name)
                    )));
                }
            }
            Raw::Decl(declaration) => match declaration.encoding() {
                Some(Ok(encoding)) if !encoding.eq_ignore_ascii_case("utf-8") => {
                    return Err(fault(format_args!("the encoding is {}, not UTF-8", shorten(&encoding))));
                }
                Some(Err(error)) => return Err(because(error)),
                _ => Event::Other,
            },
            Raw::DocType(_) => return Err(fault("it has a document type declaration, which is refused")),
            Raw::Comment(_) | Raw::PI(_) => Event::Other,
            Raw::Eof if self.depth > 0 => return Err(fault("the document ends in the middle")),
            Raw::Eof if !self.root => return Err(fault("the document has no element")),
            Raw::Eof => Event::Eof,
        })
    }
}

/// Text with the line breaks that XML means: `\n` for `\r\n` and `\r`.
pub(crate) fn lines(text: &str) -> Cow<'_, str> {
    if text.contains('\r') {
        Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(text)
    }
}

/// XML has no way to state most control characters.
fn check_characters(text: &str) -> Result<(), Fault> {
    let control = |byte: u8| (byte < b' ') & (byte != b'\t') & (byte != b'\n') & (byte != b'\r');
    // Without an early end this takes many bytes at once.
    if text.bytes().fold(false, |found, byte| found | control(byte)) {
        return Err(fault("there is a control character that XML does not allow"));
    }
    Ok(())
}

/// What must hold of a start tag before it is handed out.
fn check_open(depth: usize, root: &mut bool, tag: &BytesStart<'_>) -> Result<(), Fault> {
    let first = tag.name().as_ref().bytes().next().unwrap_or_default();
    if !(first.is_ascii_alphabetic() || first >= 0x80 || matches!(first, b'_' | b':')) {
        return Err(fault(format_args!("<{}> is not a name for an element", shorten(tag.name().as_ref()))));
    }
    if depth >= limits::DEPTH {
        return Err(fault(format_args!("elements are nested deeper than {}", limits::DEPTH)));
    }
    if depth > 0 {
        return Ok(());
    }
    if *root {
        return Err(fault("there is a second root element"));
    }
    *root = true;
    let name = tag.name();
    if name.local_name().as_ref() != ROOT {
        return Err(fault(format_args!("the root element is <{}>, not <{ROOT}>", shorten(name.as_ref()))));
    }
    let prefix = name.prefix();
    let mut namespace = None;
    attributes(tag, |key, value| {
        let bound = match &prefix {
            None => key == "xmlns",
            Some(prefix) => key.strip_prefix("xmlns:") == Some(prefix.as_ref()),
        };
        if bound {
            namespace = Some(value.trim() == NAMESPACE);
        }
    })?;
    if namespace == Some(true) {
        Ok(())
    } else {
        Err(fault(format_args!("<{ROOT}> is not in the namespace {NAMESPACE}")))
    }
}

/// Compares the attributes of a tag that has many, once.
fn check_many(tag: &BytesStart<'_>, index: usize) -> Result<(), Fault> {
    if index == 8 {
        // The time for this grows with the square of their number.
        if tag.attributes().with_checks(false).nth(limits::ATTRIBUTES).is_some() {
            return Err(fault(format_args!("a tag has more than {} attributes", limits::ATTRIBUTES)));
        }
        for attribute in tag.attributes() {
            attribute.map_err(because)?;
        }
    }
    Ok(())
}

/// The attributes of a tag, as read.
pub(crate) fn attributes(tag: &BytesStart<'_>, mut each: impl FnMut(&str, &str)) -> Result<(), Fault> {
    // Few enough to compare each with all before it without memory for that.
    let mut keys = [""; 8];
    for (index, attribute) in tag.attributes().with_checks(false).enumerate() {
        let attribute = attribute.map_err(because)?;
        if keys.iter().take(index).any(|key| *key == attribute.key.0) {
            return Err(fault(format_args!("the attribute {} is stated twice", shorten(attribute.key.0))));
        }
        match keys.get_mut(index) {
            Some(key) => *key = attribute.key.0,
            None => check_many(tag, index)?,
        }
        let special = |byte: u8| (byte == b'&') | (byte == b'<') | (byte < b' ');
        if attribute.value.bytes().fold(false, |found, byte| found | special(byte)) {
            if attribute.value.contains('<') {
                return Err(fault("an attribute has a `<` in its value, which must be written as `&lt;`"));
            }
            check_characters(&attribute.value)?;
            // A line break or tab as written counts as a space.
            let value = attribute.normalized_value(quick_xml::XmlVersion::Implicit1_0).map_err(because)?;
            check_characters(&value)?;
            each(attribute.key.as_ref(), &value);
        } else {
            each(attribute.key.as_ref(), &attribute.value);
        }
    }
    Ok(())
}

/// Text of the input for a message.
pub(crate) fn shorten(text: &str) -> Cow<'_, str> {
    match text.char_indices().nth(120) {
        Some((end, _)) => Cow::Owned(format!("{}…", text.get(..end).unwrap_or_default())),
        None => Cow::Borrowed(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_without_an_end_takes_less_than_twice_the_limit() {
        let start = format!("<{ROOT} xmlns='{NAMESPACE}'><a b='");
        let stop = AtomicBool::new(false);
        let mut xml = Xml::new(start.as_bytes().chain(io::repeat(b'x')), &stop);
        assert!(matches!(xml.next(), Ok(Event::Start(..))));
        assert!(matches!(xml.next(), Err(Fault::Unreadable(reason)) if reason.contains("16 MiB")));
        assert!((xml.buffer.capacity() as u64) < 2 * limits::TOKEN_BYTES, "{}", xml.buffer.capacity());
    }

    #[test]
    fn a_document_ends_at_its_limit() {
        let content = format!("<{ROOT} xmlns='{NAMESPACE}'>") + &"<a/>".repeat(1_000_000);
        let stop = AtomicBool::new(false);
        let mut xml = Xml::new(content.as_bytes(), &stop);
        xml.reader.get_mut().get_mut().document = 200_000;
        let fault = loop {
            match xml.next() {
                Ok(_) => {}
                Err(fault) => break fault,
            }
        };
        assert!(
            matches!(&fault, Fault::Unreadable(reason) if reason.contains("larger than 4 GiB")),
            "{fault:?}"
        );
        assert!(xml.position() <= 200_000 + (64 << 10), "at most one buffer beyond it");
    }
}
