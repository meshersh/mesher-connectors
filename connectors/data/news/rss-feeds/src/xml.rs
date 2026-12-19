// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! A forgiving XML reader: real feeds are often malformed (end tags that do
//! not match, a bare `&`, HTML entities XML does not define, unquoted
//! attributes), so it never fails. It reads what it can into a tree, closes
//! what is left open, keeps an unknown entity as written and resolves
//! namespace prefixes, with the usual feed prefixes (`dc`, `content`,
//! `media`, …) known even when a feed forgets to declare them.
//!
//! The same tokenizer reads HTML (for autodiscovery and for the text of an
//! item's HTML), which is why it is lenient about names and attributes.

use std::fmt::Write as _;

/// The XML namespace, bound to `xml` without a declaration.
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

/// Prefixes a feed may use without declaring them, and what they stand for.
const KNOWN_PREFIXES: [(&str, &str); 9] = [
    ("atom", crate::feed::ATOM),
    ("content", crate::feed::CONTENT),
    ("dc", crate::feed::DC),
    ("fh", crate::feed::HISTORY),
    ("itunes", crate::feed::ITUNES),
    ("media", crate::feed::MEDIA),
    ("rdf", crate::feed::RDF),
    ("xhtml", crate::feed::XHTML),
    ("xml", XML_NS),
];

/// One piece of markup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Token<'a> {
    /// A start tag, with its attributes as written (values unescaped);
    /// `empty` for `<x/>`.
    Start {
        name: &'a str,
        attrs: Vec<(&'a str, String)>,
        empty: bool,
    },
    /// An end tag.
    End(&'a str),
    /// Text, unescaped (CDATA as written).
    Text(String),
}

/// The tokens of `input`. Comments, processing instructions and
/// declarations are skipped; a `<` that starts no tag is text.
pub(crate) fn tokens(input: &str) -> Vec<Token<'_>> {
    let mut out = Vec::new();
    let mut rest = input;
    while let Some(at) = rest.find('<') {
        push_text(&mut out, &rest[..at]);
        let markup = &rest[at..];
        rest = if let Some(body) = markup.strip_prefix("<!--") {
            until(body, "-->").1
        } else if let Some(body) = markup.strip_prefix("<![CDATA[") {
            let (text, next) = until(body, "]]>");
            out.push(Token::Text(text.to_owned()));
            next
        } else if let Some(body) = markup.strip_prefix("<?") {
            until(body, "?>").1
        } else if let Some(body) = markup.strip_prefix("<!") {
            declaration(body)
        } else if let Some(body) = markup.strip_prefix("</") {
            let (name, next) = until(body, ">");
            out.push(Token::End(name.trim()));
            next
        } else if let Some((token, next)) = tag(&markup[1..]) {
            out.push(token);
            next
        } else {
            push_text(&mut out, "<");
            &markup[1..]
        };
    }
    push_text(&mut out, rest);
    out
}

fn push_text(out: &mut Vec<Token<'_>>, text: &str) {
    if !text.is_empty() {
        out.push(Token::Text(unescape(text)));
    }
}

/// What comes before `end` in `text` and what follows it; all of `text`
/// when `end` never comes.
fn until<'a>(text: &'a str, end: &str) -> (&'a str, &'a str) {
    match text.find(end) {
        Some(at) => (&text[..at], &text[at + end.len()..]),
        None => (text, ""),
    }
}

/// What follows a `<!…>` declaration: a `>` inside its `[…]` (a DOCTYPE's
/// internal subset) does not end it.
fn declaration(body: &str) -> &str {
    let mut depth = 0_i32;
    for (at, c) in body.char_indices() {
        match c {
            '[' => depth += 1,
            ']' => depth -= 1,
            '>' if depth <= 0 => return &body[at + 1..],
            _ => {}
        }
    }
    ""
}

