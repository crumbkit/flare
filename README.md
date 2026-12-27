# flare

flare shares Markdown and HTML files with named people through a server you
run, and those people read and discuss the files in the browser.

`flare serve` runs the hosted site behind a TLS proxy, with its shares in the
DynamoDB table and the S3 bucket that `hosted.stores` names. `flare share`
and the other commands share files through it with named people.

| Crate | Holds |
| --- | --- |
| `flare-core` | The validated types, the traits, the services, in-memory stores, and the contract suites that every implementation of a trait runs. |
| `flare-contract` | The share API's request, response and problem types, and their JSON Schema in `schema/`. |
| `flare-auth-oidc` | An `Authenticator` that signs people in with an OpenID Connect provider such as Google. |
| `flare-aws` | The share, grant, file, token and response stores in DynamoDB and S3. |
| `flare-query` | The parser of `flare search` queries. |
| `flare-render` | Pure functions that render shares, the comparison of two versions and the pages of a share's dry run. |
| `flare-server` | The HTTP server: the routes, the hosted sign-in and the share API. |
| `flare-cli` | The `flare` command. |

## The flare command

`flare serve` runs a hosted site, and `flare share` shares a Markdown or
HTML file with named people.
[crates/flare-cli/docs/commands.md](crates/flare-cli/docs/commands.md) lists
every command with its arguments and examples, as `flare <command> --help`
does. Every failure prints a code, such as `flare::shares::not_a_creator`, and
the next step. [docs/custom-cli.md](docs/custom-cli.md) shows how to build a
flare that signs in to your own server by default.
[docs/environment.md](docs/environment.md) lists every environment variable
that flare reads.

### The config file

`flare serve` reads `--config <path>`, else
`$XDG_CONFIG_HOME/flare/config.json`, else `~/.config/flare/config.json`,
and needs its `hosted` section; [docs/hosting.md](docs/hosting.md) gives
that section. The share commands read the `client` section of the same
file. Every object refuses unknown keys, including `client_secret`: the
secret comes from the file `oidc.client_secret_file` names.
[docs/tokens.md](docs/tokens.md) gives the life of a CLI token, and
[docs/comments.md](docs/comments.md) the life of a comment and a cursor.

`"log": { "metrics": true }` makes `flare serve` write a metric line on
standard error for each request, share, sign-in and refusal.
It is off without the key. [docs/metrics.md](docs/metrics.md) lists the
metrics and how to read them.

### The usage log

Each run of the `flare` command appends one line, of at most 1 KiB, to
`usage.jsonl` in flare's folder of the state directory: that is
`$XDG_STATE_HOME/flare/`, which is `~/.local/state/flare/` on most
machines. The line holds the command path, the names of the flags typed,
the exit code and failure code, the duration, the bytes printed, the time
spent waiting for a lock, the program that ran flare (such as
`claude-code`, or the name that `FLARE_PROGRAM` gives), flare's version,
trace ids, and keyed hashes of the session and of the whole argument list.
It holds no argument value, file path, URL, address, share id or error
text. A value or a path that the caller typed appears only inside the hash
of the argument list. The hashes' key is `usage.key` in the same folder. A
`flare serve` run writes its own line when it stops, and the requests it
answers write nothing.

The folder is readable only by its owner (mode 0700), and so are its files
(mode 0600). Lines have no age limit. When the file grows past 10 MB, the
next run keeps its newest 5 MB. Nothing uploads the log. The `flare self`
commands read it back.

`FLARE_USAGE_LOG=off` turns the log off, and so does any non-empty value
other than `1`, `on`, `true` or `yes`, in any letter case. An empty value
leaves the log on. A run with the log off writes no line and creates no
folder. `CRUMBKIT_USAGE_LOG` no longer turns the log off.

See [AGENTS.md](AGENTS.md) for how to work on the repository. flare is
licensed under MIT or Apache-2.0, at your option.
