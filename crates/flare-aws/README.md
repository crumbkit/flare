# flare-aws

`flare-aws` keeps flare's shares, grants, login codes, CLI tokens,
response links, browser sessions and sign-in sealing keys in one DynamoDB
table and its files in one S3 bucket. `DynamoShareStore`,
`DynamoGrantStore`, `S3FileStore`, `DynamoTokenStore`,
`DynamoResponseStore`, `DynamoSessionStore` and `DynamoSealingKeys`
implement flare-core's `ShareStore`, `GrantStore`, `FileStore`,
`TokenStore`, `ResponseStore`, `SessionStore` and `SealingKeys`, and each
runs every function of the matching contract suite in `flare_core::contract`
from this crate's tests.

## Configuration

`HostedConfig` holds three keys, each a string:

| Key | What it names | Rule |
| --- | --- | --- |
| `region` | The AWS region of the table and the bucket. | 1 to 32 lower-case letters, digits and hyphens, starting and ending with a letter or digit. |
| `table` | The DynamoDB table. | 3 to 255 bytes of letters, digits, `_`, `-` and `.`. |
| `bucket` | The S3 bucket. | 3 to 63 lower-case letters, digits and hyphens, starting and ending with a letter or digit. |

The config refuses any other key, and refuses a key that names a credential
with a message that names the AWS provider chain. Credentials come only from
the provider chain: environment variables, the shared config files, or the
role of the host. `Stores::connect` builds both clients, and
`Stores::check` confirms that the table has the expected keys and that the
bucket exists.

`infra/flare-stores.template.json` is a CloudFormation template that
defines the table, the private bucket, its bucket policy and the IAM policy
that allows exactly the calls the stores make. Its test,
`tests/template.rs`, pins each of those properties.

## What it stores

The table has a string partition key `pk` and a string sort key `sk`, and
no index.

| `pk` | `sk` | What it holds |
| --- | --- | --- |
| `SHARE#<id>` | `META` | The share: owner, kind, title, creation time and `latest`. |
| `SHARE#<id>` | `V#<10-digit number>` | One version: kind, text, publisher and time. |
| `SHARE#<id>` | `G#<grantee>` | One grant: role, granter, creation time and `rev`, a random 128-bit value. |
| `SHARE#<id>` | `N#grants` | The share's count of grants. |
| `OWN#<owner>` | `N#shares` | The owner's count of shares. |
| `OWN#<owner>` | `E#<20-digit inverted time>#<id>` | The owner's entry for one share, newest first. |
| `TO#<grantee>` | `E#<20-digit inverted time>#<id>` | The grantee's entry for one shared share, with the role and the granter. |
| `CODE#<64-hex digest>` | `CODE` | One login code, by the SHA-256 of its text: owner, CLI port, expiry, the expiry again in `expires_at`, and `used_by` once used. |
| `TOKEN#<id>` | `TOKEN` | One CLI token: the SHA-256 of its secret as 32 bytes, owner, label, creation time, expiry, the expiry again in `expires_at` and, once revoked, the revoked time. |
| `LABELS#<owner>` | `L#<label>` | The id of the owner's latest token with that label, and that token's expiry in `expires_at`. |
| `SESS#<64-hex digest>` | `SESS` | One browser session, by the SHA-256 of its secret: person, verified address, creation time, expiry and the expiry again in `expires_at`. |
| `SESSOF#<person>` | `S#<20-digit expiry>#<64-hex digest>` | A link from a person to one of their sessions, in expiry order, with `expires_at`. |
| `SESSOF#<person>` | `GUARD` | A random `rev` that every sign-in of the person replaces from the value it read, so two sign-ins together cannot both stay under 8 sessions, and an `expires_at` of the session cap after the latest sign-in. |
| `KEY#SIGNIN` | `V#<10-digit number>` | One sealing key: 32 bytes and its creation time. Writing key `n + 1` sets `expires_at` on key `n` to an hour later. |
| `SEQ#responses` | `SEQ` | The head: the highest position given to a response link. |
| `RESP#<response>` | `F#<flare>` | A response's link to one flare: version, time and position. |
| `RE#<flare>` | `P#<20-digit position>` | The same link under the flare, in position order. |
| `ASK#<flare>` | `R#<requester>` | One person's request for access to the flare: owner, requester, request time and `expires_at`, 30 days later. |
| `ASKOF#<owner>` | `A#<20-digit inverted time>#<flare>#<requester>` | The same request under the flare's owner, newest first, with the same `expires_at`. |
| `ASKBY#<requester>` | `D#<yyyymmdd>` | The number of new access requests the person made on that UTC day, at most 20, and `expires_at` two days after the day starts. |
| `CMTF#<flare>` | `N#<author>` | The number of comments and replies the author wrote on the flare, deleted ones included, at most 200. The flare's owner has none. It has no `expires_at` and stays as long as the flare's comments. |
| `CMTF#<flare>` | `C#<20-digit position>` | One comment or reply: its id, the flare, the author, the creation time, the position and `rev`, a random value, and the parent, body, edit time and anchor when it has them. A delete removes the body and the anchor. |
| `CMTF#<flare>` | `E#<20-digit position>` | One event of a comment or reply: `created`, `edited` or `deleted`, with the comment's id, the flare, the author, the time, the position and the parent. |
| `CMTF#<flare>` | `K#<author>#<key>` | The id and position of the comment that the author sent with that key, so a request sent again adds no second comment. |
| `CMTF#<flare>` | `N` | The flare's number of comments and replies, deleted ones included, at most 2,000. |
| `CMT#<comment>` | `CMT` | The flare and the position that hold the comment. |
| `CUR#<person>` | `N#<name>` | One of the person's named cursors: the position it has reached. |
| `CUR#<person>` | `COUNT` | The person's number of cursors, at most 32. |

