# Login codes and CLI tokens

`flare login <server>` signs a person in to a hosted flare in the browser and
gives the command a token. The command sends the token as a bearer header on
every share API request. This page gives the life of a login code and of a
token. A config whose `client` section names a token command gives the
command its token from that program instead, and saves nothing;
[sign-in.md](sign-in.md) describes it.

## How a login runs

1. The command runs the Keychain program once, to look up the server's item
   without its secret. A program that does not start ends the login with
   `flare::keychain::unavailable`. A `login.json` of a later version
   ends the login too, unless it is longer than 4 KiB: flare does not read
   such a file, and the login replaces it.
2. The command picks the label and records it in
   `<state home>/flare/labels.json` under the server's origin.
3. The command listens on a free port of 127.0.0.1, picks a code of 8
   letters and digits such as `KPWD-7RQM`, prints it with two more lines on
   standard error, and opens
   `<server>/cli/login?port=<port>&state=<random>&code=<code>` in the
   browser. The code leaves out 0, O, 1, I and L.
4. The browser signs in with Google if it is not signed in, and the server
   shows a confirmation page with the account, the token's life and the
   code. The page issues no login code. When the person presses Allow, the
   page's form posts to `POST /cli/login`, and the server issues a login
   code and sends the browser to `http://127.0.0.1:<port>/callback` with
   the code and the state. When the person presses Cancel, the server sends
   the browser to the callback with the state and `cancelled=1`, and the
   command stops at once.

   The page's form carries a token that the site seals under its sealing
   keys. The token holds the session that drew the page, the command's
   port, state and code, and the time the page was drawn, so any server of
   the site can answer the post. The port, state and code of the answer
   come only from that token. The server answers a refused post in one of
   these ways:
   - A post from another origin, or one without `Sec-Fetch-Site:
     same-origin`, gets 403 `request::origin`.
   - A post with no session gets 401 `auth::sign_in_needed`.
   - A post by a person the admit rule does not admit gets 403
     `auth::not_admitted`.
   - A post whose body holds a field other than `token` and `answer`, more
     than one of either, or an `answer` other than `allow` or `cancel` gets
     400 `forms::bad_post`.
   - A post with no token, a token that does not open, a token drawn 5
     minutes ago or more, a token another session drew, or a token this
     server already took gets 410 and a page that says the sign-in page
     expired or was already used.
   - A post that arrives while the key store does not answer gets 503
     `forms::unavailable`.

   Each server remembers the tokens it took for 5 minutes, so a page works
   once on each server. A second post of the same page that reaches
   another server within the 5 minutes issues a second login code to the
   same person's command on the same port. When the sealing key is
   rotated, the older key stays readable for an hour, so a page drawn just
   before a rotation still works.
5. The command checks the state and posts the code and a label to
   `POST /api/tokens/exchange`. The server marks the code used and answers
   a new token.
6. The command saves the token in the Keychain, as the generic password of
   the service `flare-cli` and the account that is the server's origin. It
   writes the server, the token's id, the label and the owner to
   `<state home>/flare/login.json`, with mode 0600.
7. When `login.json` named another server, the command revokes that
   server's token with `DELETE /api/tokens/{id}` and deletes it from the
   Keychain, because `login.json` holds one login and no flare command
   reads that token any more. The new login is saved first, and the
   command waits up to 5 seconds for that server. A server that does not
   answer in time leaves the earlier token in the Keychain and active
   until it expires or the next login to that server revokes it by its
   label. When the earlier server refuses the revocation or does not
   answer in time, the command still succeeds and prints one line on
   standard error: "flare could not revoke the token of the earlier login
   to `<server>`, so that token stays active there until it expires or the
   next flare login to that server revokes it". The line names the earlier
   server by its scheme, host and port, and holds no token, code or path.

- The command waits 300 seconds for the browser, then fails with
  `flare::login::failed`. It reads one connection to its port at a time
  and gives each one 5 seconds to send its request, so a connection that
  sends nothing does not hold the browser's callback behind it.
