# Commands of `flare`

This reference is generated from the help of `flare`. Edit the help in the tool's code, and not this file.

## `flare`

Share files with named people through a flare server, and run that server behind a TLS proxy

### Commands

- [`flare serve`](#flare-serve): Serve the hosted site behind a TLS proxy until Ctrl-C or SIGTERM
- [`flare login`](#flare-login): Sign in to a flare server and keep its token in the Keychain
- [`flare logout`](#flare-logout): Revoke and delete this computer's token
- [`flare share`](#flare-share): Share a Markdown or HTML file
- [`flare show`](#flare-show): Show one version of a share you can open, or its latest
- [`flare grant`](#flare-grant): Grant a share to readers
- [`flare revoke`](#flare-revoke): End grants on a share
- [`flare grants`](#flare-grants): List grants
- [`flare delete`](#flare-delete): Delete a share you own and everything stored under it
- [`flare requests`](#flare-requests): List the requests for access to the flares you own
- [`flare teams`](#flare-teams): Manage teams
- [`flare recipients`](#flare-recipients): List or forget the people you shared with before
- [`flare shares`](#flare-shares): List your shares or those granted to you
- [`flare activity`](#flare-activity): List responses and comments since a cursor
- [`flare comments`](#flare-comments): List a flare's comments and replies
- [`flare comment`](#flare-comment): Comment on a flare
- [`flare reply`](#flare-reply): Reply to a comment
- [`flare comment-edit`](#flare-comment-edit): Edit a comment or reply you wrote
- [`flare comment-delete`](#flare-comment-delete): Delete a comment or reply you wrote
- [`flare search`](#flare-search): Search the shares you can open, newest first
- [`flare files`](#flare-files): Manage a hosted site's image files
- [`flare people`](#flare-people): Sign one person out of a hosted site
- [`flare metrics`](#flare-metrics): Count the metric lines in a flare server's log, by day
- [`flare completion`](#flare-completion): Print flare's shell completion script
- [`flare commands`](#flare-commands): Explore flare's commands
- [`flare schemas`](#flare-schemas): Explore the JSON documents that flare prints
- [`flare skills`](#flare-skills): Manage flare's agent skill
- [`flare self`](#flare-self): Review flare's own use

### Arguments

- `--json`: Print the result as a JSON document. The default prints text. Works after every subcommand.
- `--fields <FIELD>`: Print only these comma-separated fields, in this order. The default prints the compact columns. Takes more than one value. Works after every subcommand.
- `--long`: Add the long columns after the compact ones. The default prints only the compact columns. Works after every subcommand.
- `--full`: With --json, print every field of every row. The default prints only the fields of the columns. Works after every subcommand.
- `--no-input`: Fail instead of asking a question. Works after every subcommand.

## `flare serve`

Serve the hosted site behind a TLS proxy until Ctrl-C or SIGTERM

### Arguments

- `--config <PATH>`: The config file, whose hosted section describes the site; without it, $XDG\_CONFIG\_HOME/flare/config.json or \~/.config/flare/config.json

### Examples

Serve the hosted site that the config file describes.

```sh
flare serve --config /etc/flare/config.json
```

### Columns

- `stopped`: Why the server stopped: `shutdown` after SIGTERM or `interrupted` after Ctrl-C.

Effects: additive, not idempotent, open-world.

### Exit codes

- `130`: Ctrl-C stopped the server.

## `flare login`

Sign in to a flare server and keep its token in the Keychain

### Arguments

- `<SERVER>`: The flare server, such as https://flare.example.org. Required.
- `--label <LABEL>`: The token's label, 1 to 64 visible ASCII characters and spaces; without it, the label of this computer's earlier login to the server, else a new flare-cli-\<hex\>

### Examples

Sign in to a flare server in the browser and keep its token in the Keychain.

```sh
flare login https://flare.example.org
```

### Columns

- `server`: The server's origin.
- `owner`: The address the token signs in as.
- `label`: The token's label.
- `expires`: When the token expires, in RFC 3339 UTC.

Effects: additive, not idempotent, open-world.

## `flare logout`

Revoke and delete this computer's token

### Arguments

- `--yes`: Proceed without asking for confirmation

### Examples

Revoke this computer's token and delete it from the Keychain.

```sh
flare logout
```

### Columns

- `server`: The server's origin.
- `label`: This field contains the saved login's label, or null if no login was saved.
- `revoked`: Whether a saved token was revoked and deleted. It is false when no token was saved, as with a token command and no earlier login.

Effects: destructive, not idempotent, open-world.

## `flare share`

Share a Markdown or HTML file

Each image that the Markdown shows by a relative path, such as img/chart.png, is uploaded with the file: at most 10 images, each a PNG, JPEG, GIF or WebP file of at most 5 MiB, and at most 4 MiB with the file in all, or it fails with flare::images::body\_too\_large. The server removes each image's metadata, its GPS position included, and keeps its orientation and colour profile. An image file that does not exist fails with flare::images::missing, and one outside the Markdown file's folder fails with flare::images::outside\_folder.

### Arguments

- `<FILE>`: The file: .md or .html. Required.
- `--title <TITLE>`: The title; without it, a Markdown file's first level-one heading, else the file name without its ending
- `--with <WHO>`: Readers, comma-separated: addresses, team:\<name\>, everyone. Takes more than one value.
- `--re <ID>`: The flares it responds to, whose owners become Readers; repeated or comma-separated. Takes more than one value.
- `--update <ID>`: Publish the file as your share's next version

  It changes only the content; grants stay with flare grant.
- `--dry-run`: Report what the command would change, and change nothing
- `--out <PATH>`: With --dry-run, write the HTML here

  With --dry-run, --out replaces an existing file unless that file is the document being shared or one of its images.

### Examples

Share review.md with two people.

```sh
flare share review.md --with ana@example.org,jo@example.org
```

Share answer.md as a response to a flare.

```sh
flare share answer.md --re 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6
```

Publish review.md as the next version of a share you own.

```sh
flare share review.md --update 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6
```

Check review.md as the server would and write its HTML to review.html, sharing nothing.

```sh
flare share review.md --dry-run --out review.html
```

### Columns

- `id`: The share's id; none on a dry run of a new share.
- `title`: The share's title; none on a dry run of `--update`, which does not read the share.
- `version`: The share's latest version; none on a dry run.
- `granted`: The addresses that now hold a role on it; none after `--update` or a dry run.
- `responds_to`: The flares it responds to; none after `--update` or a dry run.
- `images`: The images sent with the document; on a dry run, the images it would send.

Effects: additive, not idempotent, open-world.

Children: A dry run lists its checks.

## `flare show`

Show one version of a share you can open, or its latest

### Arguments

- `<ID>`: The share to show. Required.
- `--version <N>`: The version to show, a number from 1; without it, the latest

### Examples

Show the latest version of a share.

```sh
flare show 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6
```

Show the first version of a share.

```sh
flare show 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6 --version 1
```

### Columns

- `id`: The share's id.
- `title`: The share's title.
- `owner`: The owner's identifier.
- `role`: The caller's role: `owner`, `admin` or `reader`.
- `version`: The version whose content this holds.
- `latest`: The share's latest version.
- `format`: The share's markup: `markdown`, or `html` for an uploaded HTML file.

Effects: read-only, open-world.

Children: The version's Markdown follows the share, one line of text for each line of the file. An HTML share prints a line that says so instead.

## `flare grant`

Grant a share to readers

### Arguments

- `<ID>`: The share to grant. Required.
- `--with <WHO>`: This flag names the people or groups who receive Reader access. You can repeat it or separate values with commas. Use an address, team:\<name\> with the name of a team you belong to, or everyone for the people that the server's sign-in rule allows. Only the share's owner can grant access to everyone. Takes more than one value.
- `--re <ID>`: The flares the share responds to, repeated or separated by commas; only its owner may add them, and the flares' owners become Readers of it. Takes more than one value.

### Examples

Grant a share to one more person.

```sh
flare grant 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6 --with mei@example.org
```

Grant a share to the members of a team you belong to.

```sh
flare grant 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6 --with team:design
```

Open a share you own to everyone signed in.

```sh
flare grant 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6 --with everyone
```

### Columns

- `id`: The share's id.
- `title`: The share's title.
- `version`: The share's latest version.
- `granted`: The addresses, `team:<name>` and `everyone` that now hold a role on it.
- `responds_to`: The flares it responds to.

Effects: additive, not idempotent, open-world.

## `flare revoke`

End grants on a share

### Arguments

- `<ID>`: The share whose grants end. Required.
- `--with <WHO>`: This flag names the people or groups whose grants end. You can repeat it or separate values with commas. Use an address, team:\<name\> with a team's name, or everyone. Only the share's owner can end an everyone grant. Required. Takes more than one value.
- `--yes`: Proceed without asking for confirmation

### Examples

End one person's grant on a share.

```sh
flare revoke 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6 --with mei@example.org --yes
```

Close a share you own to everyone signed in.

```sh
flare revoke 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6 --with everyone --yes
```

### Columns

- `flare`: The id of the flare whose grants ended.
- `revoked`: The addresses, `team:<name>` and `everyone` whose grant ended; one that held no grant is left out.

Effects: destructive, not idempotent, open-world.

## `flare grants`

List grants

### Arguments

- `<ID>`: The share whose grants to list; you must own it or hold Admin on it. Required.
- `--limit <N>`: Print at most this many rows, up to 256; without it, text prints at most 20. Default: `256`.
- `--all`: Print every row

### Examples

List the people, teams and everyone grants of a share.

```sh
flare grants 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6
```

### Columns

- `grantee`: The person's address, `team:<name>`, `everyone`, or `team:*` for a team that you, as an Admin of the share, do not belong to.
- `kind`: Who the grant is to: `person`, `team` or `everyone`.
- `role`: The grant's role: `admin` or `reader`.
- `state`: `active`, or `dormant` for a team grant that opens nothing: its team is being deleted, and the delete removes the grant; or its directory team is missing from the teams document, is listed there under another id, or was granted before grants recorded ids, and nothing removes the grant, so the owner grants the team again or revokes it.

### Columns that `--long` adds

- `granted_by`: Who wrote the grant's current role.
- `created`: When the grant was first written, in RFC 3339 UTC.
- `audience`: This field gives the audience of an everyone grant: a mail domain, `admitted` for the server's email list, or `signed-in` for every account holder.

Effects: read-only, open-world.

## `flare delete`

Delete a share you own and everything stored under it

It deletes the text, every version, the images, the comments and every grant, for everyone, and cannot be undone. With --config the site's operator deletes any owner's share on the stores that the config names. A delete that stopped part way is finished by the same command, or by a flare files sweep run at least 30 minutes after the delete began.

### Arguments

- `<SHARE>`: The share's id. Required.
- `--config <PATH>`: Delete on the stores that this config file's hosted.stores names, as the site's operator, for a share of any owner
- `--yes`: Proceed without asking for confirmation

### Examples

Delete a share you own, after a question.

```sh
flare delete 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6
```

Delete any owner's share on the stores that /etc/flare/config.json names, without a question.

```sh
flare delete 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6 --config /etc/flare/config.json --yes
```

### Columns

- `id`: The share's id.
- `items_deleted`: The stored items that the delete removed, the share's own item included.
- `files_deleted`: The share's files that the delete removed.
- `finished`: Whether the delete ended before the command did. A server that answered first goes on deleting, and the counts are then 0.

Effects: destructive, idempotent, open-world.

## `flare requests`

List the requests for access to the flares you own

A request lives 30 days. The list holds the 100 newest, and each request is followed by the flare grant command that answers it.

### Arguments

- `--limit <N>`: Print at most this many rows, up to 100; without it, text prints at most 20. Default: `100`.
- `--all`: Print every row

### Examples

List who asked for access to your flares, with the command that grants each.

```sh
flare requests
```

### Columns

- `requester`: Who asked for access.
- `asked`: This field shows when the person asked, as elapsed text such as `3d`; JSON also gives the time in RFC 3339 UTC.
- `title`: The flare's title.

### Columns that `--long` adds

- `flare`: The id of the flare the person asked to read.

Effects: read-only, open-world.

Children: Each request is followed by the flare grant command that answers it.

## `flare teams`

Manage teams

### Commands

- [`flare teams create`](#flare-teams-create): Create a team that you own, with you as its first member
- [`flare teams add`](#flare-teams-add): Add people to a team you own
- [`flare teams remove`](#flare-teams-remove): Remove people from a team you own, or leave a team you belong to
- [`flare teams list`](#flare-teams-list): List the teams you belong to
- [`flare teams show`](#flare-teams-show): Show the members of teams you belong to
- [`flare teams transfer`](#flare-teams-transfer): Hand a team you own to one of its members, who becomes its owner
- [`flare teams delete`](#flare-teams-delete): Delete a team you own, removing its grant from every flare and freeing its name

## `flare teams create`

Create a team that you own, with you as its first member

### Arguments

- `<NAME>`: The team's name: 1 to 40 lowercase letters, digits and dashes. Required.

### Examples

Create the team design.

```sh
flare teams create design
```

### Columns

- `name`: The team's name.
- `owner`: The owner's identifier; none for a team that your organisation's directory keeps.
- `managed_by`: Who keeps the team: `flare`, or `directory` for a team that your organisation's directory keeps and flare cannot change.
- `role`: What you are to the team: `owner` or `member`.
- `members`: How many members the team has, its owner included.

### Columns that `--long` adds

- `created`: When flare created the team, in RFC 3339 UTC; none for a directory team.

Effects: additive, idempotent, open-world.

## `flare teams add`

Add people to a team you own

### Arguments

- `<NAME>`: The team's name. Required.
- `--with <PERSON>`: The people, repeated or separated by commas: each an address, or a name the server resolves. Required. Takes more than one value.

### Examples

Add two people to the team design.

```sh
flare teams add design --with mei@example.org,jo@example.org
```

### Columns

- `team`: The team's name.
- `members`: How many members the team has now.
- `changed`: The addresses added or removed; one already present, or already absent, is left out.

Effects: additive, not idempotent, open-world.

## `flare teams remove`

Remove people from a team you own, or leave a team you belong to

### Arguments

- `<NAME>`: The team's name. Required.
- `--with <PERSON>`: The people, repeated or separated by commas: each an address, or a name the server resolves. Required. Takes more than one value.
- `--yes`: Proceed without asking for confirmation

### Examples

Remove one person from the team design.

```sh
flare teams remove design --with jo@example.org
```

### Columns

- `team`: The team's name.
- `members`: How many members the team has now.
- `changed`: The addresses added or removed; one already present, or already absent, is left out.

Effects: destructive, not idempotent, open-world.

## `flare teams list`

List the teams you belong to

### Arguments

- `--limit <N>`: Print at most this many rows, up to 100; without it, text prints at most 20. Default: `50`.
- `--all`: Print every row

### Examples

List the teams you belong to.

```sh
flare teams list
```

### Columns

- `name`: The team's name.
- `owner`: The owner's identifier; none for a team that your organisation's directory keeps.
- `managed_by`: Who keeps the team: `flare`, or `directory` for a team that your organisation's directory keeps and flare cannot change.
- `role`: What you are to the team: `owner` or `member`.
- `members`: How many members the team has, its owner included.

### Columns that `--long` adds

- `created`: When flare created the team, in RFC 3339 UTC; none for a directory team.

Effects: read-only, open-world.

## `flare teams show`

Show the members of teams you belong to

### Arguments

- `<NAME>`: The teams' names, up to 100. Required. Takes more than one value.

### Examples

Show the members of the team design.

```sh
flare teams show design
```

### Columns

- `team`: The team's name.

Effects: read-only, open-world.

Children: The output follows each team with its members in address order, one per line, and labels each member as owner or member.

## `flare teams transfer`

Hand a team you own to one of its members, who becomes its owner

### Arguments

- `<NAME>`: The team's name. Required.
- `--to <PERSON>`: The member who becomes the owner: an address, or a name the server resolves. Required.
- `--yes`: Proceed without asking for confirmation

### Examples

Hand the team design to its member jo@example.org.

```sh
flare teams transfer design --to jo@example.org --yes
```

### Columns

- `name`: The team's name.
- `owner`: The owner's identifier; none for a team that your organisation's directory keeps.
- `managed_by`: Who keeps the team: `flare`, or `directory` for a team that your organisation's directory keeps and flare cannot change.
- `role`: What you are to the team: `owner` or `member`.
- `members`: How many members the team has, its owner included.

### Columns that `--long` adds

- `created`: When flare created the team, in RFC 3339 UTC; none for a directory team.

Effects: destructive, idempotent, open-world.

## `flare teams delete`

Delete a team you own, removing its grant from every flare and freeing its name

### Arguments

- `<NAME>`: The team's name. Required.
- `--yes`: Proceed without asking for confirmation

### Examples

Delete the team design without a question.

```sh
flare teams delete design --yes
```

### Columns

- `team`: The team's name.
- `finished`: Whether the team is gone: its grant removed from every flare, its members removed and its name free. False only when the command stopped before the server finished; running it again goes on.
- `grants_removed`: How many flares' grants to the team this command removed.

Effects: destructive, idempotent, open-world.

## `flare recipients`

List or forget the people you shared with before

### Commands

- [`flare recipients list`](#flare-recipients-list): List the people you shared with before, which the sharing dialog suggests
- [`flare recipients forget`](#flare-recipients-forget): Forget one person, so the sharing dialog stops suggesting them; their grants stay

## `flare recipients list`

List the people you shared with before, which the sharing dialog suggests

The server keeps the 200 people you shared with most recently and lists at most 20, most recently shared first. The server does not say whether it keeps more than it lists. When it returns 20 people, the command cannot know whether there are more, so it leaves out the total and marks the list as truncated.

### Arguments

- `--like <TEXT>`: Only the people whose identifier contains this text, at most 254 bytes
- `--limit <N>`: Print at most this many rows, up to 20; without it, text prints at most 20. Default: `20`.
- `--all`: Print every row

### Examples

List the people you shared with before.

```sh
flare recipients list
```

List the people at example.org you shared with before.

```sh
flare recipients list --like example.org
```

### Columns

- `person`: The person's identifier on the server: an email address or a username.
- `last_shared`: When you last shared a flare with them, in RFC 3339 UTC.
- `shares`: How many times you have shared a flare with them.

Effects: read-only, open-world.

## `flare recipients forget`

Forget one person, so the sharing dialog stops suggesting them; their grants stay

### Arguments

- `<PERSON>`: The person: an email address or a username, as the server names people. Required.
- `--yes`: Proceed without asking for confirmation

### Examples

Stop suggesting mei@example.org in the sharing dialog.

```sh
flare recipients forget mei@example.org --yes
```

### Columns

- `person`: The person's identifier.
- `forgotten`: Whether your list held them; false when it did not, so a repeat changes nothing.

Effects: destructive, idempotent, open-world.

## `flare shares`

List your shares or those granted to you

The server lists at most 500 shares in one answer. A list cut short names the next call with --cursor, which resumes the list after the last share printed, and --all follows the cursor until the list ends.

### Arguments

- `--with-me`: List the shares granted to you in place of your own
- `--everyone`: With --with-me, also list the shares open to everyone signed in
- `--cursor <CURSOR>`: List the shares after this cursor, which an earlier flare shares printed
- `--limit <N>`: Print at most this many rows, up to 500; without it, text prints at most 20. Default: `50`.
- `--all`: Print every row

### Examples

List your shares, newest first.

```sh
flare shares
```

List the 20 newest shares granted to you.

```sh
flare shares --with-me --limit 20
```

List the shares granted to you after the cursor an earlier call printed.

```sh
flare shares --with-me --cursor fs1.AQAAAABpJIEAqqqqqqqqqqqqqqqqqqqqqg
```

### Columns

- `id`: The share's id.
- `title`: The share's title.
- `owner`: The owner's identifier.
- `role`: The caller's role: `owner`, `admin` or `reader`.
- `version`: The latest version.
- `created`: When it was created, in RFC 3339 UTC.

Effects: read-only, open-world.

## `flare activity`

List responses and comments since a cursor

### Arguments

- `<FLARE>`: The flares whose responses and comments to list, at most 16. Required. Takes more than one value.
- `--since <CURSOR>`: List only activity after this cursor, which an earlier call printed
- `--since-last <NAME>`: Continue from the cursor saved as NAME, the larger of this computer's and the server's, and save where this call ends
- `--limit <N>`: Print at most this many rows, up to 100; without it, text prints at most 20. Default: `50`.
- `--all`: Print every row

### Examples

List the responses to a flare, oldest first.

```sh
flare activity 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6
```

List the activity after the cursor an earlier call printed.

```sh
flare activity 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6 --since fc1.AAAAAAAAAC8
```

List what is new since the last call that used the name inbox, then save where this one ends.

```sh
flare activity 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6 --since-last inbox
```

### Columns

- `flare`: The flare it responds to.
- `kind`: What happened: `response`, `comment`, `reply`, `edited` or `deleted`.
- `response`: The id of the response, the flare that answers `flare`, for a response.
- `title`: The response's title, for a response.
- `comment`: The comment or reply the event is about, for a comment event.
- `parent`: The comment a reply answers, or an edited or deleted reply is on.
- `by`: The person who responded, wrote, edited or deleted.
- `version`: The version of the flare it responds to, for a response.
- `body`: The comment's or reply's text after the event; absent for a response or a deletion.
- `at`: When it happened, in RFC 3339 UTC.
- `also`: The other flares a response responds to that the caller can open.

Effects: additive, not idempotent, open-world.

Writes: applies all items or none.

## `flare comments`

List a flare's comments and replies

### Arguments

- `<FLARE>`: The flare whose comments to list. Required.
- `--limit <N>`: Print at most this many rows, up to 2000; without it, text prints at most 20. Default: `2000`.
- `--all`: Print every row

### Examples

List a flare's comments, each followed by its replies.

```sh
flare comments 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6
```

### Columns

- `id`: The comment's or reply's id.
- `parent`: The comment a reply answers; absent for a comment.
- `by`: The identifier of the person who wrote it.
- `at`: When it was written, in RFC 3339 UTC.
- `edited`: When its text last changed, in RFC 3339 UTC.
- `quote`: The page text a comment is about, in the column before its body; absent for a comment on the whole flare, a reply and a deleted comment.
- `body`: This field contains the text of the comment or reply, or null if its author deleted it.

Effects: read-only, open-world.

## `flare comment`

Comment on a flare

### Arguments

- `<FLARE>`: The flare to comment on. Required.
- `--body <TEXT>`: The text, 1 to 8,000 characters. Required, or give `--body-file` in its place.
- `--body-file <FILE>`: A file that holds the text, which is how to send more than one line. Required, or give `--body` in its place.
- `--key <KEY>`: The key that makes a repeat of this call write nothing: 1 to 64 letters, digits, dots, underscores and hyphens; without it, a new random key

### Examples

Comment on a flare.

```sh
flare comment 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6 --body 'Is this final?'
```

Comment with the text of a file; running it again writes nothing new.

```sh
flare comment 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6 --body-file note.txt --key note-1
```

### Columns

- `id`: The comment's or reply's id.
- `flare`: The flare it is on.
- `parent`: The comment a reply answers; absent for a comment.
- `by`: The identifier of the person who wrote it.
- `at`: When it was written, in RFC 3339 UTC.
- `edited`: When its text last changed, in RFC 3339 UTC; absent when it never did.
- `body`: This field contains the text of the comment or reply, or null if its author deleted it.

Effects: additive, not idempotent, open-world.

## `flare reply`

Reply to a comment

### Arguments

- `<COMMENT>`: The comment to reply to, which is not itself a reply. Required.
- `--flare <FLARE>`: The flare the comment is on. Required.
- `--body <TEXT>`: The text, 1 to 8,000 characters. Required, or give `--body-file` in its place.
- `--body-file <FILE>`: A file that holds the text, which is how to send more than one line. Required, or give `--body` in its place.
- `--key <KEY>`: The key that makes a repeat of this call write nothing: 1 to 64 letters, digits, dots, underscores and hyphens; without it, a new random key

### Examples

Reply to a comment.

```sh
flare reply 8d1f0c2a9b7e4c53a6f20e1d4b9c7a85 --flare 3f9c0a17e2b44d6f8a1c5b7e9d20f4a6 --body 'Yes, ship it'
```

### Columns

- `id`: The comment's or reply's id.
- `flare`: The flare it is on.
- `parent`: The comment a reply answers; absent for a comment.
- `by`: The identifier of the person who wrote it.
- `at`: When it was written, in RFC 3339 UTC.
- `edited`: When its text last changed, in RFC 3339 UTC; absent when it never did.
- `body`: This field contains the text of the comment or reply, or null if its author deleted it.

Effects: additive, not idempotent, open-world.

## `flare comment-edit`

Edit a comment or reply you wrote

### Arguments

- `<COMMENT>`: The comment or reply to edit, which only its author may. Required.
- `--body <TEXT>`: The text, 1 to 8,000 characters. Required, or give `--body-file` in its place.
- `--body-file <FILE>`: A file that holds the text, which is how to send more than one line. Required, or give `--body` in its place.
- `--yes`: Proceed without asking for confirmation

### Examples

Replace your comment's text without a question. Its earlier text is not kept.

```sh
flare comment-edit 8d1f0c2a9b7e4c53a6f20e1d4b9c7a85 --body 'Is this final, or a draft?' --yes
```

### Columns

- `id`: The comment's or reply's id.
- `flare`: The flare it is on.
- `parent`: The comment a reply answers; absent for a comment.
- `by`: The identifier of the person who wrote it.
- `at`: When it was written, in RFC 3339 UTC.
- `edited`: When its text last changed, in RFC 3339 UTC; absent when it never did.
- `body`: This field contains the text of the comment or reply, or null if its author deleted it.

Effects: destructive, not idempotent, open-world.

## `flare comment-delete`

Delete a comment or reply you wrote

### Arguments

- `<COMMENT>`: The comment or reply to delete, which only its author may. Required.
- `--yes`: Proceed without asking for confirmation

### Examples

Delete your comment without a question.

```sh
flare comment-delete 8d1f0c2a9b7e4c53a6f20e1d4b9c7a85 --yes
```

### Columns

- `id`: The comment's or reply's id.
- `flare`: The flare it is on.
- `parent`: The comment a reply answers; absent for a comment.
- `by`: The identifier of the person who wrote it.
- `at`: When it was written, in RFC 3339 UTC.
- `edited`: When its text last changed, in RFC 3339 UTC; absent when it never did.
- `body`: This field contains the text of the comment or reply, or null if its author deleted it.

Effects: destructive, not idempotent, open-world.

## `flare search`

Search the shares you can open, newest first

A search reads the shares you own and those granted to you directly or through a team. It searches the shares open to everyone signed in only with --everyone.

A word or a "quoted phrase" matches inside a title, in any case. type:markdown or type:html filters by kind, and from:me, from: an address or from: a name this server knows filters by who shared it. A comma means any of, as in from:ana,me, a leading minus leaves a part out, and a space means every part must match. docs/search.md in the flare repository has more examples.

### Arguments

- `<QUERY>`: The search, such as 'budget -type:html' or 'from:me "review notes"'. It may start with a minus, as in '-from:me'. Required.
- `--everyone`: Also search the shares open to everyone signed in
- `--limit <N>`: Print at most this many rows, up to 500; without it, text prints at most 20. Default: `50`.
- `--all`: Print every row

### Examples

List the shares you can open whose title holds budget, leaving out HTML shares.

```sh
flare search 'budget -type:html'
```

List the 20 newest shares from ana or you whose title holds review notes.

```sh
flare search 'from:ana@example.org,me "review notes"' --limit 20
```

List the shares you can open whose title holds budget, including those open to everyone signed in.

```sh
flare search budget --everyone
```

### Columns

- `id`: The share's id.
- `title`: The share's title.
- `owner`: The owner's identifier.
- `role`: The caller's role: `owner`, `admin` or `reader`.
- `version`: The latest version.
- `created`: When it was created, in RFC 3339 UTC.

Effects: read-only, open-world.

### Exit codes

- `2`: The search has an error, so it did not run.

## `flare files`

Manage a hosted site's image files

### Commands

- [`flare files sweep`](#flare-files-sweep): Delete the image files that no version lists from the hosted site's bucket

## `flare files sweep`

Delete the image files that no version lists from the hosted site's bucket

A failed or interrupted share can leave image files in the bucket that no version lists, and no reader can open them. The sweep deletes each such file stored at least 30 minutes ago, and keeps every file a version lists. One run examines at most 10,000 files. It first finishes each delete of a share that stopped part way at least 30 minutes ago, at most 100 in one run. Run it on a schedule, such as hourly; flare serve runs no sweep.

### Arguments

- `--config <PATH>`: The config file whose hosted.stores names the table and the bucket; without it, $XDG\_CONFIG\_HOME/flare/config.json or \~/.config/flare/config.json
- `--yes`: Proceed without asking for confirmation

### Examples

Delete the files that no version lists from the bucket that /etc/flare/config.json names.

```sh
flare files sweep --config /etc/flare/config.json --yes
```

### Columns

- `examined`: The files it read from the bucket's list.
- `deleted`: The files it deleted, which no version listed.
- `undecided`: The files it left because the table or the bucket did not answer; the next run examines them again.
- `stopped_early`: Whether it stopped at 10,000 files before it examined every file; the next run starts at another random share.
- `deletes_finished`: The deletes of shares that stopped part way, which it finished.
- `deletes_failed`: The stopped deletes it could not finish, because a store did not answer or held an item it could not read. Their shares stay unreadable, and the next run tries them again.
- `unreadable_marks`: The marks of stopped deletes that it could not read, which it skipped.

Effects: destructive, idempotent, open-world.

## `flare people`

Sign one person out of a hosted site

### Commands

- [`flare people sign-out`](#flare-people-sign-out): End every session and revoke every token of one person on the hosted site

## `flare people sign-out`

End every session and revoke every token of one person on the hosted site

The person's next page asks them to sign in, and their next flare command fails with flare::tokens::sign\_in\_needed. The command ends the person's sessions, waits 61 seconds, ends any session they opened meanwhile, deletes their login codes and revokes their tokens. A session it has ended issues no login code, and a code it has deleted buys no token. A person whose account the site's admit rule still admits can sign in again, so suspend or remove the account first; the command warns when it finds a session after the wait. It acts on the table that --config names, and a second run finishes the work of one that stopped.

### Arguments

- `<PERSON>`: The person: an address, or a username on a site under hosted.identity's username\_claim. Required.
- `--config <PATH>`: The config file whose hosted.stores names the table; without it, $XDG\_CONFIG\_HOME/flare/config.json or \~/.config/flare/config.json
- `--yes`: Proceed without asking for confirmation

### Examples

End every session and revoke every token of ana@content.example on the site that /etc/flare/config.json describes.

```sh
flare people sign-out ana@content.example --config /etc/flare/config.json --yes
```

### Columns

- `sessions_ended`: The sessions of the person that it deleted, live or expired.
- `signed_in_during`: Whether the person signed in again during the wait, so that their account still passes sign-in.
- `tokens_revoked`: The unrevoked tokens of the person that it revoked.

Effects: destructive, idempotent, open-world.

## `flare metrics`

Count the metric lines in a flare server's log, by day

The counts come from the metric lines that flare serve writes on standard error when its config sets log.metrics to true. Lines that are not metric lines are skipped and counted.

### Arguments

- `<FILE>`: The log files to read, oldest first; without them, standard input. Takes more than one value.
- `--limit <N>`: Print at most this many rows; without it, text prints at most 20. Default: `10000`.
- `--all`: Print every row

### Examples

Count the metric lines in flare.log by day.

```sh
flare metrics flare.log
```

Count the metric lines of a rotated log and its newer file as JSON.

```sh
flare metrics flare.log.1 flare.log --json
```

### Columns

- `day`: The day, as `YYYY-MM-DD` in UTC.
- `metric`: The metric's name, such as `SharesCreated`.
- `count`: The number of events the metric counted that day.

Effects: read-only, closed-world.

## `flare completion`

Print flare's shell completion script

### Commands

- [`flare completion print`](#flare-completion-print): Print the script that registers flare's completion in a shell

## `flare completion print`

Print the script that registers flare's completion in a shell

The script asks flare for the candidates at each Tab press, so it stays correct when flare's commands change. flare writes no file: load the script from the shell's startup file, or save it where the shell loads completions.

### Arguments

- `--shell <SHELL>`: Print the script of this shell in place of the one that SHELL names. One of `bash`, `elvish`, `fish`, `powershell`, `zsh`.

### Examples

Print the zsh script, which source \<(flare completion print --shell zsh) in \~/.zshrc loads.

```sh
flare completion print --shell zsh
```

Print the fish script, to save as \~/.config/fish/completions/flare.fish.

```sh
flare completion print --shell fish
```

Effects: read-only, closed-world.

## `flare commands`

Explore flare's commands

### Commands

- [`flare commands list`](#flare-commands-list): List a branch of flare's commands with their arguments and examples

## `flare commands list`

List a branch of flare's commands with their arguments and examples

### Arguments

- `<PATH>`: The names of the commands below the root that lead to the branch, such as `books list`. Takes more than one value.
- `--limit <N>`: Print at most this many rows; without it, text prints at most 20. Default: `25`.
- `--all`: Print every row

### Examples

List every command.

```sh
flare commands list
```

List flare serve with its arguments.

```sh
flare commands list serve
```

### Columns

- `path`: The command line that runs the command, such as `shelf books list`.
- `about`: The command's one-line description, or its full description when it has no one-line description.

Effects: read-only, closed-world.

## `flare schemas`

Explore the JSON documents that flare prints

### Commands

- [`flare schemas list`](#flare-schemas-list): List the JSON documents that flare prints, with a description of each
- [`flare schemas show`](#flare-schemas-show): Print the JSON Schema of each document

## `flare schemas list`

List the JSON documents that flare prints, with a description of each

### Arguments

- `--limit <N>`: Print at most this many rows; without it, text prints at most 20. Default: `25`.
- `--all`: Print every row

### Examples

List every document that flare prints.

```sh
flare schemas list
```

### Columns

- `id`: The document's id, such as `shelf/books-list/v1`, which `schemas show` takes.
- `kind`: output when a command prints the document with its schema id, unwrapped when a command prints it without the envelope that holds its schema id, and file when it is a file format that users write and no command prints.
- `form`: stream when a command prints the document as a stream, one document on each line as each row arrives, and document when a command prints it once or it is a file format.
- `description`: What the document holds, in one line.

### Columns that `--long` adds

- `commands`: The command lines that print the document. It is empty for the failure document, which every command prints when it fails with --json, and for a file format.

Effects: read-only, closed-world.

Text: one line per row, `<ID>`; --fields and --long print a table.

## `flare schemas show`

Print the JSON Schema of each document

### Arguments

- `<ID>`: The ids of the documents that `schemas list` lists, separated by spaces. Required. Takes more than one value.

### Examples

Print the JSON Schema of the document that flare shares prints.

```sh
flare schemas show flare/shares/v1
```

### Columns

- `id`: The document's id, such as `shelf/books-list/v1`.
- `schema`: The document's 2020-12 JSON Schema.

Effects: read-only, closed-world.

## `flare skills`

Manage flare's agent skill

### Commands

- [`flare skills install`](#flare-skills-install): Install flare's skills into each agent skills directory that exists
- [`flare skills check`](#flare-skills-check): Check that each installed copy of flare's skills matches this flare
- [`flare skills print`](#flare-skills-print): Print flare's skill

## `flare skills install`

Install flare's skills into each agent skills directory that exists

### Arguments

- `--dir <DIR>`: Install into this skills directory in place of the agent skills directories
- `--force`: Replace a file or a link that install did not write with the skill's own folder

### Examples

Install flare's skills into each agent skills directory that exists.

```sh
flare skills install
```

Install flare's skills, replacing a file or a link that install did not write.

```sh
flare skills install --force
```

### Columns

- `state`: What install did: failed, skipped, written or unchanged.
- `skill`: The skill's name, which names its folder in each skills directory, such as `shelf`.
- `dirs`: The skills directories that share this copy, as named. Directories that resolve to one place through a symbolic link share one copy.
- `reason`: Why install skipped or failed, or what it replaced under --force, such as `linked to /src/shelf/skill`, or null.

### Columns that `--long` adds

- `path`: The SKILL.md file that install wrote or left, or the skill's other file whose write failed, at its real path.

Effects: additive, idempotent, closed-world.

## `flare skills check`

Check that each installed copy of flare's skills matches this flare

### Arguments

- `--dir <DIR>`: Check this skills directory in place of the agent skills directories

### Examples

Report each agent skills directory where flare's skills are missing or differ.

```sh
flare skills check
```

### Columns

- `state`: Whether the copy is the binary's: missing, differs, unreadable, linked or current.
- `skill`: The skill's name, which names its folder in each skills directory, such as `shelf`.
- `dirs`: The skills directories that share this copy, as named. Directories that resolve to one place through a symbolic link share one copy.
- `reason`: Why the copy is missing a file, differs, cannot be read or is linked, such as `written by shelf 0.2.0`, `REFERENCE.md is missing` or `linked to /src/shelf/skill`, or null.

### Columns that `--long` adds

- `path`: The SKILL.md file that was checked, at its real path.

Effects: read-only, closed-world.

## `flare skills print`

Print flare's skill

### Examples

Print flare's skill.

```sh
flare skills print
```

Effects: read-only, closed-world.

## `flare self`

Review flare's own use

### Commands

- [`flare self usage`](#flare-self-usage): Report the patterns in flare's usage log where callers waste effort
- [`flare self figures`](#flare-self-figures): Work with the figures of each command in flare's usage log
- [`flare self runs`](#flare-self-runs): Work with each run in flare's usage log

## `flare self usage`

Report the patterns in flare's usage log where callers waste effort

### Arguments

- `--since <DURATION>`: How far back to read the usage log, such as 12h, 7d or 2w. Default: `7d`.
- `--log <FILE>`: Read this usage log instead of the tool's own
- `--exclude-program <NAME>`: Leave out the runs that a program with this name marked, such as a test runner. Takes more than one value.
- `--limit <N>`: Print at most this many rows; without it, text prints at most 20. Default: `25`.
- `--all`: Print every row

### Examples

Report the findings of the last 7 days.

```sh
flare self usage
```

### Columns

- `finding`: What the pattern is.
- `runs`: The runs that show the pattern.
- `command`: The command path below the tool's name, such as `books show`, or the tool's name for its root command.
- `suggestion`: What the pattern suggests, or the figure that raised it.

Effects: read-only, closed-world.

## `flare self figures`

Work with the figures of each command in flare's usage log

### Commands

- [`flare self figures list`](#flare-self-figures-list): List the figures of each command in flare's usage log

## `flare self figures list`

List the figures of each command in flare's usage log

### Arguments

- `--since <DURATION>`: How far back to read the usage log, such as 12h, 7d or 2w. Default: `7d`.
- `--log <FILE>`: Read this usage log instead of the tool's own
- `--exclude-program <NAME>`: Leave out the runs that a program with this name marked, such as a test runner. Takes more than one value.
- `--context <LABEL>`: Keep only the runs that reported this context, such as project. Takes more than one value.
- `--limit <N>`: Print at most this many rows; without it, text prints at most 20. Default: `25`.
- `--all`: Print every row

### Examples

Print the figures of each command over the last 7 days.

```sh
flare self figures list
```

### Columns

- `command`: The command path below the tool's name, such as `books show`, or the tool's name for its root command.
- `runs`: The runs that did not print a help page.
- `help_pages`: The runs that printed the command's help page.
- `help_before`: The help pages that each run's session read since its last run that printed no help page, summed over the runs.
- `failed`: The runs that failed.
- `p50_out_bytes`: The median of the bytes that the runs wrote to standard output, by the nearest-rank method, or null when no run printed a result.
- `p95_out_bytes`: The 95th percentile of the bytes that the runs wrote to standard output, or null when no run printed a result.

### Columns that `--long` adds

- `refused`: The runs whose command line was refused.
- `p50_ms`: The median of the runs' wall time in milliseconds, by the nearest-rank method, or null when every run printed help.
- `p95_ms`: The 95th percentile of the runs' wall time in milliseconds, or null when every run printed help.
- `cut_short`: The runs whose output a listing or stream cut short, because it showed fewer rows than its total or the output budget stopped it.
- `typed_full`: The runs that typed `--full`.
- `typed_all`: The runs that typed `--all`.
- `typed_long`: The runs that typed `--long`.

Effects: read-only, closed-world.

## `flare self runs`

Work with each run in flare's usage log

### Commands

- [`flare self runs list`](#flare-self-runs-list): List each run in flare's usage log, grouped by session
- [`flare self runs export`](#flare-self-runs-export): Print the records of flare's usage log after a run, oldest first

## `flare self runs list`

List each run in flare's usage log, grouped by session

### Arguments

- `--since <DURATION>`: How far back to read the usage log, such as 12h, 7d or 2w. Default: `7d`.
- `--log <FILE>`: Read this usage log instead of the tool's own
- `--exclude-program <NAME>`: Leave out the runs that a program with this name marked, such as a test runner. Takes more than one value.
- `--context <LABEL>`: Keep only the runs that reported this context, such as project. Takes more than one value.
- `--limit <N>`: Print at most this many rows; without it, text prints at most 20. Default: `25`.
- `--all`: Print every row

### Examples

Print each run of the last 7 days, grouped by session.

```sh
flare self runs list
```

### Columns

- `session`: The run's session, numbered from 1 in the order of each session's first run in the listing's window.
- `step`: The run's place in its session, from 1.
- `command`: The command path below the tool's name, such as `books show`, or the tool's name for its root command.
- `exit`: The run's exit code, or null when the run ended before it exited.
- `code`: The code of the run's failure or refusal, such as `shelf::books::not_found`, or null when the run recorded none.
- `ms`: The run's wall time in milliseconds.
- `out_bytes`: The bytes that the run wrote to standard output, or null when the run did not reach `finish`.

### Columns that `--long` adds

- `at`: When the run ended, in RFC 3339 to the second in UTC, such as `2026-10-11T11:56:40Z`.
- `caller`: The coding agent's id, such as claude-code, person or unknown.
- `flags`: The names of the flags that the caller typed, never their values.
- `help`: Whether the run printed a help page.
- `truncated`: Whether a listing or stream cut the run's output short.
- `trace`: The id of the W3C trace that the run belongs to, as 32 lowercase hex digits.
- `run`: The run's own span id, as 16 lowercase hex digits, which its child runs name as their parent.
- `parent`: The span id of the run's caller, as 16 lowercase hex digits, or null when the run started a new trace.
- `lock_ms`: The milliseconds that the run spent waiting to take locks, or 0 when the tool reported none.
- `context`: The label of the place where the run took place, or null when the tool reported none.

Effects: read-only, closed-world.

## `flare self runs export`

Print the records of flare's usage log after a run, oldest first

### Arguments

- `--after <RUN>`: Print only the records after the run with this span id, the `run` of the last record an earlier export printed
- `--log <FILE>`: Read this usage log instead of the tool's own

### Examples

Print every line of the usage log as JSON.

```sh
flare self runs export --json
```

### Columns

- `gap`: Whether records may be missing before this one, because the run that `--after` named is no longer in the log, so the export printed every record the log holds. Only the first line of an export can be true.
- `record`: The record with every field and value that the usage log stores, including the run's span id under `run`, which `--after` takes, and the keyed hashes of the run's session and command line.

Effects: read-only, closed-world.

Output: one row per line as each arrives, and --json prints one JSON document per line.

Text: one line per row, `<RUN>  <COMMAND>  <EXIT>  [after a gap]`; --fields prints a table.