The table's TTL reads `expires_at`, which login codes, CLI tokens, label
slots, sessions, session links, superseded sealing keys, access requests
and the daily counts of access requests carry, so DynamoDB deletes each
some time after it expires. A read treats an
expired code, token, session, key or request as gone before that. A token
and its label slot carry the token's expiry, 90 days after its creation,
and a revoke leaves it as it is, so a revoked token stays until then and a
check of it answers that it no longer signs in. After the deletion the
table keeps no record of the token or its owner; export the table for a
longer record. A token item or a slot that an earlier build wrote has no
`expires_at` until an operator adds it, as docs/hosting.md says. The table
never holds a raw code or token.

Each file is the object `files/<share>/<file>` in the bucket, with its media
type as the object's content type. A delete is one `DeleteObject`, and a list
is `ListObjectsV2` under `files/`, which gives each object's store time as
its `LastModified`. The bucket has no versioning, so a delete removes the
bytes.

Every write is one `TransactWriteItems` call, which DynamoDB applies whole
or not at all. A grant or a revoke by an admin carries a condition on the
admin's own grant item in the same transaction, so it lands only while that
admin still holds the Admin role. Every read is consistent, so it sees every
write that finished before it.

## Lifecycle

The stores keep no state of their own, so a server that crashes loses
nothing that a transaction or a put had finished.

### A share's items

| State | Event | Next state | Owner of the event |
| --- | --- | --- | --- |
| no items | `create` with a free id | share, version 1 and owner entry exist together | the caller |
| no items | `create` with a taken id | the first share is unchanged, `IdTaken` | the caller |
| `latest = n` | `publish` | `latest = n + 1`, version `n + 1` and the owner entry's `latest` change together | the owner |
| `latest = n` | `publish` meets a conflict or a moved `latest` | nothing written, read again and retried | the owner |
| `latest = n` | `publish` with `n` at 100 | nothing written, `TooManyVersions` | the owner |
| no items | `create` for an owner with 500 shares | nothing written, `TooManyShares` | the caller |
| any | a write whose answer is lost, or whose deadline ends | the write may be applied; the store resends with the same token and returns a refusal of the resend as it is, because DynamoDB answers a token whose write was applied with that success; at the deadline it settles by a consistent read: a match is success, otherwise `Unavailable`, which means the outcome is unknown | the store |
| a version item | any write | none: version items are put once and never updated | nobody |

### A grant's items

| State | Event | Next state | Owner of the event |
| --- | --- | --- | --- |
| none | `grant` with `expected` none | grant item, grantee entry and count + 1 exist together | the owner, or an admin |
| a role | `grant` or `revoke` from the current role | grant item and entry change together; a revoke subtracts 1 from the count | the owner, an admin or the person |
| any | the `rev`, the admin's grant or the count fails its condition | nothing written; an admin who lost the Admin role is `StaleAuthority`, then a differing role is `Changed`, then a full share is `TooMany`; the same role with another `rev` is read again and retried | the writer |
| any | a transaction conflict | retried with a fresh token, at most five times, then `Unavailable` | the store |
| any | an unknown outcome of a grant or revoke | settled by the grant item's `rev`; the revoke of an owner or of the grantee accepts an absent item, and the revoke of another admin answers `Unavailable` for an absent item, because another write may have removed it after that admin lost the Admin role | the store |