/// A start tag at `body` (just after its `<`) and what follows it; `None`
/// when no name starts there.
fn tag(body: &str) -> Option<(Token<'_>, &str)> {
    let end = body
        .find(|c: char| c.is_whitespace() || c == '/' || c == '>')
        .unwrap_or(body.len());
    let name = &body[..end];
    if !name.starts_with(|c: char| c.is_alphabetic() || c == '_' || c == ':') {
        return None;
    }
    let mut rest = &body[end..];
    let mut attrs = Vec::new();
    loop {
        rest = rest.trim_start();
        if let Some(next) = rest.strip_prefix("/>") {
            return Some((
                Token::Start {
                    name,
                    attrs,
                    empty: true,
                },
                next,
            ));
        }
        if let Some(next) = rest.strip_prefix('>') {
            return Some((
                Token::Start {
                    name,
                    attrs,
                    empty: false,
                },
                next,
            ));
        }
        let Some(first) = rest.chars().next() else {
            return Some((
                Token::Start {
                    name,
                    attrs,
                    empty: false,
                },
                rest,
            ));
        };
        let stop = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '=' | '>' | '/'))
            .unwrap_or(rest.len());
        if stop == 0 {
            // A stray `/` or `=`: skip it.
            rest = &rest[first.len_utf8()..];
            continue;
        }
        let key = &rest[..stop];
        rest = rest[stop..].trim_start();
        let value = match rest.strip_prefix('=') {
            Some(next) => {
                let (raw, after) = attribute_value(next.trim_start());
                rest = after;
                unescape(raw)
            }
            None => String::new(),
        };
        attrs.push((key, value));
    }
}

/// An attribute's value at `text`, quoted or not, and what follows it.
fn attribute_value(text: &str) -> (&str, &str) {
    for quote in ['"', '\''] {
        if let Some(body) = text.strip_prefix(quote) {
            return until(body, if quote == '"' { "\"" } else { "'" });
        }
    }
    let end = text
        .find(|c: char| c.is_whitespace() || c == '>')
        .unwrap_or(text.len());
    (&text[..end], &text[end..])
}

/// An element of the tree.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Element {
    /// The namespace URI, empty for none (an undeclared, unknown prefix
    /// stands for itself).
    pub(crate) ns: String,
    /// The local name.
    pub(crate) name: String,
    /// The name as written, prefix and all.
    qname: String,
    /// The attributes by local name (`xml:base` is `base`), namespace
    /// declarations left out.
    attrs: Vec<(String, String)>,
    /// Elements and text, in order.
    children: Vec<Node>,
}

/// A child of an element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Node {
    /// An element.
    Element(Element),
    /// Text.
    Text(String),
}

/// An open element and the prefixes it declares.
struct Open {
    element: Element,
    scope: Vec<(String, String)>,
}

/// A tree being read: what the document holds and the elements still open.
#[derive(Default)]
struct Tree {
    document: Vec<Node>,
    open: Vec<Open>,
}

impl Tree {
    /// Adds `node` to the innermost open element.
    fn push(&mut self, node: Node) {
        match self.open.last_mut() {
            Some(open) => open.element.children.push(node),
            None => self.document.push(node),
        }
    }

    /// Closes the open elements from the `at`th on.
    fn close_from(&mut self, at: usize) {
        let mut closed = self.open.split_off(at);
        while let Some(open) = closed.pop() {
            let node = Node::Element(open.element);
            match closed.last_mut() {
                Some(parent) => parent.element.children.push(node),
                None => self.push(node),
            }
        }
    }
}

/// The root element of `input`; `None` when it has none.
pub(crate) fn parse(input: &str) -> Option<Element> {
    let mut tree = Tree::default();
    for token in tokens(input) {
        match token {
            Token::Start { name, attrs, empty } => {
                let open = open(&tree.open, name, attrs);
                if empty {
                    tree.push(Node::Element(open.element));
                } else {
                    tree.open.push(open);
                }
            }
            Token::End(name) => {
                if let Some(at) = tree
                    .open
                    .iter()
                    .rposition(|open| open.element.qname == name)
                {
                    tree.close_from(at);
                }
            }
            Token::Text(text) => tree.push(Node::Text(text)),
        }
    }
    tree.close_from(0);
    tree.document.into_iter().find_map(element)
}

