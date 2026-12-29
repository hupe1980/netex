//! A NeTEx element with its complete content.

use std::{
    fmt::{self, Write as _},
    sync::Arc,
};

use quick_xml::events::BytesStart;

use crate::{
    kinds::Kind,
    limits,
    xml::{Fault, attributes, shorten},
};

/// An XML element with its complete content.
///
/// Only comments, processing instructions and white space between elements are left out.
/// [`Display`](fmt::Display) writes XML that parses to the same element. Clones share the content and are cheap.
///
/// Paths are element names separated by `/`, such as `Centroid/Location/Latitude`.
///
/// ```no_run
/// use netex::Element;
///
/// for element in netex::read::<Element>("delivery.zip")? {
///     let element = element?;
///     if element.tag() == "Notice" {
///         println!("{:?}: {:?}", element.id(), element.value("Text"));
///     }
/// }
/// # Ok::<(), netex::Error>(())
/// ```
#[derive(Clone)]
pub struct Element {
    tree: Arc<Tree>,
    node: u32,
}

/// An object: all text in one buffer, and what it means in the order of the document.
#[derive(Clone)]
pub(crate) struct Tree {
    document: Arc<str>,
    frame: Option<Arc<Tree>>,
    content: Content,
}

#[derive(Clone, Default)]
struct Content {
    text: String,
    nodes: Vec<Node>,
}

#[derive(Clone, Copy)]
struct Node {
    what: What,
    /// Of an element or attribute, with its prefix.
    name: Span,
    /// Of an attribute or text.
    value: Span,
    /// The node behind this one and everything in it.
    end: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum What {
    Element,
    Attribute,
    Text,
}

#[derive(Clone, Copy, Default)]
struct Span {
    start: u32,
    end: u32,
}

/// An object while it is read. It is used again, so that its buffers grow once and not for every object.
#[derive(Default)]
pub(crate) struct Builder {
    content: Content,
    open: Vec<u32>,
    last: Last,
    /// Where names were kept lately. An object has few names, many times.
    names: Names,
}

#[derive(Clone, Copy)]
struct Names([Span; 64]);

impl Default for Names {
    fn default() -> Self {
        Self([Span::default(); 64])
    }
}

/// What was read last.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Last {
    /// The start tag of the innermost element.
    Start,
    /// Text of the innermost element, and whether nothing was before it.
    Text { first: bool },
    /// The end tag of an element in it.
    #[default]
    End,
}

impl Builder {
    pub(crate) fn start(&mut self, tag: &BytesStart<'_>) -> Result<(), Fault> {
        self.drop_blank();
        self.last = Last::Start;
        let name = self.names.keep(tag.name().as_ref(), &mut self.content)?;
        let node = self.content.push(What::Element, name, Span::default())?;
        self.open.push(node);
        let mut full = Ok(());
        attributes(tag, |key, value| {
            if full.is_ok() {
                full = self.names.keep(key, &mut self.content).and_then(|name| {
                    let value = self.content.keep(value)?;
                    self.content.push(What::Attribute, name, value).map(drop)
                });
            }
        })?;
        full
    }

    /// Text comes in parts around comments and character references.
    pub(crate) fn text(&mut self, text: &str) -> Result<(), Fault> {
        let value = self.content.keep(text)?;
        if matches!(self.last, Last::Text { .. }) {
            if let Some(node) = self.content.nodes.last_mut() {
                node.value.end = value.end;
            }
            return Ok(());
        }
        self.last = Last::Text { first: self.last == Last::Start };
        self.content.push(What::Text, Span::default(), value).map(drop)
    }

    /// Closes the innermost element. `true` if it was the last.
    pub(crate) fn end(&mut self) -> bool {
        // An element may hold a space and nothing else.
        if self.last != (Last::Text { first: true }) {
            self.drop_blank();
        }
        self.last = Last::End;
        let end = self.content.nodes.len() as u32;
        if let Some(node) = self.open.pop().and_then(|node| self.content.nodes.get_mut(node as usize)) {
            node.end = end;
        }
        self.open.is_empty()
    }

