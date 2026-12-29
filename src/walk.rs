//! One document as a stream of objects.

use std::{
    io::Read,
    sync::{Arc, atomic::AtomicBool},
};

use crate::{
    element::{Builder, Element, Tree},
    xml::{Event, Fault, Xml, lines},
};

/// What describes a frame, though its name is that of a list.
const ABOUT_FRAME: [&str; 5] = ["alternativeTexts", "Extensions", "keyList", "prerequisites", "privateCodes"];

/// An open element around objects.
enum Around {
    /// A frame, a service calendar, or the whole document, with what it states about itself so far.
    Frame(Arc<Tree>),
    /// A list of objects or frames.
    List,
    /// Something that was not asked for.
    Skipped,
}

/// Reads one document and gives its objects to `each`, which can end the reading. An `Err` is where and why the document
/// cannot be read further.
pub(crate) fn walk(
    input: impl Read,
    document: &Arc<str>,
    only: Option<&[String]>,
    stop: &AtomicBool,
    mut each: impl FnMut(Element) -> bool,
) -> Result<(), (u64, Fault)> {
    let mut xml = Xml::new(input, stop);
    let mut around: Vec<Around> = Vec::new();
    // While an object is read: whether it describes the frame.
    let mut building = None;
    let mut builder = Builder::default();
    let mut began = 0;
    let wanted = |name: &str| only.is_none_or(|only| only.iter().any(|only| only == name));
    loop {
        let position = xml.position();
        let at = move |fault| (position, fault);
        let ended = match xml.next().map_err(at)? {
            Event::Start(tag, empty) => {
                if building.is_none() {
                    let name = tag.local_name();
                    let name = name.as_ref();
                    let new = match around.last() {
                        None => Some(Around::Frame(head(document, None, &tag).map_err(at)?)),
                        Some(Around::Skipped) => {
                            building = wanted(name).then_some(false);
                            Some(Around::Skipped)
                        }
                        Some(_) if is_frame(name) => {
                            Some(Around::Frame(head(document, frame(&around), &tag).map_err(at)?))
                        }
                        Some(Around::Frame(_)) if is_about(name, &tag).map_err(at)? => {
                            building = Some(true);
                            None
                        }
                        Some(Around::Frame(_)) if name.starts_with(|c: char| c.is_ascii_lowercase()) => {
                            Some(Around::List)
                        }
                        Some(_) => {
                            building = wanted(name).then_some(false);
                            Some(Around::Skipped)
                        }
                    };
                    began = position;
                    if building.is_none() {
                        if !empty {
                            around.extend(new);
                            continue;
                        }
                        // An empty frame is still one.
                        if let Some(Around::Frame(frame)) = new {
                            let element = frame.element();
                            if wanted(element.tag()) && !each(element) {
                                return Ok(());
                            }
                        }
                        continue;
                    }
                }
                // Too large is the object, not the tag that made it so.
                builder.start(&tag).map_err(|fault| (began, fault))?;
                empty && builder.end()
            }
            Event::Text(text) => {
                if building.is_some() {
                    builder.text(&lines(&text)).map_err(|fault| (began, fault))?;
                }
                false
            }
            Event::Reference(text) => {
                if building.is_some() {
                    builder.text(&text).map_err(|fault| (began, fault))?;
                }
                false
            }
            Event::End => match building {
                Some(_) => builder.end(),
                None => {
                    if let Some(Around::Frame(frame)) = around.pop() {
                        let element = frame.element();
                        if wanted(element.tag()) && !each(element) {
                            return Ok(());
                        }
                    }
                    false
                }
            },
            Event::Other => false,
            Event::Eof => return Ok(()),
        };
        if ended && let Some(about) = building.take() {
            let tree = builder.finish(document, frame(&around));
            if about && let Some(Around::Frame(frame)) = around.last_mut() {
                // Objects already handed out keep the frame as it was.
                Arc::make_mut(frame).append(&tree).map_err(at)?;
                if only.is_none() {
                    continue;
                }
            }
            let element = Arc::new(tree).element();
            if wanted(element.tag()) && !each(element) {
                return Ok(());
            }
        }
    }
}

/// The innermost frame.
fn frame(around: &[Around]) -> Option<Arc<Tree>> {
    around.iter().rev().find_map(|around| match around {
        Around::Frame(frame) => Some(frame.clone()),
        _ => None,
    })
}

/// A frame before anything in it was read.
fn head(
    document: &Arc<str>,
    frame: Option<Arc<Tree>>,
    tag: &quick_xml::events::BytesStart<'_>,
) -> Result<Arc<Tree>, Fault> {
    let mut builder = Builder::default();
    builder.start(tag)?;
    builder.end();
    Ok(Arc::new(builder.finish(document, frame)))
}

/// Whether objects stand in lists inside of it. The calendar is no frame by its name, but many deliveries keep all their
/// days in one.
fn is_frame(name: &str) -> bool {
    name.ends_with("Frame") && name != "TypeOfFrame" || name == "ServiceCalendar"
}

/// Whether an element directly in a frame says something about the frame. Objects have an identifier.
fn is_about(name: &str, tag: &quick_xml::events::BytesStart<'_>) -> Result<bool, Fault> {
    if ABOUT_FRAME.contains(&name) {
        return Ok(true);
    }
    if name.starts_with(|c: char| c.is_ascii_lowercase()) {
        return Ok(false);
    }
    let mut identified = false;
    crate::xml::attributes(tag, |key, _| identified |= key == "id")?;
    Ok(!identified || name == "ValidBetween")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits;

    fn reason(content: &str) -> Option<(u64, String)> {
        let document = format!("<PublicationDelivery xmlns='http://www.netex.org.uk/netex'>{content}");
        match walk(document.as_bytes(), &"a.xml".into(), None, &AtomicBool::new(false), |_| true) {
            Err((at, Fault::Unreadable(reason))) => Some((at, reason)),
            _ => None,
        }
    }

    #[test]
    fn an_object_ends_at_its_limits() {
        let (at, many) =
            reason(&format!("<ServiceFrame><lines><Line>{}", "<a/>".repeat(limits::OBJECT_NODES)))
                .unwrap_or_default();
        assert_eq!((at, many.contains("more than 1000 elements")), (80, true), "{many}");
        let text = "x".repeat(1 << 20);
        let (_, long) = reason(&format!("<ServiceFrame><lines><Line>{}", format!("{text}<a/>").repeat(65)))
            .unwrap_or_default();
        assert!(long.contains("64 MiB of text"), "{long}");
    }

    #[test]
    fn what_a_frame_says_about_itself_has_the_same_limit() {
        let about = "<TypeOfFrameRef ref='x'/>".repeat(limits::OBJECT_NODES);
        let (_, many) = reason(&format!("<ServiceFrame>{about}")).unwrap_or_default();
        assert!(many.contains("more than 1000 elements"), "{many}");
    }
}
