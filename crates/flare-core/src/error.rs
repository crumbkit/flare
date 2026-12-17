//! The error that every parsing constructor returns.

use std::fmt;

/// The value that a constructor refused to build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Subject {
    /// A [`PageName`](crate::PageName).
    PageName,
    /// A [`BindingName`](crate::BindingName).
    BindingName,
    /// A [`SlotName`](crate::SlotName).
    SlotName,
    /// A [`FieldName`](crate::FieldName).
    FieldName,
    /// A [`PageVersion`](crate::PageVersion).
    PageVersion,
    /// A [`PrincipalId`](crate::PrincipalId).
    PrincipalId,
    /// A [`RecordPath`](crate::RecordPath).
    RecordPath,
    /// A [`RecordType`](crate::RecordType).
    RecordType,
    /// A [`Blob`](crate::Blob).
    Blob,
    /// A [`RecordBody`](crate::RecordBody).
    RecordBody,
    /// A [`PageContent`](crate::PageContent).
    PageContent,
    /// A [`Slot`](crate::Slot).
    Slot,
    /// A [`Slots`](crate::Slots).
    Slots,
    /// A [`Fills`](crate::Fills).
    Fills,
    /// The sources of a [`Provenance`](crate::Provenance).
    Sources,
    /// An [`Email`](crate::Email).
    Email,
    /// A [`Username`](crate::Username).
    Username,
    /// An [`IdentityKind`](crate::IdentityKind).
    IdentityKind,
    /// A [`ShareId`](crate::ShareId).
    ShareId,
    /// A [`ShareTitle`](crate::ShareTitle).
    ShareTitle,
    /// A [`ShareVersion`](crate::ShareVersion).
    ShareVersion,
    /// A [`DocumentText`](crate::DocumentText).
    DocumentText,
    /// An [`HtmlFile`](crate::HtmlFile).
    HtmlFile,
    /// A [`FileId`](crate::FileId).
    FileId,
    /// A [`MediaType`](crate::MediaType).
    MediaType,
    /// A [`FileBytes`](crate::FileBytes).
    FileBytes,
    /// An [`ImagePath`](crate::ImagePath).
    ImagePath,
    /// A [`VersionImages`](crate::VersionImages).
    VersionImages,
    /// A [`TokenId`](crate::TokenId).
    TokenId,
    /// A [`TokenLabel`](crate::TokenLabel).
    TokenLabel,
    /// A [`TeamName`](crate::TeamName).
    TeamName,
    /// A [`MailDomain`](crate::MailDomain).
    MailDomain,
    /// An [`Audience`](crate::Audience).
    Audience,
    /// A [`CommentId`](crate::CommentId).
    CommentId,
    /// A [`CommentBody`](crate::CommentBody).
    CommentBody,
    /// A [`CommentKey`](crate::CommentKey).
    CommentKey,
    /// A [`CursorName`](crate::CursorName).
    CursorName,
    /// A [`Quote`](crate::Quote).
    AnchorQuote,
    /// A [`QuoteContext`](crate::QuoteContext).
    AnchorContext,
    /// A [`RecipientName`](crate::RecipientName).
    RecipientName,
}

impl fmt::Display for Subject {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::PageName => "page name",
            Self::BindingName => "binding name",
            Self::SlotName => "slot name",
            Self::FieldName => "field name",
            Self::PageVersion => "page version",
            Self::PrincipalId => "principal id",
            Self::RecordPath => "record path",
            Self::RecordType => "record type",
            Self::Blob => "blob",
            Self::RecordBody => "record body",
            Self::PageContent => "page content",
            Self::Slot => "slot",
            Self::Slots => "slots",
            Self::Fills => "fills",
            Self::Sources => "sources",
            Self::Email => "email",
            Self::Username => "username",
            Self::IdentityKind => "identity kind",
            Self::ShareId => "share id",
            Self::ShareTitle => "share title",
            Self::ShareVersion => "share version",
            Self::DocumentText => "document",
            Self::HtmlFile => "html file",
            Self::FileId => "file id",
            Self::MediaType => "media type",
            Self::FileBytes => "file",
            Self::ImagePath => "image path",
            Self::VersionImages => "image table",
            Self::TokenId => "token id",
            Self::TokenLabel => "token label",
            Self::TeamName => "team name",
            Self::MailDomain => "mail domain",
            Self::Audience => "audience",
            Self::CommentId => "comment id",
            Self::CommentBody => "comment",
            Self::CommentKey => "comment key",
            Self::CursorName => "cursor name",
            Self::AnchorQuote => "quoted text",
            Self::AnchorContext => "text around the quote",
            Self::RecipientName => "recipient name",
        };
        formatter.write_str(text)
    }
}

/// Why a parsing constructor refused its input.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ParseError {
    /// The value has no content and the type needs some.
    #[error("{subject} is empty")]
    Empty {
        /// The value that was refused.
        subject: Subject,
    },
    /// The value is longer than the type allows.
    #[error("{subject} is longer than {max} bytes")]
    TooLong {
        /// The value that was refused.
        subject: Subject,
        /// The longest accepted length in bytes.
        max: usize,
    },
    /// The value has more entries than the type allows.
    #[error("{subject} has more than {max} entries")]
    TooMany {
        /// The value that was refused.
        subject: Subject,
        /// The largest accepted number of entries.
        max: usize,
    },
    /// The value names one entry twice.
    #[error("{subject} names one entry twice")]
    Duplicate {
        /// The value that was refused.
        subject: Subject,
    },
    /// The value breaks the spelling rule of the type.
    #[error("{subject} must be {rule}")]
    Malformed {
        /// The value that was refused.
        subject: Subject,
        /// The rule that the value breaks, as a phrase that completes "must be".
        rule: &'static str,
    },
}
