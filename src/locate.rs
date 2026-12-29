//! The second look: from a position in bytes to what a person can use.

use std::{io::Read, sync::atomic::AtomicBool};

use crate::{
    report::Place,
    xml::{Event, Fault, Xml, attributes, shorten},
};

/// What stands at a position.
#[derive(Default)]
pub(crate) struct Found {
    pub(crate) place: Place,
    /// Attributes of the tag.
    pub(crate) id: String,
    pub(crate) reference: String,
    pub(crate) version: Option<String>,
    pub(crate) version_ref: Option<String>,
}

/// Counts lines and characters up to the wanted positions while the bytes pass by.
struct Lines<'a, R> {
    inner: R,
    wanted: &'a [u64],
    found: &'a mut Vec<(u64, u64)>,
    position: u64,
    line: u64,
    column: u64,
}

impl<R> Lines<'_, R> {
    fn pass(&mut self, mut bytes: &[u8]) {
        while let Some(next) = self.wanted.get(self.found.len()) {
            let ahead = usize::try_from(next - self.position).unwrap_or(usize::MAX);
            let Some((before, rest)) = bytes.split_at_checked(ahead) else { break };
            self.count(before);
            self.found.push((self.line, self.column));
            bytes = rest;
        }
        self.count(bytes);
    }

    fn count(&mut self, bytes: &[u8]) {
        self.position += bytes.len() as u64;
        let tail = match bytes.iter().rposition(|byte| *byte == b'\n') {
            Some(last) => {
                self.line += bytes.iter().filter(|byte| **byte == b'\n').count() as u64;
                self.column = 1;
                bytes.get(last + 1..).unwrap_or_default()
            }
            None => bytes,
        };
        // Bytes that continue a character of UTF-8 are no column of their own.
        self.column += tail.iter().filter(|byte| **byte & 0xC0 != 0x80).count() as u64;
    }
}

impl<R: Read> Read for Lines<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let read = self.inner.read(buf)?;
        self.pass(buf.get(..read).unwrap_or_default());
        Ok(read)
    }
}

/// Finds what stands at the positions, which ascend without repeating. A position that is not where a tag begins keeps
/// its line only for a fault, which has no tag; else the document is not the one that was checked, and a wrong line is
/// worse than none.
pub(crate) fn locate(input: impl Read, name: &str, wanted: &[u64], stop: &AtomicBool) -> Vec<Found> {
    let mut lines = Vec::new();
    let mut found = Vec::new();
    {
        let mut lines = Lines { inner: input, wanted, found: &mut lines, position: 0, line: 1, column: 1 };
        // The beginning is a place even if not one byte can be read.
        lines.pass(&[]);
        let mut xml = Xml::new(lines, stop);
        let mut open: Vec<(String, String)> = Vec::new();
        let mut depth = 0;
        loop {
            let at = xml.position();
            // Passed without a tag there.
            while wanted.get(found.len()).is_some_and(|next| *next < at) {
                found.push(Found::default());
            }
            let Some(next) = wanted.get(found.len()) else { break };
            let event = xml.next();
            // The place of a fault may lie before the end of the event that shows it.
            let faulty = matches!(event, Err(Fault::Unreadable(_)));
            if let Ok(Event::Start(tag, empty)) = &event {
                let mut here = Found::default();
                let read = attributes(tag, |key, value| match key {
                    "id" => value.clone_into(&mut here.id),
                    "ref" => value.clone_into(&mut here.reference),
                    "version" => here.version = Some(value.to_owned()),
                    "versionRef" => here.version_ref = Some(value.to_owned()),
                    _ => {}
                });
                if depth == open.len() {
                    open.push(Default::default());
                }
                if let Some((kind, id)) = open.get_mut(depth) {
                    kind.clear();
                    kind.push_str(tag.local_name().as_ref());
                    id.clone_from(&here.id);
                }
                if at == *next {
                    match read {
                        Ok(()) => here.place.tag = show_tag(tag, *empty),
                        // The fault is in the tag itself.
                        Err(_) => {
                            here = Found { place: Place { line: 1, ..Place::default() }, ..Found::default() }
                        }
                    }
                    here.place.object = object(&open, depth + 1);
                    found.push(here);
                }
                depth += usize::from(!empty);
            } else if let Ok(Event::End) = &event {
                depth = depth.saturating_sub(1);
            }
            if faulty || matches!(event, Ok(Event::Eof) | Err(Fault::Stopped)) {
                let mut here = Found::default();
                here.place.object = object(&open, depth);
                here.place.line = u64::from(faulty);
                found.push(here);
                break;
            }
        }
    }
    found.resize_with(wanted.len(), Found::default);
    for (index, here) in found.iter_mut().enumerate() {
        name.clone_into(&mut here.place.document);
        if (here.place.line > 0 || !here.place.tag.is_empty())
            && let Some((line, column)) = lines.get(index)
        {
            here.place.line = *line;
            here.place.column = *column;
        } else {
            here.place.line = 0;
        }
    }
    found
}

/// The innermost of the open elements that has an identifier.
fn object(open: &[(String, String)], depth: usize) -> Option<String> {
    let (kind, id) = open.iter().take(depth).rev().find(|(_, id)| !id.is_empty())?;
    Some(format!("{kind} {}", shorten(id)))
}

/// The tag as written, on one line and not longer than a line of a report should be.
fn show_tag(content: &str, empty: bool) -> String {
    const LENGTH: usize = 197;
    let mut tag = String::from("<");
    for (index, word) in content.split_whitespace().take(LENGTH).enumerate() {
        if index > 0 {
            tag.push(' ');
        }
        tag.push_str(word);
        if tag.len() > LENGTH {
            break;
        }
    }
    if let Some((end, _)) = tag.char_indices().nth(LENGTH) {
        tag.truncate(end);
        tag.push('…');
    }
    tag.push_str(if empty { "/>" } else { ">" });
    tag
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)]
mod tests {
    use super::*;

    const DOCUMENT: &str = "<PublicationDelivery xmlns=\"http://www.netex.org.uk/netex\">\n <ä id=\"1\">é<Line\n  \
                            id=\"L\" version=\"2\"/></ä>\n</PublicationDelivery>";

    fn at(wanted: &[u64]) -> Vec<Found> {
        locate(DOCUMENT.as_bytes(), "a.xml", wanted, &AtomicBool::new(false))
    }

    #[test]
    fn a_tag_has_its_line_and_column() {
        let position = DOCUMENT.find("<Line").unwrap_or_default() as u64;
        let found = at(&[0, position]);
        assert_eq!((found[0].place.line, found[0].place.column), (1, 1));
        let place = &found[1].place;
        assert_eq!((place.line, place.column), (2, 13));
        assert_eq!(place.tag, "<Line id=\"L\" version=\"2\"/>");
        assert_eq!(place.object.as_deref(), Some("Line L"));
        assert_eq!((found[1].id.as_str(), found[1].version.as_deref()), ("L", Some("2")));
    }

    #[test]
    fn a_position_that_is_no_tag_has_no_line() {
        for position in [5, 70, 10_000] {
            let found = at(&[position]);
            assert_eq!((found.len(), found[0].place.line), (1, 0), "{position}");
            assert!(found[0].place.tag.is_empty());
        }
    }

    #[test]
    fn long_tags_are_cut() {
        let tag = show_tag(&format!("a x=\"{}\"", "é".repeat(500)), false);
        assert_eq!(tag.chars().count(), 199);
        assert!(tag.ends_with("…>"));
    }
}
