//! Renders flare's pages: a Markdown share's reading page, a comparison
//! of two versions, and a page with its slots for the dry run of a share.
//!
//! Every function is pure: the crate opens no socket, file or process, reads
//! no clock and keeps nothing between calls. The one exception is a gantt
//! chart on the reading page: limu places its marker of today, and a task
//! with no start of its own, against the time of the read, as Mermaid did in
//! the reader's browser. [`compare`] reads the clock too, to stop a word
//! comparison at its deadline. A caller hands it Markdown or a
//! [`Page`](flare_core::Page) and the records that fill the page's slots,
//! and it hands back HTML.
//!
//! - [`check_page`] is the publish-time check of a page's template, and
//!   [`render_page`] renders a page into a whole HTML document.
//! - [`article`] renders a Markdown share for the reading page, with its
//!   Mermaid diagrams drawn as SVG.
//! - [`compare`] marks what changed from one version of a Markdown share
//!   to another, word by word, for the compare page.
//! - [`first_heading`] finds the plain text of a Markdown document's first
//!   level-one heading, which `flare share` uses as a title.
//! - [`stylesheet`] is the stylesheet that the markup's class names use.

mod article;
mod body;
mod check;
mod diagram;
mod diff;
mod heading;
mod html;
mod markdown;
mod render;
#[cfg(test)]
mod test_support;
mod token;

pub use article::{Article, article};
pub use check::{Flaw, FlawKind, TemplateFlaws, check_page};
pub use diff::{Comparison, compare};
pub use heading::first_heading;
pub use html::{Html, stylesheet};
pub use markdown::{ImageSources, ShownImage, image_paths, unsendable_image_paths};
pub use render::{PageDocument, RenderError, render_page};
pub use token::FormToken;