/// The element a start tag opens, its prefix resolved in `stack`.
fn open(stack: &[Open], qname: &str, attrs: Vec<(&str, String)>) -> Open {
    let mut scope = Vec::new();
    let mut kept = Vec::new();
    for (key, value) in attrs {
        if key == "xmlns" {
            scope.push((String::new(), value));
        } else if let Some(prefix) = key.strip_prefix("xmlns:") {
            scope.push((prefix.to_owned(), value));
        } else {
            kept.push((local(key).to_owned(), value));
        }
    }
    let (prefix, name) = match qname.split_once(':') {
        Some((prefix, name)) => (prefix, name),
        None => ("", qname),
    };
    let ns = scope
        .iter()
        .chain(stack.iter().rev().flat_map(|open| open.scope.iter()))
        .find(|(declared, _)| declared == prefix)
        .map(|(_, uri)| uri.clone())
        .or_else(|| {
            KNOWN_PREFIXES
                .iter()
                .find(|(known, _)| *known == prefix)
                .map(|(_, uri)| (*uri).to_owned())
        })
        .unwrap_or_else(|| prefix.to_owned());
    Open {
        element: Element {
            ns,
            name: name.to_owned(),
            qname: qname.to_owned(),
            attrs: kept,
            children: Vec::new(),
        },
        scope,
    }
}

/// `name` without its prefix.
fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or_default()
}

fn element(node: Node) -> Option<Element> {
    match node {
        Node::Element(element) => Some(element),
        Node::Text(_) => None,
    }
}

impl Element {
    /// The value of attribute `name` (its local name, any case).
    pub(crate) fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.trim())
    }

    /// Whether this element is `name` in one of `namespaces`.
    pub(crate) fn is(&self, namespaces: &[&str], name: &str) -> bool {
        self.name == name && namespaces.contains(&self.ns.as_str())
    }

    /// The child elements.
    pub(crate) fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            Node::Text(_) => None,
        })
    }

    /// The child elements named `name` in one of `namespaces`.
    pub(crate) fn all<'a>(
        &'a self,
        namespaces: &'a [&'a str],
        name: &'a str,
    ) -> impl Iterator<Item = &'a Element> {
        self.elements()
            .filter(move |element| element.is(namespaces, name))
    }

    /// The first child element named `name` in one of `namespaces`.
    pub(crate) fn find(&self, namespaces: &[&str], name: &str) -> Option<&Element> {
        self.elements().find(|element| element.is(namespaces, name))
    }

    /// The text of the element and its descendants.
    pub(crate) fn text(&self) -> String {
        let mut out = String::new();
        self.collect_text(&mut out);
        out
    }

    fn collect_text(&self, out: &mut String) {
        for node in &self.children {
            match node {
                Node::Element(element) => element.collect_text(out),
                Node::Text(text) => out.push_str(text),
            }
        }
    }

    /// What the element holds, written back as markup (the inside of an
    /// Atom `xhtml` text), with local names.
    pub(crate) fn markup(&self) -> String {
        let mut out = String::new();
        for node in &self.children {
            write_node(node, &mut out);
        }
        out
    }
}

fn write_node(node: &Node, out: &mut String) {
    match node {
        Node::Text(text) => out.push_str(&escape(text)),
        Node::Element(element) => {
            out.push('<');
            out.push_str(&element.name);
            for (key, value) in &element.attrs {
                let _ = write!(out, " {key}=\"{}\"", escape(value).replace('"', "&quot;"));
            }
            out.push('>');
            for child in &element.children {
                write_node(child, out);
            }
            let _ = write!(out, "</{}>", element.name);
        }
    }
}