    /// Hands the object over and begins anew.
    pub(crate) fn finish(&mut self, document: &Arc<str>, frame: Option<Arc<Tree>>) -> Tree {
        // A copy is as large as its content; what was read into has room to spare.
        let content = self.content.clone();
        self.content.text.clear();
        self.content.nodes.clear();
        self.names = Names::default();
        Tree { document: document.clone(), frame, content }
    }

    /// White space beside an element means nothing.
    fn drop_blank(&mut self) {
        if matches!(self.last, Last::Text { .. })
            && let Some(node) = self.content.nodes.last()
            && self.content.show(node.value).chars().all(char::is_whitespace)
        {
            self.content.text.truncate(node.value.start as usize);
            self.content.nodes.pop();
        }
    }
}

impl Names {
    /// Adds a name, or finds it where it is already.
    fn keep(&mut self, name: &str, content: &mut Content) -> Result<Span, Fault> {
        let ends = (name.bytes().next().unwrap_or_default(), name.bytes().next_back().unwrap_or_default());
        let slot = (name.len() * 7 + usize::from(ends.0) * 3 + usize::from(ends.1)) % self.0.len();
        let Some(kept) = self.0.get_mut(slot) else { return content.keep(name) };
        if content.show(*kept) != name {
            *kept = content.keep(name)?;
        }
        Ok(*kept)
    }
}

impl Tree {
    pub(crate) fn element(self: Arc<Self>) -> Element {
        Element { tree: self, node: 0 }
    }

    /// Adds an element at the end of the outermost one.
    pub(crate) fn append(&mut self, other: &Tree) -> Result<(), Fault> {
        self.content.append(&other.content)
    }
}

impl Content {
    fn append(&mut self, other: &Self) -> Result<(), Fault> {
        let (text, nodes) = (self.text.len() as u32, self.nodes.len() as u32);
        self.text.push_str(&other.text);
        let moved = |span: Span| Span { start: span.start + text, end: span.end + text };
        self.check()?;
        self.nodes.extend(other.nodes.iter().map(|node| Node {
            what: node.what,
            name: moved(node.name),
            value: moved(node.value),
            end: node.end + nodes,
        }));
        let end = self.nodes.len() as u32;
        if let Some(root) = self.nodes.first_mut() {
            root.end = end;
        }
        self.check()
    }

    /// The limits are far below what a number of 32 bits holds, so that no position overflows.
    fn check(&self) -> Result<(), Fault> {
        if self.text.len() > limits::OBJECT_BYTES {
            let limit = limits::OBJECT_BYTES >> 20;
            return Err(Fault::Unreadable(format!("one object holds more than {limit} MiB of text")));
        }
        if self.nodes.len() > limits::OBJECT_NODES {
            let limit = limits::OBJECT_NODES;
            let reason = format!("one object holds more than {limit} elements, attributes and texts");
            return Err(Fault::Unreadable(reason));
        }
        Ok(())
    }

    fn keep(&mut self, text: &str) -> Result<Span, Fault> {
        let start = self.text.len() as u32;
        self.text.push_str(text);
        self.check()?;
        Ok(Span { start, end: self.text.len() as u32 })
    }

    fn push(&mut self, what: What, name: Span, value: Span) -> Result<u32, Fault> {
        let node = self.nodes.len() as u32;
        self.nodes.push(Node { what, name, value, end: node + 1 });
        self.check()?;
        Ok(node)
    }

    fn show(&self, span: Span) -> &str {
        self.text.get(span.start as usize..span.end as usize).unwrap_or_default()
    }

    fn node(&self, node: u32) -> Option<&Node> {
        self.nodes.get(node as usize)
    }

    /// Attributes, texts and elements directly in an element.
    fn inside(&self, node: u32) -> impl Iterator<Item = (u32, &Node)> {
        let end = self.node(node).map_or(0, |node| node.end);
        let mut next = node + 1;
        std::iter::from_fn(move || {
            let at = next;
            let node = self.node(at).filter(|_| at < end)?;
            next = node.end;
            Some((at, node))
        })
    }

