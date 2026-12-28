# The sharing dialog

The owner of a flare, and each admin of it, shares it from the reading
page. The Share button in the page's header opens a dialog that adds
people, teams and everyone signed in, suggests the people the caller shared
with before, and lists who can read the flare now, with a Remove on each
row. A reader of the flare sees no Share button.

## What the dialog does

- The field takes a person, as an email address or a username, whichever
  the deployment names people by, or `team:<name>` for a team the caller
  belongs to. Text of neither shape stays as typed, and the server resolves
  it or refuses it when the caller presses Share.
- Share sends every pick and the everyone box in one
  `POST /api/grants/<id>`. A Share takes at most 64 picks. A refused name
  turns red and stays in the field with the reason and its failure code
  under it, and the other picks stay. When the server does not answer,
  every pick stays and Try again sends them again. The list of grants is
  read again after every Share, because a request that failed part way may
  have written some grants.
- Remove asks in its row before it sends `DELETE /api/grants/<id>` for
  that one grant. The owner may remove every grant. An admin may remove
  Reader grants only. A grant to a team the caller is not in shows as "A
  team you are not in" and has no Remove.
- Only the owner sees the everyone box. Its line names the audience an
  everyone grant would record, such as a mail domain. The box is off when
  the deployment's admit rule lets anyone sign in, and an admin sees a line
  that says only the owner can share with everyone.
- On a screen narrower than 640 pixels the dialog fills the screen.

## Suggestions

flare has no directory of a deployment's people. The dialog suggests the
people the caller shared with before, from the caller's own list of past
recipients, and the teams the caller belongs to.

- `flare share` and `flare grant`, and the dialog's Share, record each
  person they granted in the granter's list. Teams and everyone are not
  recorded. A list that cannot be written leaves the grant, and the server
  logs how many people were not recorded without naming them.
- The list keeps the 200 people the granter shared with most recently. A
  share to a 201st person deletes the person shared with longest ago.
- `GET /api/recipients?q=<text>&limit=<n>` answers the people whose
  identifier contains `q`, most recently shared first, then most shared.
  `q` is at most 254 bytes, and `limit` is 1 to 20, 8 by default.
- `DELETE /api/recipients/<person>` forgets one person. It changes no
  grant, and a later share records the person again.
- `flare recipients list` and `flare recipients forget <person>` do the
  same from the command line.
- Only the granter reads their own list. An operator with access to the
  table can read every list.

## Deleting a flare

The owner deletes a flare with `flare delete <share>`. The command asks
first, naming the flare's title and how many versions it has, and the
question says that the text, every version, the images, the comments and
every grant are erased for everyone, that this cannot be undone, and that
backups of the site may keep the text for a time. `--yes` answers in
advance. With `--no-input` and no `--yes`, the command sends nothing and
fails. An admin or a reader of the flare is refused as for a flare that
does not exist. The site's operator can delete any flare, as
[hosting.md](hosting.md#deleting-a-share) says; site admins have no
delete in the browser.

- From the moment the delete begins, the flare's link answers not found,
  and lists, search, the inbox and every grantee's list leave it out. A
  reading page that is already open keeps what it loaded; a reload
  answers not found, and a comment from it gets the line that says the
  person no longer has access.
- A response that the deleted flare made to another flare leaves that
  flare's activity and response list, and the other flare stays.
- Apart from the server's log line that names its id, flare keeps no
  record that the flare existed.
- A delete that stopped part way leaves the flare unreadable. Its owner
  reads it as `flare::shares::deleting`, and the same command finishes
  it.

## Browser access

The grant routes, `GET /api/teams` and the recipient routes take the
session cookie of a page on the same site, as the comment routes do. A
browser's request must carry `Sec-Fetch-Site: same-origin`, and a write
must also carry the site's exact Origin and `Content-Type:
application/json`, or the server answers 403 with
`flare::requests::wrong_origin`. A request with a bearer token reads no cookie.