### A login code, a token and a response link

`docs/tokens.md` gives the states of a login code and a token. In the
table:

| State | Event | Next state | Owner of the event |
| --- | --- | --- | --- |
| no code | `issue_code` | the code item exists, unused; under flare's own sign-in, only while the browser's session item exists, checked in the same transaction, otherwise `SessionEnded` | the server, for a signed-in browser |
| unused, before its expiry | `use_code` | `used_by` holds a random mark, set only while absent and before the expiry; two uses together give one success | the exchange |
| used or expired | `use_code` | nothing written, `CodeRefused` | the exchange |
| a slot naming token A, or none | `create` of token B | B's item exists, the slot names B, and A, when still unrevoked, has B's creation time as its revoked time, all in one transaction, which writes only while the code item still holds this exchange's `used_by` mark, otherwise `CodeRefused` | the exchange |
| active | `revoke` by its owner | the revoked time is set, only while absent, so a later revoke keeps the first time | the owner |
| any tokens of an owner | `active_of` | nothing written; a query of the owner's label slots and a read of the token each names answers every unrevoked one, expired or not | the operator's `flare people sign-out` |
| any codes of an owner | `codes_of` | nothing written; a consistent scan of the code items answers the digest of each code the owner holds, used or not | the operator's `flare people sign-out` |
| a code exists | `remove_code` | the code item is deleted; an absent code is no error | the operator's `flare people sign-out` |
| head `n` | `link` of a new pair | the counter is `n + 1` and both link items exist together; a link that meets another link's counter move reads again | the share or grant |
| a pair exists | `link` of the same pair | nothing written; the first link is answered | the share or grant |

A lost answer is settled like the others: an issue by the code's owner,
port and expiry, a use by its `used_by` mark, a create by the token's
digest, a revoke by the revoked time, and a link by the pair item, whose
first link a repeat answers anyway.

### A session and a sealing key

| State | Event | Next state | Owner of the event |
| --- | --- | --- | --- |
| no session | `create` | the session and its link exist, the person's guard has a new `rev`, and the old session and the person's earliest-expiring sessions beyond 8 are gone, in one transaction; a guard, link or session that changed since the read reads again | the sign-in |
| live, 10 minutes of its idle life used | `principal` | one transaction moves the expiry, the TTL attribute and the link; a transaction that fails for another reason is ignored and the call still answers the principal, and one whose condition fails reads the session again and answers none when it is gone | the browser's request |
| live | `remove` | the session and its link are deleted | the sign-out |
| any sessions of a person | `remove_all_of` | every link and session it names, and the person's guard, is deleted, expired or not, up to 32 sessions per transaction | the sign-out of every session |
| any sessions of a person | `sessions_of` | nothing written; a consistent scan of the session items answers each one whose email or person attribute names the person, whatever the person's guard lists | the operator's `flare people sign-out`, which then removes each |
| no key | `current` or `rotate` | key 1 exists, written only if absent; the loser of a race reads the winner's | any process |
| the newest key is 30 days old | `rotate` | key `n + 1` exists, written only if absent, and key `n` has its grace end in its TTL | any process |
| a key that is not the newest | `get` | readable until an hour after the next key's creation time | the sign-in |

A lost answer is settled by reading the session or the key the write made.

### An access request

`DynamoAccessRequests` implements flare-core's `AccessRequests`. A request
is two items that one transaction writes: the flare's item and the owner's
item. Both carry the same `expires_at`, 30 days after the request.

| State | Event | Next state | Owner of the event |
| --- | --- | --- | --- |
| absent | `ask` | live: both items exist together | the requester, through `POST /s/<id>/access` on a deployment that turns it on |
| live | `ask` by the same person on the same flare | live, unchanged; the read before the write, or the condition on the flare's item, finds the live request and the store answers it | the requester |
| live | the owner grants the person access | live, unchanged; a request grants nothing | the owner |
| live | `expires_at` passes | expired: every read treats both items as gone | the clock |
| expired | DynamoDB's time-to-live removes the items, some time later | absent | DynamoDB |
| expired | `ask` by the same person | live with a new time: the condition admits an expired flare item and the put replaces it | the requester |