    fn elements(&self, node: u32) -> impl Iterator<Item = (u32, &Node)> {
        self.inside(node).filter(|(_, node)| node.what == What::Element)
    }

    fn attribute(&self, node: u32, name: &str) -> Option<&str> {
        self.inside(node)
            .take_while(|(_, node)| node.what == What::Attribute)
            .find(|(_, node)| self.show(node.name) == name)
            .map(|(_, node)| self.show(node.value))
    }

    fn text(&self, node: u32) -> &str {
        let text = self.inside(node).find(|(_, node)| node.what == What::Text);
        text.map_or("", |(_, node)| self.show(node.value).trim())
    }

    /// Calls a function for what a path leads to, in the order of the document, until it gives something.
    fn walk<T>(&self, node: u32, path: &str, each: &mut impl FnMut(u32) -> Option<T>) -> Option<T> {
        let (name, rest) = path.split_once('/').map_or((path, None), |(name, rest)| (name, Some(rest)));
        self.elements(node).filter(|(_, node)| local(self.show(node.name)) == name).find_map(|(at, _)| {
            match rest {
                Some(rest) => self.walk(at, rest, each),
                None => each(at),
            }
        })
    }

    fn first(&self, node: u32, path: &str) -> Option<u32> {
        self.walk(node, path, &mut Some)
    }

    fn write(&self, node: u32, out: &mut impl fmt::Write) -> fmt::Result {
        let Some(of) = self.node(node) else { return Ok(()) };
        let name = self.show(of.name);
        write!(out, "<{name}")?;
        let mut open = true;
        for (at, inner) in self.inside(node) {
            if inner.what == What::Attribute {
                write!(out, " {}=\"", self.show(inner.name))?;
                escape(self.show(inner.value), true, out)?;
                out.write_char('"')?;
                continue;
            }
            if open {
                out.write_char('>')?;
                open = false;
            }
            match inner.what {
                What::Text => escape(self.show(inner.value), false, out)?,
                _ => self.write(at, out)?,
            }
        }
        if open { out.write_str("/>") } else { write!(out, "</{name}>") }
    }
}

/// Text as XML. Line breaks and tabs in an attribute and `\r` anywhere would be read as something else.
fn escape(text: &str, attribute: bool, out: &mut impl fmt::Write) -> fmt::Result {
    let special =
        |c: char| matches!(c, '<' | '>' | '&' | '\r') || attribute && matches!(c, '"' | '\n' | '\t');
    let mut rest = text;
    while let Some((before, found)) = rest.find(special).and_then(|at| rest.split_at_checked(at)) {
        out.write_str(before)?;
        let mut characters = found.chars();
        match characters.next() {
            Some('<') => out.write_str("&lt;")?,
            Some('>') => out.write_str("&gt;")?,
            Some('&') => out.write_str("&amp;")?,
            Some('"') => out.write_str("&quot;")?,
            Some(character) => write!(out, "&#{};", u32::from(character))?,
            None => {}
        }
        rest = characters.as_str();
    }
    out.write_str(rest)
}

fn local(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, local)| local)
}

impl Element {
    /// The name of the element, such as `ServiceJourney`, without a namespace prefix.
    pub fn tag(&self) -> &str {
        local(self.tree.content.node(self.node).map_or("", |node| self.tree.content.show(node.name)))
    }

    /// The name of the document it comes from.
    pub fn document(&self) -> &str {
        &self.tree.document
    }

    /// The surrounding frame with its own properties: attributes, validity, and defaults such as the time zone. For the
    /// outermost frame this is the `PublicationDelivery`.
    ///
    /// It contains the properties that precede the object in the document, but not the objects of the frame.
    pub fn frame(&self) -> Option<Element> {
        self.tree.frame.clone().map(Tree::element)
    }

    /// The attribute `id`.
    pub fn id(&self) -> Option<&str> {
        self.attribute("id")
    }

    /// The attribute `version`.
    pub fn version(&self) -> Option<&str> {
        self.attribute("version")
    }