- The label is `--label`, else the label of the last login to that server
  in `labels.json`, else `flare-cli-<8 hex>`. A label is 1 to 64 visible
  ASCII characters and spaces. The command checks `--label` before it
  records it or opens the browser, and refuses any other label with
  `flare::login::invalid_label`. A label in `labels.json` that breaks the
  rule counts as none, because no token has it, so the login draws a new
  label.
- The server revokes an owner's older token with the same label when it
  issues a new one. The label is recorded before the exchange, so the next
  login also revokes a token that the command never received or never
  saved.
- The token is written to the Keychain program's standard input, never on
  a command line.

## The files on this computer

`login.json`, `labels.json` and the `cursors.json` of
[comments.md](comments.md) are JSON objects in `<state home>/flare` whose
`version` is 1. A command that changes `labels.json` or `cursors.json`
holds the lock file `labels.lock` or `cursors.lock` beside it from its
read to its write, so two commands that run at once both keep their
change. It waits up to 5 seconds for another command's lock. When the
other command still holds it, the command fails with `flare::state::busy`,
which says another flare command is changing the file, and its recovery is
to run the command again when that one finishes. A command that needs a file it cannot use
fails with `flare::state::unusable`, and the failure names the step that
repairs it:

| The file | The step |
| --- | --- |
| Any of the three has a version above 1 | Upgrade flare |
| `login.json` has no version, is not JSON, is longer than 4 KiB, holds other fields, holds a `token_id` that is not 32 lower-case hexadecimal characters, or holds a `server` that is not an `https` origin or a loopback `http` origin | Sign in again with `flare login <server>` |
| A sign-in would make `login.json` longer than 4 KiB | Check that the server runs flare, because a flare server's answer fits |
| `cursors.json` has no version, is not JSON, passes 64 KiB or holds other fields | Delete the file and run the command again |
| `labels.json` has no version, is not JSON, passes 64 KiB or holds other fields | Note the label it gives for the server, delete the file and run `flare login <server> --label <label>` |

- A login after `labels.json` is deleted gets a new label unless `--label`
  gives the earlier one. With a new label the server does not revoke the
  token of the login before it, and that token stays valid until it expires
  or `DELETE /api/tokens/{id}` revokes it. With the earlier label, the same
  person's login revokes that token.
- A computer whose three files an earlier build wrote needs these steps, in
  this order:
  1. Note the label that `labels.json` gives for each server.
  2. Delete `labels.json` and `cursors.json`.
  3. Run `flare login <server> --label <label>`, which replaces
     `login.json`. If `labels.json` gave labels for several servers, repeat
     this step for each server with its own label, and do the server that
     your commands use last.
- `flare activity --since-last` after `cursors.json` is deleted starts from
  the cursor that the server keeps under the same name.

## Login code

| State | Entered when | Leaves to | Stored |
| --- | --- | --- | --- |
| issued | A signed-in browser finishes the `flare login` redirect | used, expired, deleted | SHA-256 hash, owner address, CLI loopback port, expiry 60 seconds after issue |
| used | The CLI exchanges the code at `POST /api/tokens/exchange` | deleted | The used mark, kept until the expiry passes, then deleted |
| expired | 60 seconds pass with no exchange | deleted | Treated as absent on read; DynamoDB's time-to-live deletes the item |
| deleted | An operator's `flare people sign-out` of the owner, or the time-to-live | none | Nothing |

- The server checks its `admit` rule both before issuing a code and when
  exchanging it. Under an `emails` rule, a person the list does not name
  gets 403 `auth::not_admitted` from `/cli/login`, with a line that says
  the `flare` command cannot sign in as their account and that Ctrl-C stops
  it; exchanging their code
  returns 403 `flare::tokens::code_refused`.
- Under flare's own sign-in, the server writes a code only while the
  browser's session item exists, in the same transaction, so a session
  that an operator's `flare people sign-out` ended issues no code. Behind
  a sign-in proxy, flare keeps no session item and writes the code
  without that check.
- An exchange judges the code's expiry by the time at which its request
  body has arrived. It writes the token only while the code item still
  holds the used mark of this exchange, in the same transaction as the
  token, so a code that `flare people sign-out` deleted buys no token and
  the exchange answers 403 `flare::tokens::code_refused`.
- A code item carries `expires_at`, the attribute the table's time-to-live
  setting reads. DynamoDB deletes an expired item some time after its
  expiry, usually within a few days. Every read compares the expiry with the
  clock, so the delay changes nothing a person sees.

