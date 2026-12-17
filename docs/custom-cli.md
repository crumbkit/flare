# Publishing your own flare CLI

A team that runs its own flare server can build a flare command that signs in to that server by default. Set `FLARE_BUILD_DEFAULT_SERVER` to the server's origin when you build:

```sh
FLARE_BUILD_DEFAULT_SERVER=https://flare.acme.example cargo build --release --locked --package flare-cli
```

The origin is an https URL with no path. When the value does not start with `https://` or `http://`, or holds a user name, a password, a path, a query or a fragment, the build itself fails, and the compiler's message names the variable without printing the value. A value that builds but is still not an origin, such as an http address, makes `flare login` without a server fail when it runs, and that message, `flare --version` and `flare login --help` show only the address's scheme and host, so they print no secret. flare reads the variable only while it compiles; setting it when you run flare changes nothing.

Check the build before you publish it: `target/release/flare --version` must end with `built with default server https://flare.acme.example`, and `target/release/flare login --help` must show the same server.

When a colleague runs `flare login` without a server argument, flare signs in to the built-in server, and this replaces a login they saved for another server and revokes that login's token. To sign in to another server, they name it: `flare login <server>`. `flare share` and the other share commands take no server argument. They use the server in a config file's `client` section or, without one, the server of the saved login. If there is no `client` section and no saved login, flare tells them to sign in to the built-in server. A stock flare and your build on the same computer share the saved login.

Unset `FLARE_BUILD_DEFAULT_SERVER` before running flare's own tests, because the help goldens describe a stock build.