    /// An attribute.
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.tree.content.attribute(self.node, name)
    }

    /// Names and values of all attributes, as written.
    pub fn attributes(&self) -> impl Iterator<Item = (&str, &str)> {
        self.tree
            .content
            .inside(self.node)
            .take_while(|(_, node)| node.what == What::Attribute)
            .map(|(_, node)| (self.tree.content.show(node.name), self.tree.content.show(node.value)))
    }

    /// The text of the element up to its first child element, trimmed. Empty if there is none.
    pub fn text(&self) -> &str {
        self.tree.content.text(self.node)
    }

    /// The child elements.
    pub fn children(&self) -> impl Iterator<Item = Element> {
        self.tree.content.elements(self.node).map(|(node, _)| self.at(node))
    }

    /// The first element at a path.
    pub fn child(&self, path: &str) -> Option<Element> {
        self.tree.content.first(self.node, path).map(|node| self.at(node))
    }

    /// Every element at a path.
    pub fn all(&self, path: &str) -> Vec<Element> {
        let mut found = Vec::new();
        self.tree.content.walk(self.node, path, &mut |node| {
            found.push(self.at(node));
            None::<()>
        });
        found
    }

    /// The text of the first element at a path; `None` if there is no such element.
    ///
    /// ```no_run
    /// # for line in netex::read::<netex::Line>("delivery.zip")? { let line = line?;
    /// let zone = line.frame().and_then(|frame| {
    ///     frame.frame()?.value("FrameDefaults/DefaultLocale/TimeZone").map(str::to_owned)
    /// });
    /// # }
    /// # Ok::<(), netex::Error>(())
    /// ```
    pub fn value(&self, path: &str) -> Option<&str> {
        self.tree.content.first(self.node, path).map(|node| self.tree.content.text(node))
    }

    /// The identifier in the attribute `ref` of the first element at a path.
    pub fn reference(&self, path: &str) -> Option<&str> {
        self.tree.content.attribute(self.tree.content.first(self.node, path)?, "ref")
    }

    /// The identifiers in the attribute `ref` of all elements at a path.
    pub fn references(&self, path: &str) -> Vec<&str> {
        let mut found = Vec::new();
        self.tree.content.walk(self.node, path, &mut |node| {
            found.extend(self.tree.content.attribute(node, "ref"));
            None::<()>
        });
        found
    }

    /// The element as a typed object, if it is of that kind.
    ///
    /// ```no_run
    /// use netex::{Line, Read, ServiceJourney};
    ///
    /// for element in Read::new().only(["Line", "ServiceJourney"]).open("delivery.zip")? {
    ///     let element = element?;
    ///     if let Some(line) = element.to::<Line>() {
    ///         println!("{:?}", line.public_code());
    ///     } else if let Some(journey) = element.to::<ServiceJourney>() {
    ///         println!("{} stops", journey.times()?.len());
    ///     }
    /// }
    /// # Ok::<(), netex::Error>(())
    /// ```
    pub fn to<K: Kind>(&self) -> Option<K> {
        K::from_element(self)
    }

    /// Kind and identifier, for a message.
    pub(crate) fn label(&self) -> String {
        self.id().map_or_else(|| self.tag().to_owned(), |id| format!("{} {}", self.tag(), shorten(id)))
    }

    pub(crate) fn document_name(&self) -> Arc<str> {
        self.tree.document.clone()
    }

    /// Bytes the object takes, about.
    pub(crate) fn size(&self) -> usize {
        size_of::<Tree>() + self.tree.content.text.len() + self.tree.content.nodes.len() * size_of::<Node>()
    }

    fn at(&self, node: u32) -> Element {
        Element { tree: self.tree.clone(), node }
    }
}

/// XML, on one line.
impl fmt::Display for Element {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.tree.content.write(self.node, f)
    }
}

impl fmt::Debug for Element {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<{}", self.tag())?;
        for key in ["id", "version", "ref"] {
            if let Some(value) = self.attribute(key) {
                write!(f, " {key}={value:?}")?;
            }
        }
        f.write_char('>')
    }
}