The transaction writes both items or neither, so an owner item never lives
without its flare item. A lost answer is settled by a consistent read of
the flare's item: a match is success, and otherwise the store answers
`Unavailable`; a retry then writes nothing more if the first ask landed. A
replaced expired request leaves its old owner item until the time-to-live
removes it, and every read skips it. At most one live request exists per
person per flare, and nothing is written for a deployment that does not
turn requests on.

### A file

| State | Event | Next state | Owner of the event |
| --- | --- | --- | --- |
| no object | `put` | the object exists | the caller |
| an object | `put` with the same key | the first object is unchanged, `IdTaken` | the caller |
| no object | `put` that meets another put of the same key in flight (409) | retried, and the retry meets the other put's object | the store |
| no object | `put` whose answer is lost, or that the SDK resends after a 5xx or a timed-out attempt | resent; every 412 is settled by reading the object: success when its bytes and media type equal the file's, `IdTaken` when they differ, `Unavailable` when the read fails | the store |
| an object | `delete` | no object | the caller |
| no object | `delete` | no object; the delete succeeds | the caller |
| an object | any other write | none: no replace is permitted | nobody |

An image file of a share moves through these states as flare-server's
upload and flare-core's sweep use the store:

| State | Event | Next state | Owner of the event |
| --- | --- | --- | --- |
| no object | `put` during a create or publish, after every check passed | stored, unlisted | the request |
| stored, unlisted | the create or publish commits with the file in its image table | listed | the request |
| stored, unlisted | the put, the create or the publish is refused, `IdTaken` included, or 5 minutes pass before the commit starts | no object, after the request's delete | the request |
| stored, unlisted | the request's delete fails | stored, unlisted; a warning with ids and the metric `FilesCleanupFailed` | the request |
| stored, unlisted | the commit's outcome is unknown | stored, unlisted or listed; the request deletes nothing | nobody until the sweep |
| stored, unlisted, at least 30 minutes old | the sweep finds no version naming it, or no share | no object | the sweep |
| stored, unlisted, under 30 minutes old | the sweep | unchanged | nobody |
| listed | any event | unchanged: no route, request or sweep deletes a listed file | nobody |

### Crash points

- A crash before a transaction commits leaves the old state. After it
  commits, the share, grant, count and entries are all new, because
  DynamoDB applies a transaction whole.
- A transaction can commit and lose its answer. The SDK's own retries are off
  for a transaction, so the store sees the answer of every send. The store
  resends with one token while the parameters are identical. After a 5xx
  answer, a connection that closed or could not be made, or the answer that
  the token is still in progress, it waits at most 25 milliseconds before the
  first resend and twice as long before each later one. After a send that ran
  into its 6-second timeout, or that failed in a way the SDK does not name, it
  waits 6 seconds and then 12, because DynamoDB finishes a transaction that
  stalled when a resend comes more than 5 seconds after the first send. After
  a throttle it waits at most 1 second and then twice as long each time, for
  at most 5 tries. Every call stops at a 20-second deadline, and DynamoDB
  keeps a token for 10 minutes. Once the outcome of a send is unknown, a
  throttle of a resend does not mean that nothing was written: the store keeps
  the token and reads whether the write is there. At the end of the tries it
  settles an unknown outcome by a consistent read, and answers `Unavailable`
  only when it cannot tell. `Unavailable` from a write therefore means the
  outcome is unknown, and a late commit within the token's 10 minutes is
  possible. A caller that retries `create` and gets `IdTaken` draws a new id,
  so one unused share can stay in the owner's list.
- `use_code` commits before the token is written. A crash between the two
  spends the code with no token, and the person runs `flare login` again.
- A link commits after the response share exists. A crash between the two
  leaves a response that answers no flare, which its owner can link with
  `flare grant <id> --re <flare>`.
- Files go to S3 before the share or the version is written. A crash
  between the two, or during the request's delete of them, leaves files
  that no version lists. No request can reach them, because every read of
  a file starts from a version's image table. The sweep deletes them once
  they are 30 minutes old.
- A commit whose answer is lost leaves files that a version may list. The
  request deletes nothing, and the sweep keeps every file that a version
  lists.

