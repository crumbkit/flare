# Environment variables

The `flare` command reads the variables in the first table when it runs.
It reads each one once, when it starts. A variable that is set to an empty
value counts as unset.

| Variable | What it is for | Form | When it is unset or empty | When flare cannot use it |
| --- | --- | --- | --- | --- |
| `FLARE_BOARD` | The board program that `flare open`, `flare serve` and the publishing commands run, when no `--board-program` is given | A path to a program | flare runs the first `board` on `PATH` | The command fails with `flare::board::program_unavailable`, which names the path |
| `FLARE_KEYCHAIN` | The program that `flare login` and the share commands use to store and read the CLI token, in place of macOS's `/usr/bin/security` | A path to a program that takes the arguments of `security` | flare runs `/usr/bin/security`. Linux has none, so `flare login` there needs this variable or a token command | The command fails with `flare::keychain::unavailable` |
| `FLARE_OPENER` | The program that opens a page or a sign-in address in the browser | A path to a program that takes the address as its one argument | flare runs `/usr/bin/open` on macOS, and the first `xdg-open` on `PATH` elsewhere | The command fails with `flare::opener::failed`, which names the program |
| `HOME` | The home folder, under which flare finds `.config/flare/config.json` and keeps its state in `.local/state` | An absolute path | flare uses `XDG_CONFIG_HOME` and `XDG_STATE_HOME` only | A relative path counts as unset |
| `PATH` | The folders that flare searches for `board` and `xdg-open` | Folders separated by `:` | flare finds neither program by name | A folder that does not exist is skipped |
| `USER` | The name in `local:<name>`, the principal of the person who signs in to the local site | Visible ASCII characters | flare uses the name `owner` | A name with any other character gives `owner` |
| `XDG_CONFIG_HOME` | The folder that holds `flare/config.json`, when no `--config` is given | An absolute path | flare reads `~/.config/flare/config.json` | A relative path counts as unset |
| `XDG_STATE_HOME` | The folder that holds flare's state, such as the saved login and the local site's sessions | An absolute path | flare keeps its state in `~/.local/state` | A relative path counts as unset. With neither this nor `HOME` usable, the command fails with `flare::state::unusable` |

`flare serve` and `flare files sweep` on a hosted site also run the AWS
SDK, which reads its own variables, such as `AWS_ACCESS_KEY_ID`,
`AWS_SECRET_ACCESS_KEY`, `AWS_SESSION_TOKEN`, `AWS_PROFILE` and
`AWS_WEB_IDENTITY_TOKEN_FILE`, to find its credentials. The region comes
from the config's `hosted.stores`. The AWS SDK's documentation describes
those variables.

A token command, which [sign-in.md](sign-in.md) describes, runs with the
same variables as flare, and with `FLARE_SERVER` set to the server that it
gives a token for. The keychain program runs with no variables. A board
program runs with `PATH` and with its own `HOME` and `XDG_` folders under
flare's state.

The compiler reads the variables in the second table when it builds flare.
Setting them when flare runs changes nothing.

| Variable | What it is for | Form | When it is unset or empty | When flare cannot use it |
| --- | --- | --- | --- | --- |
| `FLARE_BUILD_DEFAULT_SERVER` | The server that a team's own build of `flare login` signs in to when no server is named, as [custom-cli.md](custom-cli.md) says | An https origin with no path | The build has no default server | `flare login` without a server is refused, and `flare --version` prints the value with its control characters escaped |
| `FLARE_REQUIRE_UI` | Whether a build fails when the reading page's script is not built, as [reading.md](reading.md) says | `1` | A build without the script warns, and the reading pages load no script | Any value other than `1` counts as unset |
