# Environment variables

The `flare` command reads the variables in the first table when it runs.
It reads each one once, when it starts. A variable that is set to an empty
value counts as unset.

| Variable | What it is for | Form | When it is unset or empty | When flare cannot use it |
| --- | --- | --- | --- | --- |
| `FLARE_KEYCHAIN` | The program that `flare login` and the share commands use to store and read the CLI token, in place of macOS's `/usr/bin/security` | A path to a program that takes the arguments of `security` | flare runs `/usr/bin/security`. Linux has none, so `flare login` there needs this variable or a token command | The command fails with `flare::keychain::unavailable` |
| `FLARE_OPENER` | The program that opens a sign-in address in the browser | A path to a program that takes the address as its one argument | flare runs `/usr/bin/open` on macOS, and the first `xdg-open` on `PATH` elsewhere | The command fails with `flare::opener::failed`, which names the program |
| `HOME` | The home folder, under which flare finds `.config/flare/config.json` and keeps its state in `.local/state` | An absolute path | flare uses `XDG_CONFIG_HOME` and `XDG_STATE_HOME` only | A relative path counts as unset |
| `PATH` | The folders that flare searches for `xdg-open` | Folders separated by `:` | flare finds no program by name | A folder that does not exist is skipped |
| `XDG_CONFIG_HOME` | The folder that holds `flare/config.json`, when no `--config` is given | An absolute path | flare reads `~/.config/flare/config.json` | A relative path counts as unset |
| `XDG_STATE_HOME` | The folder that holds flare's state, such as the saved login | An absolute path | flare keeps its state in `~/.local/state` | A relative path counts as unset. With neither this nor `HOME` usable, the command fails with `flare::state::unusable` |

`flare serve`, `flare files sweep` and `flare people sign-out` on a
hosted site also run the AWS SDK, which reads its own variables, such as `AWS_ACCESS_KEY_ID`,
`AWS_SECRET_ACCESS_KEY`, `AWS_SESSION_TOKEN`, `AWS_PROFILE` and
`AWS_WEB_IDENTITY_TOKEN_FILE`, to find its credentials. The region comes
from the config's `hosted.stores`. The AWS SDK's documentation describes
those variables.

The usage log also reads `FLARE_USAGE_LOG`, which turns it off, and
`FLARE_PROGRAM`, which names the program that ran flare. The README's
section on the usage log describes both.

A token command, which [sign-in.md](sign-in.md) describes, runs with the
same variables as flare, and with `FLARE_SERVER` set to the server that it
gives a token for. While the usage log records the run, a token command and
a browser opener also get a `TRACEPARENT` whose parent is flare's run, in
the caller's trace when the caller's `TRACEPARENT` is valid. When the usage
log is off, they get the caller's `TRACEPARENT` unchanged. The keychain
program runs with no variables.

The compiler reads the variables in the second table when it builds flare.
Setting them when flare runs changes nothing.

| Variable | What it is for | Form | When it is unset or empty | When flare cannot use it |
| --- | --- | --- | --- | --- |
| `FLARE_BUILD_DEFAULT_SERVER` | The server that a team's own build of `flare login` signs in to when no server is named, as [custom-cli.md](custom-cli.md) says | An https origin with no path | The build has no default server | `flare login` without a server is refused, and `flare --version` prints the value with its control characters escaped |
| `FLARE_REQUIRE_UI` | Whether a build fails when the reading page's script is not built, as [reading.md](reading.md) says | `1` | A build without the script warns, and the reading pages load no script | Any value other than `1` counts as unset |
