# Install

Explains how to update twaco, set up shell completions and check the environment.

## Updating twaco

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

The cache also records the highest version that a signed manifest showed. An old copy of the
manifest can still have a valid signature, so twaco uses that record:

- The daily notice keeps naming the newer release.
- `twaco update` refuses a manifest older than the recorded version. Try again later, or
  download the release by hand.

On Windows, a failed replacement puts the old binary back. When that also fails, the error
names the copy of the old binary, `.twaco-backup-<number>.exe`. Rename it to `twaco.exe`.

When the binary is in a directory you cannot write, such as `/usr/local/bin`, run
`sudo twaco update --apply`. A `.deb` install and an AppImage are not replaced: install the next
release's `.deb` or AppImage instead.

## Shell completions

`twaco completions <shell>` writes a completion script for bash, elvish, fish, powershell or zsh
on stdout: every command and flag, with the descriptions `twaco` lists, and in bash and zsh the
action words too (`users list|seed|delete`).

```sh
twaco completions bash > ~/.local/share/bash-completion/completions/twaco
twaco completions zsh > "${fpath[1]}/_twaco"
twaco completions fish > ~/.config/fish/completions/twaco.fish
```

## Check your setup

`twaco doctor` reports whether optional `TWACO_SDK` and `TWACO_STRUCTURE_XSD` are set and their
paths exist. It reads the configured XSD or jar/zip with the same reader as the structure
gate, checks for `schema.xsd` in archives, and infers the platform schema generation from
Roles, PermissionGroups and MCPNamespaces (absent in 10.0, present in 10.2). Unset is
informational; a broken configured path or archive is a warning.
