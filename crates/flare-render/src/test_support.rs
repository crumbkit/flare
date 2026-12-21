//! Fixtures and an HTML reader that the unit tests share.

use flare_core::{
    Blob, ContentFormat, FieldName, Page, PageContent, PageName, Record, RecordBody, RecordPath,
    RecordType, Sample, Slot, SlotName, Slots,
};
use html5ever::tokenizer::states::RawKind;
use html5ever::tokenizer::{
    BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use std::cell::RefCell;

/// The task type the fixtures use.
pub(crate) const TASK: &str = "tasks/task/v2";

/// A blob of 40 copies of `digit`.
pub(crate) fn blob(digit: char) -> Blob {
    Blob::try_from(digit.to_string().repeat(40).as_str()).unwrap()
}

/// A record of type `TASK` at `path` with blob `digit` and `body`.
pub(crate) fn record(path: &str, digit: char, body: &str) -> Record {
    Record::new(
        RecordPath::try_from(path).unwrap(),
        RecordType::try_from(TASK).unwrap(),
        blob(digit),
        RecordBody::try_from(body).unwrap(),
    )
}

/// A slot of type `TASK` that lets a form edit `editable`.
pub(crate) fn slot(name: &str, editable: &[&str], sample: Option<&str>) -> Slot {
    Slot::new(
        SlotName::try_from(name).unwrap(),
        RecordType::try_from(TASK).unwrap(),
        editable
            .iter()
            .map(|field| FieldName::try_from(*field).unwrap())
            .collect(),
        sample.map(|body| {
            Sample::new(
                RecordType::try_from(TASK).unwrap(),
                RecordBody::try_from(body).unwrap(),
            )
        }),
    )
    .unwrap()
}

/// An HTML page with `template` and `slots`.
pub(crate) fn html_page(template: &str, slots: Vec<Slot>) -> Page {
    Page::new(
        PageName::try_from("task-card").unwrap(),
        PageContent::new(ContentFormat::Html, template).unwrap(),
        Slots::new(slots).unwrap(),
    )
}

/// A Markdown page with `text` and no slot.
pub(crate) fn markdown_page(text: &str) -> Page {
    Page::new(
        PageName::try_from("notes").unwrap(),
        PageContent::new(ContentFormat::Markdown, text).unwrap(),
        Slots::new(Vec::new()).unwrap(),
    )
}

/// The slot name `name`.
pub(crate) fn slot_name(name: &str) -> SlotName {
    SlotName::try_from(name).unwrap()
}

/// One token of HTML as a browser's tokenizer reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Tok {
    Start {
        name: String,
        attributes: Vec<(String, String)>,
    },
    End {
        name: String,
    },
    Text(String),
    Comment(String),
    Doctype,
}

struct Sink(RefCell<Vec<Tok>>);

impl TokenSink for Sink {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        let mut tokens = self.0.borrow_mut();
        match token {
            Token::TagToken(tag) => {
                let name = tag.name.to_string();
                if tag.kind == TagKind::EndTag {
                    tokens.push(Tok::End { name });
                    return TokenSinkResult::Continue;
                }
                let attributes = tag
                    .attrs
                    .iter()
                    .map(|attribute| {
                        (
                            attribute.name.local.to_string(),
                            attribute.value.to_string(),
                        )
                    })
                    .collect();
                tokens.push(Tok::Start {
                    name: name.clone(),
                    attributes,
                });
                // The tree builder switches the tokenizer for these elements
                // in HTML content; the sink does the same.
                match name.as_str() {
                    "style" | "xmp" | "iframe" | "noembed" | "noframes" => {
                        return TokenSinkResult::RawData(RawKind::Rawtext);
                    }
                    "title" | "textarea" => return TokenSinkResult::RawData(RawKind::Rcdata),
                    "script" => return TokenSinkResult::RawData(RawKind::ScriptData),
                    "plaintext" => return TokenSinkResult::Plaintext,
                    _ => {}
                }
            }
            Token::CharacterTokens(text) => match tokens.last_mut() {
                Some(Tok::Text(previous)) => previous.push_str(&text),
                _ => tokens.push(Tok::Text(text.to_string())),
            },
            Token::NullCharacterToken => tokens.push(Tok::Text("\0".to_owned())),
            Token::CommentToken(text) => tokens.push(Tok::Comment(text.to_string())),
            Token::DoctypeToken(_) => tokens.push(Tok::Doctype),
            Token::EOFToken | Token::ParseError(_) => {}
        }
        TokenSinkResult::Continue
    }
}

/// The tokens of `html`, with adjacent text joined.
pub(crate) fn tokens(html: &str) -> Vec<Tok> {
    let tokenizer = Tokenizer::new(Sink(RefCell::new(Vec::new())), TokenizerOpts::default());
    let input = BufferQueue::default();
    input.push_back(html.into());
    let _ = tokenizer.feed(&input);
    tokenizer.end();
    tokenizer.sink.0.take()
}

/// The start tags of `html`, with their attributes.
pub(crate) fn start_tags(html: &str) -> Vec<(String, Vec<(String, String)>)> {
    tokens(html)
        .into_iter()
        .filter_map(|token| match token {
            Tok::Start { name, attributes } => Some((name, attributes)),
            _ => None,
        })
        .collect()
}

/// The text of `html`, joined.
pub(crate) fn text_of(html: &str) -> String {
    tokens(html)
        .into_iter()
        .filter_map(|token| match token {
            Tok::Text(text) => Some(text),
            _ => None,
        })
        .collect()
}
