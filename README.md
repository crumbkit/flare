# flare

flare shares Markdown and HTML files with named people through a server you
run, and those people read and discuss the files in the browser.

flare is under construction. `flare serve` runs the hosted site behind a TLS
proxy, with its shares in the DynamoDB table and the S3 bucket that
`hosted.stores` names. `flare share` and the other commands share files
through it with named people.

| Crate | Holds |
| --- | --- |
| `flare-core` | The validated types, the traits, the services, in-memory stores, and the contract suites that every implementation of a trait runs. |
| `flare-contract` | The share API's request, response and problem types, and their JSON Schema in `schema/`. |
| `flare-auth-oidc` | An `Authenticator` that signs people in with an OpenID Connect provider such as Google. |
| `flare-auth-loopback` | An `Authenticator` for the person who runs a local server, with launch codes and per-launch host names. |
| `flare-aws` | The share, grant, file, token and response stores in DynamoDB and S3. |
| `flare-render` | Pure functions that check and render pages and their edit forms. |
| `flare-server` | The HTTP server: the routes, the sign-in hand-over and the share API. |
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
standard error for each request, share, page view, sign-in and refusal.
It is off without the key. [docs/metrics.md](docs/metrics.md) lists the
metrics and how to read them.

See [AGENTS.md](AGENTS.md) for how to work on the repository. flare is
licensed under MIT or Apache-2.0, at your option.