/// `text` with `&`, `<` and `>` escaped.
pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// `text` with its character and entity references replaced: XML's five,
/// HTML's named ones that feeds use, and numeric ones. A reference that
/// names nothing stays as written.
pub(crate) fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some((c, used)) = reference(rest) {
            out.push(c);
            rest = &rest[used..];
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

/// The character the reference at the start of `text` (`&…;`) stands for,
/// and its length.
fn reference(text: &str) -> Option<(char, usize)> {
    let end = text.get(..34).unwrap_or(text).find(';')?;
    let name = &text[1..end];
    let c = match name.strip_prefix('#') {
        Some(number) => {
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)?
        }
        None => entity(name)?,
    };
    Some((c, end + 1))
}

/// HTML's Latin-1 entities, U+00A0 to U+00FF in order.
const LATIN1: [&str; 96] = [
    "nbsp", "iexcl", "cent", "pound", "curren", "yen", "brvbar", "sect", "uml", "copy", "ordf",
    "laquo", "not", "shy", "reg", "macr", "deg", "plusmn", "sup2", "sup3", "acute", "micro",
    "para", "middot", "cedil", "sup1", "ordm", "raquo", "frac14", "frac12", "frac34", "iquest",
    "Agrave", "Aacute", "Acirc", "Atilde", "Auml", "Aring", "AElig", "Ccedil", "Egrave", "Eacute",
    "Ecirc", "Euml", "Igrave", "Iacute", "Icirc", "Iuml", "ETH", "Ntilde", "Ograve", "Oacute",
    "Ocirc", "Otilde", "Ouml", "times", "Oslash", "Ugrave", "Uacute", "Ucirc", "Uuml", "Yacute",
    "THORN", "szlig", "agrave", "aacute", "acirc", "atilde", "auml", "aring", "aelig", "ccedil",
    "egrave", "eacute", "ecirc", "euml", "igrave", "iacute", "icirc", "iuml", "eth", "ntilde",
    "ograve", "oacute", "ocirc", "otilde", "ouml", "divide", "oslash", "ugrave", "uacute", "ucirc",
    "uuml", "yacute", "thorn", "yuml",
];

/// The other named entities feeds use.
const OTHERS: [(&str, char); 37] = [
    ("amp", '&'),
    ("lt", '<'),
    ("gt", '>'),
    ("quot", '"'),
    ("apos", '\''),
    ("OElig", 'Œ'),
    ("oelig", 'œ'),
    ("Scaron", 'Š'),
    ("scaron", 'š'),
    ("Yuml", 'Ÿ'),
    ("fnof", 'ƒ'),
    ("circ", 'ˆ'),
    ("tilde", '˜'),
    ("ensp", '\u{2002}'),
    ("emsp", '\u{2003}'),
    ("thinsp", '\u{2009}'),
    ("zwnj", '\u{200C}'),
    ("zwj", '\u{200D}'),
    ("lrm", '\u{200E}'),
    ("rlm", '\u{200F}'),
    ("ndash", '–'),
    ("mdash", '—'),
    ("lsquo", '‘'),
    ("rsquo", '’'),
    ("sbquo", '‚'),
    ("ldquo", '“'),
    ("rdquo", '”'),
    ("bdquo", '„'),
    ("dagger", '†'),
    ("Dagger", '‡'),
    ("bull", '•'),
    ("hellip", '…'),
    ("permil", '‰'),
    ("lsaquo", '‹'),
    ("rsaquo", '›'),
    ("euro", '€'),
    ("trade", '™'),
];

fn entity(name: &str) -> Option<char> {
    if let Some(at) = LATIN1.iter().position(|known| *known == name) {
        return u32::try_from(at)
            .ok()
            .and_then(|at| char::from_u32(0xA0 + at));
    }
    OTHERS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, c)| *c)
}
