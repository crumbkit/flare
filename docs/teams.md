# Teams and group grants

A team is a named group of people that a share can be granted to. A group
grant gives Reader on a share to a team or to everyone signed in. This page
gives the life of a team, of a member and of a group grant. A deployment
keeps its teams in flare's own table, which is the default, or takes them
read-only from its own directory, as
[Teams from the deployment's directory](#teams-from-the-deployments-directory)
says.

## Teams from the deployment's directory

- With `hosted.teams` set to `{"file": "<path>"}` or
  `{"object": "teams/<name>"}` ([hosting.md](hosting.md#the-share-api)),
  flare reads its teams from a teams document that the deployment's own
  sync job writes, such as an export of its directory. The document maps
  each team's name to an entry with two keys: `id`, the id that the
  directory gives the group, and `members`, the list of its members, each
  a person of the deployment's identifier kind: an address, or a username
  under a username claim.

```json
{"teams": {"design": {"id": "03x8tuzt3hqdv5p", "members": ["ana@example.com", "bo@example.com"]}}}
```

- `id` is 1 to 128 visible ASCII characters. It must stay the same while
  the group keeps existing, through a rename or a change of members, and a
  new group must get a new one. Each common directory has such an id: a
  Google Workspace group's `id`, a Microsoft Entra group's object id
  (`id` in Microsoft Graph), an Okta group's `id`, and an LDAP group's
  `entryUUID` (`objectGUID` in Active Directory). A group's email address
  or display name does not qualify, because a new group can take it.
- A document is refused when it names one team twice, gives two teams one
  `id`, or has a team whose entry is a bare list of members, lacks `id` or
  `members`, gives either twice, or has another key. The refusal names the team and what is
  wrong with its entry.

- flare reads the document when `flare serve` starts, and again on the
  first request that finds the copy in memory 60 seconds old. No background
  task runs. Two processes may disagree for up to 60 seconds after the
  document changes.
- A document refused at start stops `flare serve` with
  `flare::teams::document_refused`. A document refused later leaves the
  last good copy in use, and the server logs `teams.document.refused` with
  the reason. No refusal repeats a member: it names the team and the
  member's position in the team's list, counted from 1.
- A read of the document that takes longer than 10 seconds, such as a file
  on a hung network mount, is refused as unreadable, in the same way as a
  read that fails.
- The last good copy stays in use for as long as each later read is
  refused, with no limit on its age. While it does, a change to the
  directory takes no effect: a person the directory removes from a team
  keeps reading the shares granted to that team, and a person it adds
  reads none of them. A process that starts in that time refuses to
  serve. Watch for the `teams.document.refused` log line, which each
  refused read writes, about once a minute on each process that serves
  requests, and fix the document or the sync job when it appears.
- A directory team is active exactly while the document lists it. The team
  table under [Team](#team) applies to teams that flare keeps.
- A grant to a directory team records the team's `id` when it is made,
  and opens only while the document lists the team's name with that `id`.
- A team that leaves the document opens nothing, and its grants show as
  `dormant` in `flare grants`. When the name returns with the same `id`,
  such as after one export that left the group out by mistake, its grants
  open again to the members the document then lists. Until then, granting
  the team again answers `flare::teams::not_found`.
- When the name returns with another `id`, or the document lists the name
  with another `id` without it leaving, as when the directory deletes a
  group and creates a new one of the same name, the old grants stay
  `dormant` and open to no one. The share's owner grants `team:<name>`
  again with `flare grant`, which records the new `id`, or revokes it
  with `flare revoke`.
- When a team's `id` changes while a grant to it is written, that grant
  removes itself and answers `flare::teams::not_found`. A grant to the same
  share that another request wrote with the new `id` after that grant
  stays. When the stores cannot answer after the write, the grant answers
  `flare::shares::unavailable` and may stay; it records the old `id`, so
  it opens only if the team gets that `id` back.
- A grant made before grants recorded an `id` records none, so it opens
  nothing and shows as `dormant` until the owner grants the team again.

| Command | Answer when the teams come from the directory |
| --- | --- |
| `flare teams create`, `add`, `remove`, `transfer`, `delete` | 403 `flare::teams::managed_elsewhere`, and nothing is written. A create or a delete answers before any grant is read or removed |
| `flare teams list` | The caller's directory teams, each with `managed_by: directory`, no owner and no creation time |
| `flare teams show <name>` | The members, to a member; `flare::teams::not_found` to anyone else |
| `--with team:<name>` on `flare share` or `flare grant` | As for a stored team: the caller must belong to the team |
| `flare revoke --with team:<name>` | As for a stored team |

- The CLI gives `managed_elsewhere` no command to run. Its hint says to
  change the team in the organisation's directory.

### Switching between stored and directory teams

- A team grant names only the team, so under the other teams the grant
  would open to whichever team of that name they hold: a grant to a stored
  team `design` of three people would open to a directory team `design` of
  200, and the reverse. The share API's table therefore records, on its
  first start, whether its team grants are made under stored teams or under
  directory teams. A table that holds team grants from before the record
  existed is recorded as stored teams.
- `flare serve` exits with `flare::config::teams_changed`, writing
  nothing, when `hosted.teams` names the other teams and the table still
  holds a team grant. The failure names one such grant, its share and its
  team, and its recovery is the `flare revoke <id> --with team:<name> --yes`
  that the share's owner runs to end it. Its alternative is to set
  `hosted.teams` back.
- To switch, keep serving under the current teams, have each share's owner
  revoke every team grant with `flare revoke --with team:<name>`, then stop
  every process under the current teams and start under the new ones. Each
  start names the next team grant that remains, until none does; the first
  start that finds none records the new teams and serves. Grants to
  people and to everyone are unaffected. A switch between a file and an
  object that hold the same directory's teams is not a switch, because both
  are directory teams.
- The check scans the whole table for a team grant, which happens only on
  a table's first start and on a start under the other teams.

| Limit | Counts | When it is hit |
| --- | --- | --- |
| 4 MiB | Bytes of the document | The document is refused |
| 2,000 | Teams in the document | The document is refused |
| 5,000 | Members of one team | The document is refused |
| 32 | Teams one person belongs to, as for stored teams | The document is refused, naming the team and the member's position |
| 60 s | Age of the copy in memory before a request reads the document again | Processes may disagree for up to this long |

- An app that embeds flare-core passes its own source of teams to
  `Flares::with_teams`: flare-core's `DocumentTeams` over any
  `TeamsDocument`, or its own `Teams`. The `Teams` suite in
  `flare_core::contract::teams` checks a source, and runs against
  `FlareTeams`, `NoTeams` and `DocumentTeams`.

## Deleting a team

- `flare teams delete <name> --yes` removes the team's grant from every
  share it was granted on, then removes its members, then removes the team.
  The name is then free, and a new team of that name gets none of the old
  team's access.
- The server finds the team's grants through the team's list of grants
  across shares, its team-to-shares index (see Stored items below).
- The delete first marks the team `deleting`. From then on the team opens
  nothing, and its name stays taken until the delete finishes.
- One `DELETE /api/teams/<name>` removes at most 200 grants and answers
  `finished: false` when more remain. `flare teams delete` repeats the call
  until the answer says `finished: true`, at most 1,000 times (200,000
  grants), and otherwise names the command that goes on.
- A delete that fails midway answers `flare::teams::unavailable` and leaves
  the team `deleting`. The owner runs the same delete again, and it goes on
  from the grants that remain.
- The team's activity index entries for each share go before that share's
  grant does, so a delete that stops leaves every remaining grant listed
  for the repeat.

## Transferring a team

- `flare teams transfer <name> --to <person> --yes` hands the team to one
  of its members, who becomes its owner. The former owner stays a member
  and may leave.
- Only the owner transfers. A member gets `flare::teams::forbidden` (403),
  and anyone outside the team gets `flare::teams::not_found` (404).
- A person who is not a member gets `flare::teams::not_a_member` (409). The
  CLI's recovery is `flare teams add <name> --with <person>`.
- A new owner who already owns 20 active teams gets
  `flare::teams::too_many_owned` (409), and the team keeps its owner.
- A repeat that finds the person already the owner answers the team as it
  is.

## Commands and routes

| Command | Route | Who may |
| --- | --- | --- |
| `flare teams create <name>` | `POST /api/teams` | A person the deployment's creators rule allows, which by default is everyone the admit rule admits |
| `flare teams add <name> --with <people>` | `POST /api/teams/<name>/members` | The team's owner |
| `flare teams remove <name> --with <people> --yes` | `DELETE /api/teams/<name>/members` | The team's owner, or a member removing only themself |
| `flare teams list` | `GET /api/teams` | Anyone signed in; it lists their own teams |
| `flare teams show <names>` | `GET /api/teams/<name>` | The team's owner and members |
| `flare teams transfer <name> --to <person> --yes` | `PUT /api/teams/<name>/owner` | The team's owner |
| `flare teams delete <name> --yes` | `DELETE /api/teams/<name>` | The team's owner |
| `flare share` or `flare grant` with `--with team:<name>` | `POST /api/shares`, `POST /api/grants/<id>` | The share's owner; an Admin who is a member of the team |
| `flare share` or `flare grant` with `--with everyone` | the same | The share's owner |
| `flare revoke <id> --with <who> --yes` | `DELETE /api/grants/<id>` | The owner for any grant; a person for their own grant; an Admin for the person grants an Admin may end and for a team the Admin belongs to |
| `flare grants <id>` | `GET /api/grants/<id>` | The share's owner and its Admins |
| `flare shares --with-me --everyone` | `GET /api/shares?scope=with-me&everyone=true` | Anyone signed in |

- A team name has 1 to 40 characters from `a` to `z`, `0` to `9` and `-`.
  The `flare teams` commands refuse any other name before they sign in,
  naming the `<NAME>` argument, and exit with code 2.
- `flare teams show` takes up to 100 names and prints every team that it
  finds, in the order of the names, each followed by its members. A name
  that no team of the caller has fails alone with `flare::teams::not_found`,
  which names that name, and the command exits with code 1. Its JSON holds
  one entry for each team found under `data`, with the team's `members`,
  and one entry for each failed name under `failures`.
- A server whose teams come from the deployment's directory answers each
  team change with `flare::teams::managed_elsewhere` (403). A create or a
  delete on such a server changes no grant before it answers.
- `flare shares --with-me` lists shares granted to the caller directly and
  through their active teams. It adds the shares granted to everyone only
  with `--everyone`.
- A revoke of a grantee that holds no grant changes nothing and succeeds.
- `flare teams add` and `flare teams remove` resolve every person they
  name before the first write, so a change that names one address or
  username the deployment refuses answers that refusal and writes nothing.
- A store failure or a limit that stops an add or a remove after some
  people were written answers its refusal with a `changed` member that
  names those people, as the success answer's `changed` does. Running the
  same command again changes only the people still missing.
- `flare grants`, `GET /api/grants/<id>` and the "with" line of the
  reading page at `/s/<id>` show a share's Admin the grant to a team the
  Admin does not belong to as `team:*`, so no one outside a team learns
  its name. The share's owner sees every name.
- A name that is not a team the caller belongs to answers
  `flare::teams::not_found` (404). The CLI's recovery is
  `flare teams list`, and its alternative is to ask the team's owner to add
  the caller.
- A share or a grant checks every team it newly names before its first
  write, so one team that the caller is not in, that is missing or whose
  name is malformed answers `flare::teams::not_found` and writes no grant.
  That refusal, and a refusal of a person's address or username, holds a
  `recipient` member with the `with` identifier exactly as the request
  sent it, such as `team:desgin`. A team that is missing and one that the
  caller is not in give the same answer.
- The owner who tries to leave their own team gets
  `flare::teams::owner_cannot_leave` (409). The owner transfers the team
  to another member first, or deletes the team. The CLI's recovery is
  `flare teams delete <name> --yes`.
- A reader who revokes their own address on a flare that reaches them
  only through a team or an everyone grant holds no grant of their own to
  end, and gets `flare::grants::through_team` (409). Nothing changes, and a
  repeat gets the same answer. The reader leaves the team with
  `flare teams remove <name> --with <their address>`, which also ends
  their access to everything else shared with that team, or asks the
  flare's owner to revoke the team or everyone grant.

## Limits

| Limit | Counts | When it is hit |
| --- | --- | --- |
| 256 members | The people in one team, the owner included | `flare::teams::too_many_members` (409); the add stops at the person who passes the limit, and the refusal's `changed` names the people added before |
| 20 teams owned | The active teams one person owns | `flare::teams::too_many_owned` (409); the create or the transfer writes nothing |
| 32 teams joined | The active teams one person belongs to | `flare::teams::too_many_joined` (409); the add stops at that person, and the refusal's `changed` names the people added before |
| 200 grants a call | The grants one `DELETE /api/teams/<name>` removes | The answer says `finished: false`; the next call goes on |
| 1,000 calls | The delete calls one `flare teams delete` makes | The command prints `finished: false` and names itself as the next step |

- The owner frees room by removing members or deleting a team.
- The owned and joined counts are read before the write. Writes that race
  can each pass the check, and each racing write can take the person one
  team over the limit.
- A team may hold grants on any number of shares. Each share holds at most
  256 grants, and each team grant counts as one of them.

## Who a group grant opens a share to

- A team grant opens the share to each present member of the team while the
  team is active.
- An everyone grant stores the audience that the server's admit rule had
  when the grant was made:

| Admit rule when granted | Stored audience | Opens the share to |
| --- | --- | --- |
| `domain` | that domain | Each signed-in address at that domain |
| `emails` or `usernames` | `admitted` | Each signed-in person, while the admit rule is a list; adding a person to the list widens the grant to that person |
| `anyone` | none | Nothing; the grant is refused with `flare::grants::everyone_unbounded` (409) |
| `anyone`, with `hosted.everyone_signed_in` on | `signed-in` | Each signed-in person while the setting is on, and no one while it is off |

- Sign-in still applies: the admit rule decides who can sign in, and a
  group grant never opens a share to a person who cannot sign in.
- A person's direct grant, their team grants and an everyone grant all give
  Reader at most. The highest role a person holds through any of them
  applies.
- Activity reads a team's and everyone's activity index entries as well as
  the caller's own, and checks the caller's standing on each flare and
  each response. [activity.md](activity.md) gives the group entries.

## Team

| State | Entered when | Leaves to | Stored |
| --- | --- | --- | --- |
| absent | Always, and again once a delete finishes | active | Nothing |
| active | A creator creates it with a name no team has | deleting | `TEAM#<name>` `META` with owner, created, state, member count and `team_id` |
| deleting | The owner deletes it | absent | The same item with state `deleting`, while the grants and then the member pairs are removed |

- A transfer changes the owner of an active team and leaves it active.
- A team created by flare from the first release after 0.1.0 on gets an
  id, `f` and 26 base32 characters from 128 random bits, stored as
  `team_id`. The id stays with the team until it is deleted, and no
  command or page shows it. A team created by 0.1.0 has no id, and
  nothing gives it one.
- A grant to a team records the team's id, or none for a team without
  one, and opens only while the active team of that name has the id the
  grant recorded. Otherwise it shows as `dormant` in `flare grants`.
- After a return to flare 0.1.0, which reads no team id, a grant made
  there to a team that has an id records none, so it opens nothing and
  shows as `dormant` once a later version serves again. Grants that a
  later version made to such a team also open nothing while 0.1.0
  serves. The share's owner grants the team again to restore access.

## Member pair

| State | Entered when | Leaves to | Stored |
| --- | --- | --- | --- |
| absent | Always | present | Nothing |
| present | The create adds the owner, or the owner adds the person | absent | `TEAM#<name>` `M#<email>` and `MEMBER#<email>` `T#<name>`, written in one transaction with the member count |
| absent | The owner removes the person, the person leaves, or a delete finishes | present, after a new add to an active team | Both items deleted in one transaction with the member count |

- The owner cannot leave their own team, and the attempt answers
  `flare::teams::owner_cannot_leave`. The owner transfers or deletes the
  team instead.

## Group grant

| State | Entered when | Leaves to | Stored |
| --- | --- | --- | --- |
| absent | Always | active | Nothing |
| active | The share's owner, or an allowed Admin, grants a team or everyone | absent | `G#team:<name>` or `G#everyone` on the share, plus an entry in the team-to-shares index under `TEAM#<name>`, or under `EVERYONE`, written in one transaction; an everyone grant and its entry hold the audience |
| absent | The grant is revoked, or the team's delete removes it | active, after a new grant | The grant and its index entry deleted in one transaction |

- While its team is `deleting`, a team grant opens nothing, and
  `flare grants <id>` shows it with state `dormant` until the delete
  removes it.

## Stored items

| Item | Key | Holds | Written | Removed |
| --- | --- | --- | --- | --- |
| Team-to-shares index entry | `TEAM#<name>`, `E#<inverted grant time>#<share id>` | The role (always Reader), the granter's address and the grant time | With the team grant, in one transaction | With the grant, by a revoke or by the team's delete |
| Team activity entry | `ACT#team:<name>`, `A#<flare>#<position>`, and its marker `R#<response>#<flare>` | The response, the flare, the flare's version and the link time | When the team holds both a response and the flare it responds to | When the team's grant on the response ends |
| Everyone activity entry | `ACT#everyone`, as above | As above | When everyone holds both shares | When the everyone grant on the response ends |

- The server reads the team-to-shares index to list a member's shares with
  `flare shares --with-me`, and to find the grants a delete removes. No
  route returns the index itself.
- An operator with access to the AWS account can read every item. The
  granter's address in an index entry is personal data.

## Crash points

1. A create whose outcome is unknown is repeated. The team item and the
   owner's member pair go in one transaction, so a repeat finds the team
   whole or finds nothing. A repeat by the team's owner answers the active
   team as it is. A create by anyone else of a name in use answers
   `flare::teams::name_taken`.
2. An add, remove or transfer whose outcome is unknown is repeated. The two
   pair items and the count change together, so they never disagree, and a
   repeat of a finished add, remove or transfer changes nothing.
3. A delete that stops after it marks the team `deleting` answers
   `flare::teams::unavailable`. The team opens nothing. The owner repeats
   the delete, which removes the grants that remain, then the member pairs,
   then the team.
4. A delete that stops after removing a share's activity entries and
   before removing that share's grant leaves the grant listed, and the
   repeat removes it.
5. A grant and its index entry are written in one transaction, and a
   revoke deletes both in one transaction, so an index entry never
   outlives its grant.
6. A team grant reads the team's creation time before and after its
   write. When the team was deleted in between, the grant removes itself
   and answers `flare::teams::not_found`. When that removal fails too, the
   grant stays under a name with no team; the next create of that name
   removes the grants still listed under it before it creates the team.
   One create removes at most 200 of them. When more are left, the create
   makes no team and answers `flare::teams::unavailable`, and running
   `flare teams create` again removes the next 200.

## Invariants

- Each request reads standing with consistent reads, so a removal, a
  transfer or a delete applies to the next request.
- A group grant never opens a share to a person the admit rule does not
  admit. An everyone grant also checks the audience stored on the grant.
- A team created with a freed name holds no grant that an earlier team of
  that name held.
- An everyone grant gives Reader only, and only the share's owner makes or
  ends it.