## Token

| State | Entered when | Leaves to | Stored |
| --- | --- | --- | --- |
| active | A code exchange succeeds | revoked, expired | SHA-256 hash, owner address, label, created time, expiry 90 days after creation, the expiry again in `expires_at`, and under a `domain` rule that rule's domain |
| revoked | `flare logout`, `DELETE /api/tokens/{id}` by its owner, a new token for the same owner with the same label, or an operator's `flare people sign-out` | expired | Revoked time; the hash stays so a revoked token answers 401, and `expires_at` does not change |
| expired | The expiry passes | none | Treated as unusable on read; DynamoDB's time-to-live deletes the item and its label slot |

- A request with an expired, revoked or unknown token answers 401
  `flare::tokens::sign_in_needed`. The command prints `flare login <server>`
  as the next step.
- A token item and the label slot that names it carry the token's expiry in
  `expires_at`, and a revoke leaves it as it is. A new login with the same
  label moves the slot to the new token's expiry, and the old token keeps
  its own. DynamoDB deletes both some time after the expiry, usually within
  a few days, and then the server keeps no record that the token existed: a
  request with it answers the same 401 as an unknown token, and an operator
  cannot look it up. Export the table for a longer record of who signed in.
  Items that an earlier build wrote have no `expires_at`, and
  [hosting.md](hosting.md) gives the commands that add it.
- An active token authenticates only while the server's `oidc.admit` rule
  admits its owner's address, and the server checks this on every request.
  Under an `emails` rule, once the server runs with the owner's address
  taken off the list, every token of that owner answers 401
  `flare::tokens::sign_in_needed`, and the stored token does not change.
  If the address goes back on the list before the token expires, the token
  works again.
- One request needs no admission: `DELETE /api/tokens/{id}` whose bearer
  is the token with that same id revokes it and answers 204, whether or
  not the rule admits the owner. So `flare logout` ends the token on the
  server after its owner leaves the rule, and the token stays refused if
  the owner is listed again. That token gets 401 on every other route and
  on a revoke of any other token. Under `hosted.identity`'s `username_claim`, the rule admits
  the owner when it lists the username or the verified email kept beside
  it.
- Under a `domain` rule a token made under another rule answers 401
  `flare::tokens::sign_in_needed`. Under a `domain` or `anyone` rule the
  server cannot tell from an address whether its account still belongs to
  the domain, so a token made under the current rule keeps working until it
  expires, its owner revokes it, or an operator runs
  `flare people sign-out`, as docs/hosting.md's offboarding steps say.
- `flare logout --yes` revokes the token whose id the Keychain's token
  holds, deletes the Keychain item and forgets `login.json`. A token the
  server no longer knows still counts as logged out. `revoked` is false
  when the Keychain held no token. With a token command and no saved login
  it revokes nothing, sends no request and prints `revoked: false`.

## Crash points

1. The server crashes after it marks the code used and before it writes the
   token. The code is spent and no token exists. The CLI gets an error and
   the person runs `flare login` again.
2. The server writes the token and the response is lost. The token is
   active and unknown to the CLI. The next `flare login` with the same label
   revokes it.
3. The Keychain refuses the save. The token is active and unused. The next
   `flare login` revokes it.
4. Two exchanges of one code race. The store marks the code used with a
   conditional write, so exactly one exchange wins and the other gets
   `flare::tokens::code_refused`.
5. The command stops after it saves the new token in the Keychain and
   before it writes `login.json`, or the write fails. `login.json` still
   names the token of the earlier login to that server, which the
   exchange revoked by its label. `flare logout` revokes the id at the
   start of the Keychain's token, so it revokes the new token, and it
   uses the id in `login.json` only when the token holds none.

## Invariants

- The server never stores a raw code or token, and never logs one.
- A code is marked used before the token it buys is written.
- An expired or revoked token never authenticates, nor does a token whose
  owner the admit rule no longer admits, and the check runs on every
  request.
- A token authenticates as its owner's verified address and no other.
- Login codes and tokens live in the DynamoDB table, so they survive a
  server restart. Browser sessions also survive a restart.