### Invariants

- A share's version numbers run from 1 to `latest` with no gap, and no
  version changes.
- The grant count equals the number of grant items of the share, because
  the count changes in the transaction that changes the grants.
- Every grant item has one grantee entry with the same role, and every
  owner entry matches its share's title, creation time and `latest`.
- flare never replaces a stored object, and never deletes a file that a
  version's image table lists. A request deletes only the files it put
  itself, after a definite refusal; the sweep deletes only files stored at
  least 30 minutes ago that no version of their share lists.
- The counter equals the highest link position, and every position up to
  it belongs to exactly one link, because the counter moves in the
  transaction that writes the link.
- A label slot names the only unrevoked token of its owner and label that
  `create` wrote.

## Testing

The tests run against two local stand-ins: DynamoDB Local and SeaweedFS's
S3 server. Neither enforces IAM or a bucket policy, and DynamoDB Local runs
transactions one after another, so it never answers with a transaction
conflict. The template's test pins the policies instead.

Start both stand-ins on free ports. SeaweedFS takes the made-up keys that
the tests sign with; no test uses a real AWS account or real credentials.
DynamoDB Local's licence does not allow republishing its image, so pull it
from its own registry.

```sh
docker run -d --rm --name flare-dynamodb -p 127.0.0.1:8000:8000 \
  public.ecr.aws/aws-dynamodb-local/aws-dynamodb-local@sha256:6ada631ec7aa5fc83446855eb17233e3dad184fec47477e8140c6c569cfe0c86 \
  -jar DynamoDBLocal.jar -inMemory -sharedDb
docker run -d --rm --name flare-s3 -p 127.0.0.1:8333:8333 \
  -e AWS_ACCESS_KEY_ID=flaretest -e AWS_SECRET_ACCESS_KEY=flaretestsecret \
  chrislusf/seaweedfs@sha256:4b42c212543a0acd4c0e675215ecdcaf62a186ef98def76c7e12701871222d15
```

Then run the tests with each stand-in's URL. A test fails with the name of
the variable when one is unset. Each test creates its own table and bucket,
so tests can share the stand-ins.

```sh
FLARE_TEST_DYNAMODB=http://127.0.0.1:8000 FLARE_TEST_S3=http://127.0.0.1:8333 \
  cargo nextest run -p flare-aws --all-features
```

| Tests | What they check |
| --- | --- |
| `tests/contract_dynamodb.rs`, `tests/contract_s3.rs` | Every function of the seven contract suites, a second store on the same table, the TTL attribute of a code, a token and its label slot, and objects that flare did not write. |
| `tests/sessions_dynamodb.rs` | A second store sees a session and its removal, the TTL attribute follows the expiry, an end of a person's sessions leaves no session, link or guard, extensions that run together, twelve sign-ins together leave eight sessions, a lost answer or dropped request, a failed extension that still answers, and a rotation's TTL on the old key. |
| `src/dynamodb/grants/tests.rs` | An admin's grant or revoke built before the admin is revoked is refused when sent, because the admin's check and the write are one transaction. |
| `src/dynamodb/transact/tests.rs` | Each grant and revoke transaction holds the admin's condition beside the write. |
| `tests/outcome_unknown.rs` | A write whose answers are all lost is resent with one token and settled by a read; a put that the SDK resends after S3 stored it answers success, and onto another object answers `IdTaken`; a lost revoke by an admin whose Admin role ends meanwhile answers `Unavailable`; lost and dropped code, token and link writes answer success and `Unavailable`. |
| `src/dynamodb/tests.rs` | Each failure with no answer is read as an unknown outcome: a timeout and a failure that the SDK does not name wait the 6-second gap, and a connection that failed or was refused is resent soon. |
| `src/dynamodb/retry/tests.rs` | A refusal of a resend is returned without a settling read, a server error is resent with its token and without the 6-second wait, a throttle after an unknown outcome keeps the token and never reads as nothing written, throttles alone wait longer each time for five attempts, and a send that never answers is resent a few times with growing waits until the deadline. |
| `tests/template.rs` | The template's table, bucket, bucket policy and IAM actions. |
| `tests/log.rs` | No email, title, text or id appears in the crate's logs. |

The `hosted` job in `.github/workflows/ci.yml` starts the same images and
runs these tests and `cfn-lint` over the template.
