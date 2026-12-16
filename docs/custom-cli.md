# Publishing your own flare CLI

A team that runs its own flare server can build a flare command that signs in to that server by default. Set `FLARE_BUILD_DEFAULT_SERVER` to the server's origin when you build:

```sh
FLARE_BUILD_DEFAULT_SERVER=https://flare.acme.example cargo build --release --locked --package flare-cli
```

The origin is an https URL with no path. flare reads the variable only while it compiles; setting it when you run flare changes nothing.

Check the build before you publish it: `target/release/flare --version` must end with `built with default server https://flare.acme.example`, and `target/release/flare login --help` must show the same server.

When a colleague runs `flare login` without a server argument, flare uses the built-in server. A server they name, a config file's `client` section and their saved login all take precedence over the built-in server. A stock flare and your build on the same computer share the saved login. Both use the server from the most recent sign-in.

Unset `FLARE_BUILD_DEFAULT_SERVER` before running flare's own tests, because the help goldens describe a stock build.
