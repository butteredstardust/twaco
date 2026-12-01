# Install

For new users. Install twaco on Windows, Linux or macOS, check the setup, keep it up to date and remove it.

## Install twaco

Download the installer for your platform from the
[latest release](https://github.com/butteredstardust/twaco/releases/latest).

| Platform | File |
| --- | --- |
| Windows x64 | `twaco-<version>-x64-setup.exe` (no administrator needed) |
| macOS (Apple Silicon) | `twaco-<version>-aarch64-apple-darwin.pkg` |
| Linux x64 (Debian, Ubuntu) | `twaco_<version>_amd64.deb` |
| Linux x64 (other) | `twaco-<version>-x86_64.AppImage` |

- The macOS package is unsigned. Right-click it and choose Open.
- Linux builds need glibc 2.39 or later (Ubuntu 24.04, Debian 13).
- Each release also has a plain archive per platform. Unpack it and put `twaco` on your `PATH`.
- `types --check` needs TypeScript. Install it with `npm install -g typescript`.

Check the installation:

```sh
twaco --version
```

You see the version, the commit and the build date, for example `twaco 0.1.83 (2501e6a8f 2026-12-01)`.

## Build from source

Use this path when no installer fits your platform. It needs a Rust toolchain. See
[CONTRIBUTING.md](../CONTRIBUTING.md#set-up) for the Windows toolchain.

```sh
cargo install --git https://github.com/butteredstardust/twaco
```

## Check your setup

`twaco doctor` reports whether optional `TWACO_SDK` and `TWACO_STRUCTURE_XSD` are set and their
paths exist. It reads the configured XSD or jar/zip with the same reader as the structure gate.
It checks for `schema.xsd` in archives. It infers the platform schema generation from Roles,
PermissionGroups and MCPNamespaces (absent in 10.0, present in 10.2). Unset is
informational; a broken configured path or archive is a warning.

Run `twaco doctor` again after you create a server profile. See
[Configuration](CONFIGURATION.md#server-profiles).

## Update twaco

Once a day, a command run in a terminal checks for a newer twaco release, with a two-second
timeout. When one exists, a line on stderr says so after the command's own output. These never
check:

- `twaco mcp`, `twaco update` and `twaco --version`.
- A run with `CI` set, or with stderr redirected.
- Any run with `TWACO_NO_UPDATE_CHECK=1`.

The result is cached in twaco's cache directory, so the network is asked at most once a day.

`twaco update` compares this binary with the latest release. `twaco update --apply` does this:

1. It verifies the minisign signature of the release manifest, `updater.json`.
2. It downloads the release archive for this platform.
3. It verifies the archive's signature. The signature names the archive, so the archive of
   another release cannot pass as this one.
4. It replaces the running binary.

`twaco update --apply` installs a release only when it is newer than the running binary.
It does not replace a `.deb` install or an AppImage. Install the next release's `.deb` or
AppImage instead.

The cache also records the highest version that a signed manifest showed. An old copy of the
manifest can have a valid signature, so twaco uses that record:

- The daily notice keeps naming the newer release.
- `twaco update` refuses a manifest older than the recorded version. Try again later, or
  download the release by hand.

When the binary is in a directory you cannot write, such as `/usr/local/bin`, run
`sudo twaco update --apply`.

On Windows, a failed replacement puts the old binary back. When that also fails, the error
names the copy of the old binary, `.twaco-backup-<number>.exe`. Rename it to `twaco.exe`.

## Set up shell completions

`twaco completions <shell>` writes a completion script for bash, elvish, fish, powershell or zsh
on stdout: every command and flag, with the descriptions `twaco` lists, and in bash and zsh the
action words too (`users list|seed|delete`).

```sh
twaco completions bash > ~/.local/share/bash-completion/completions/twaco
twaco completions zsh > "${fpath[1]}/_twaco"
twaco completions fish > ~/.config/fish/completions/twaco.fish
```

## Uninstall twaco

| Platform | Action |
| --- | --- |
| Windows | Run `uninstall.exe` in `%LOCALAPPDATA%\Programs\twaco`. It removes `twaco.exe` and the `PATH` entry the installer added. |
| macOS | Run `sudo rm /usr/local/bin/twaco`. The package installs only that file. |
| Linux (`.deb`) | Run `sudo apt remove twaco`. |
| Linux (AppImage) or archive | Delete the file. |

twaco keeps its update cache in its cache directory and server profiles in `~/.twaco/profiles/`.
Delete them by hand when you want them gone.

## Related

- [Quick start](QUICK_START.md): from a folder of exports to a first deploy.
- [Configuration](CONFIGURATION.md): server profiles and `twaco.toml`.
