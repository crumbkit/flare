//! The writes and reads of login codes: an issue, a use, a delete, and the
//! scan for the codes of one owner.

use super::{issue_failed, items, use_failed};
use crate::dynamodb::Table;
use crate::dynamodb::items::{ItemKind, Rev, attr};
use crate::dynamodb::keys::Key;
use crate::dynamodb::retry::{Attempt, Sent, Settled, Token};
use crate::dynamodb::scan::partitions_holding;
use crate::dynamodb::settle::malformed;
use crate::dynamodb::tokens::fences;
use crate::dynamodb::transact::Transaction;
use flare_core::{
    Digest, LoginCode, Person, SpendMark, SpentCode, Timestamp, TokenStoreError, UsedCode,
};
use items::{HeldCode, code_from};

/// How the partition key of a code item starts: `CODE#`, then the digest of
/// the code in hexadecimal.
const CODE_PARTITION_PREFIX: &str = "CODE#";

pub(super) async fn read_code(table: &Table, digest: &Digest) -> Result<Option<HeldCode>, ()> {
    let item = table
        .get(&Key::code(digest), ItemKind::Code)
        .await
        .map_err(|_| ())?;
    item.map(|item| code_from(&item))
        .transpose()
        .map_err(malformed)
}

/// An issue of one login code, from the browser session `session` when
/// one is named.
pub(super) struct IssueOp<'a> {
    pub(super) table: &'a Table,
    pub(super) code: &'a LoginCode,
    pub(super) session: Option<&'a Digest>,
}

impl Attempt for IssueOp<'_> {
    type Built = Transaction;
    type Done = ();
    type Refused = TokenStoreError;

    async fn build(&self) -> Result<Transaction, Sent<(), TokenStoreError>> {
        items::issue(self.table.name(), self.code, self.session).ok_or(Sent::Unavailable)
    }

    async fn send(&self, built: &Transaction, token: &Token) -> Sent<(), TokenStoreError> {
        match self.table.transact(built, token, "issue code").await {
            Ok(()) => Sent::Done(()),
            Err(classified) => issue_failed(classified),
        }
    }

    async fn settle(&self, _built: &Transaction) -> Settled<()> {
        match read_code(self.table, self.code.digest()).await {
            Ok(Some(held))
                if &held.owner == self.code.owner()
                    && held.port == self.code.port()
                    && held.expires == self.code.expires() =>
            {
                Settled::Matches(())
            }
            Ok(_) => Settled::Differs,
            Err(()) => Settled::Unavailable,
        }
    }
}

/// A use of one login code, marked with a random value of its own.
pub(super) struct UseOp<'a> {
    pub(super) table: &'a Table,
    pub(super) digest: &'a Digest,
    pub(super) now: Timestamp,
}

/// A built use: the transaction, its mark and the code it spends.
pub(super) struct BuiltUse {
    transaction: Transaction,
    mark: Rev,
    code: HeldCode,
}

impl UseOp<'_> {
    /// What a use that wrote `built`'s mark answers.
    fn answer(&self, used: UsedCode, built: &BuiltUse) -> (UsedCode, SpentCode) {
        let mark = SpendMark::new(built.mark.as_str());
        (used, SpentCode::new(*self.digest, mark))
    }
}

impl Attempt for UseOp<'_> {
    type Built = BuiltUse;
    type Done = (UsedCode, SpentCode);
    type Refused = TokenStoreError;

    async fn build(&self) -> Result<BuiltUse, Sent<Self::Done, TokenStoreError>> {
        let code = match read_code(self.table, self.digest).await {
            Ok(Some(code)) if code.usable(self.now) => code,
            Ok(_) => return Err(Sent::Refused(TokenStoreError::CodeRefused)),
            Err(()) => return Err(Sent::Unavailable),
        };
        let mark = Rev::fresh().ok_or(Sent::Unavailable)?;
        let transaction = items::spend(self.table.name(), self.digest, &mark, self.now)
            .ok_or(Sent::Unavailable)?;
        Ok(BuiltUse {
            transaction,
            mark,
            code,
        })
    }

    async fn send(&self, built: &BuiltUse, token: &Token) -> Sent<Self::Done, TokenStoreError> {
        match self
            .table
            .transact(&built.transaction, token, "use code")
            .await
        {
            Ok(()) => Sent::Done(self.answer(built.code.used(), built)),
            Err(classified) => use_failed(classified),
        }
    }

    async fn settle(&self, built: &BuiltUse) -> Settled<Self::Done> {
        match read_code(self.table, self.digest).await {
            Ok(Some(held)) if held.used_by.as_ref() == Some(&built.mark) => {
                Settled::Matches(self.answer(held.used(), built))
            }
            Ok(_) => Settled::Differs,
            Err(()) => Settled::Unavailable,
        }
    }
}

/// A delete of one login code, spent or not.
pub(super) struct RemoveCodeOp<'a> {
    pub(super) table: &'a Table,
    pub(super) digest: &'a Digest,
}

impl Attempt for RemoveCodeOp<'_> {
    type Built = Transaction;
    type Done = ();
    type Refused = TokenStoreError;

    async fn build(&self) -> Result<Transaction, Sent<(), TokenStoreError>> {
        fences::remove_code(self.table.name(), self.digest).ok_or(Sent::Unavailable)
    }

    async fn send(&self, built: &Transaction, token: &Token) -> Sent<(), TokenStoreError> {
        match self.table.transact(built, token, "remove code").await {
            Ok(()) => Sent::Done(()),
            // The delete has no condition, so no item's condition can fail.
            Err(classified) => classified.sent(|_, _| Sent::Unavailable),
        }
    }

    async fn settle(&self, _built: &Transaction) -> Settled<()> {
        match read_code(self.table, self.digest).await {
            Ok(None) => Settled::Matches(()),
            Ok(Some(_)) => Settled::Differs,
            Err(()) => Settled::Unavailable,
        }
    }
}

/// The digests of every code of `owner`, by a scan of the whole table.
pub(super) async fn codes_of(table: &Table, owner: &Person) -> Result<Vec<Digest>, ()> {
    let partitions = partitions_holding(
        table,
        CODE_PARTITION_PREFIX,
        &[attr::OWNER],
        owner.as_str(),
        ItemKind::Code,
    )
    .await?;
    partitions
        .iter()
        .map(|pk| {
            pk.strip_prefix(CODE_PARTITION_PREFIX)
                .and_then(Digest::from_hex)
                .ok_or(())
        })
        .collect()
}
