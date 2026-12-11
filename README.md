# resh

[![CI](https://github.com/MrEhbr/resh/actions/workflows/checks.yml/badge.svg)](https://github.com/MrEhbr/resh/actions)
[![License](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-2024+-orange)](https://www.rust-lang.org)

A session picker for the [Rex](https://www.superlogical.com/rex) terminal. It puts your
running Rex sessions, including those on your other Rex hosts, the sessions in your
config file and your [zoxide](https://github.com/ajeetdsouza/zoxide) directories in one
fuzzy-searchable list with a preview. Pick one and Rex switches to it, creating
the session first if it isn't running.

## Install

- **Archive**: static Linux binaries and Apple Silicon macOS binaries on the
  [releases](https://github.com/MrEhbr/resh/releases) page.
- **Nix**: the `resh` package from
  [nur-packages](https://github.com/MrEhbr/nur-packages), with shell completions.
- **Cargo**, with a recent stable Rust toolchain:
  `cargo install --locked --git https://github.com/MrEhbr/resh`

## Requirements

- Rex 1.0.1 or newer, with the `rex` command on your `PATH`.
- **Remote Control** turned on in the Rex app; resh needs it to switch
  sessions.
- With several Rex apps connected, set `REX_CLIENT` to the label or ID of the
  one resh should switch.
- zoxide (optional), to list the directories you visit often.
- Other machines (optional): add them with `rex hosts add`; resh lists the
  sessions of every host in `rex hosts`.

## Quick start

1. Run `resh` to open the picker.
2. Bind it to a key in your Rex config so it opens in a floating popup:

   ```lua
   rex.action({
   	name = "resh_pick",
   	title = "Pick Session",
   	run = function(ctx)
   		layout.float(ctx, { "resh" }, layout.size.large)
   	end,
   })
   rex.bind("alt+t", "resh_pick")
   ```

   To open on one tab, pass it: `{ "resh", "pick", "--source", "running" }`.

3. In a project directory, run `resh add` to save it as a session in your
   config. It shows up in the picker from then on.

resh works without a config file; `resh add` creates one when needed.

## Usage

```bash
resh                       # open the picker (same as `resh pick`)
resh pick --source running # open it on a tab: all, running, config or zoxide
resh list [--format json]  # print every session with its source and status
resh list --source running # only the sessions of one tab
resh connect NAME          # switch to a session by name, or to a directory (its git repo's root)
resh last                  # switch back to the session you last left through resh
resh kill NAME             # kill a running session, or remove a zoxide directory from zoxide (like ctrl-d)
resh preview NAME          # print the picker's preview of a session
resh add [DIR]             # add a directory (default: here) to the config as a [[session]]
resh add --create --connect DIR  # make the directory first, then switch to the new session
resh schema                # print the config file's JSON schema
```

`resh add` also takes `--name`, `--command`, `--preview` and `--window LABEL`
(repeatable). Run `resh help <command>` for details.

When the picker or `connect` switches sessions, resh keeps the session it ran
in, in `$XDG_STATE_HOME/resh/state.json`. `resh last` switches back to it and keeps
the one it leaves, so running it again toggles between the two; bind it to a
key to flip between sessions.

### Shell completions

Completions come from resh itself, so `resh connect <tab>` lists the current
session names, each with its source. Load them on shell startup so they stay
in step with the installed resh:

```bash
echo 'COMPLETE=fish resh | source' > ~/.config/fish/completions/resh.fish   # fish
echo 'source <(COMPLETE=zsh resh)' >> ~/.zshrc                              # zsh
echo 'source <(COMPLETE=bash resh)' >> ~/.bashrc                            # bash
```

### Picker keys

| Key | Does |
|---|---|
| typing | Fuzzy-filter by name |
| `enter` | Switch to the session, creating it if it isn't running |
| `↑`/`↓`, `ctrl-p`/`ctrl-n`, `ctrl-k`/`ctrl-j` | Move the selection |
| `home`/`end` | Jump to the first / last entry |
| `tab` / `shift-tab` | Cycle the source: all, running, config, zoxide |
| `ctrl-d` | Kill the selected running session, or remove the selected zoxide directory from zoxide |
| `ctrl-u` | Clear the input |
| `←`/`→`, `ctrl-a`/`ctrl-e`, `ctrl-w` | Edit the input |
| `esc`, `ctrl-c` | Quit |

## What the list shows

- **Order:** running sessions first, then configured sessions that aren't
  running, then zoxide directories. Change it with `sort_order` in the config.
  Running sessions are ordered by the zoxide rank of their directory; those
  without one, such as sessions on other hosts, follow in Rex's order.
- **Sessions that need you come first** in their group: a program that is
  blocked (such as Claude Code asking for approval), has failed, or has
  finished with a result you haven't seen. The session's icon shows which.
- The session you're in is tagged `current`; ctrl-d kills it.
- Sessions on other Rex hosts are listed as `name@host`, running ones with the
  running sessions, and their directory as `host:dir`: the configured path, else
  where the session's focused pane is. The picker opens without waiting for
  hosts and adds each one's sessions when it answers. `resh list`, `connect`,
  `kill` and `preview` wait for all hosts, listed in parallel with a 1 second
  timeout. A host that doesn't answer is skipped and logged.
  In the picker, a host session's preview is captured in the background: it
  shows the last capture and updates when the next arrives.
- A configured session that is running appears once, as running.
- A zoxide directory inside a git repository is listed as the repository's
  root, once. Directories that already have a session aren't listed again.
- Directories under `/tmp` and `/var/folders` are hidden. Use `include` and
  `exclude` to choose which zoxide directories appear.
- Switching to a session counts as a zoxide visit to its directory.

## Preview

- A running session: its screen, refreshed every second. If a program in it is
  waiting on you, that pane is shown.
- A configured session on a host that isn't running: where it starts.
- Otherwise, the output of the session's `preview` command, if you set one.
- Otherwise, the folder: for a git repository, its branch, last commit,
  uncommitted changes and recent commit activity; then the folder's contents.

## Configuration

resh reads `~/.config/resh/resh.toml` (`$XDG_CONFIG_HOME/resh/resh.toml` when
that is set), or the file you pass with `-c FILE`. See
[`config/resh.toml`](config/resh.toml) for a commented example.

```toml
dir_length = 2                     # path components in zoxide/directory session names
include = ["~/Projects", "~/Work"] # when set, only zoxide directories under these are listed
exclude = ["~/Library"]            # zoxide directories under these are not listed
sort_order = ["running", ["config", "zoxide"]]  # groups in order; an array merges sources,
                                               # ordered by zoxide rank; left out ones follow

[defaults]
command = "nvim"                   # typed into the first tab of a new session
preview = "eza -la --color=always {path}"

[[session]]
name = "config/resh"
path = "~/.config/resh"
command = "nvim resh.toml"         # "" runs nothing, overriding defaults.command
preview = "bat --color=always {path}/resh.toml"
windows = ["git"]                  # extra tabs, from [windows.*]

[[session]]
name = "api"                       # listed as api@devbox
host = "devbox"                    # a label from `rex hosts`; unset runs it here
path = "~/src/api"                 # on the host; `~` is the home there

[[wildcard]]                       # directories without a [[session]], from zoxide or `resh connect DIR`
pattern = "~/Work/*"               # `*` within one folder, `**` any depth; first match wins
command = "make dev"               # unset fields fall back to [defaults]
windows = ["git"]

[windows.git]
command = "lazygit"
path = "~"                         # optional; defaults to the session's path
```

- `{path}` and `{name}` in `command` and `preview` are replaced with the
  session's directory and name, quoted for the shell when needed.
- Startup commands are typed into the tab's shell, so the shell stays open when
  the command exits.
- Preview commands run with `sh -c` in the session's directory, with `COLUMNS`
  and `LINES` set to the preview's size.
- A directory without a `[[session]]` uses the first `[[wildcard]]` whose
  `pattern` matches it (after a git subdirectory becomes its repository root).
- A session with `host` runs on that host: its `path`, its windows' `path` and
  `{path}` are on that machine, and `~` is the home there. Its name only needs
  to be unique on its host, and zoxide doesn't record it.
- Paths must start with `/` or `~`. Unknown keys, duplicate session names,
  undefined windows and malformed patterns are errors.

### Editor support

The first line of the example config points [taplo](https://taplo.tamasfe.dev/)
at the JSON schema, for completion and validation in your editor:

```toml
#:schema https://raw.githubusercontent.com/MrEhbr/resh/main/config/resh.schema.json
```

To match the resh you have installed, save its schema next to your config and
use a relative path:

```bash
resh schema > ~/.config/resh/resh.schema.json   # then `#:schema ./resh.schema.json`
```

## Troubleshooting

- Switching fails: check that Remote Control is on in the Rex app. With several
  Rex apps connected, set `REX_CLIENT`.
- resh logs to `~/.local/state/resh/resh.log` (`$XDG_STATE_HOME/resh/resh.log`
  when that is set). Add `-v` (repeatable) for more detail or `-q` for less;
  `RUST_LOG` overrides both.
- Something slow: `-v` logs how long each step takes (listing sessions, opening one, the
  picker's first frame); `-vv` also times each Rex and zoxide call, preview read and
  picker frame. For the picker opened from Rex, add the flag to the binding:
  `{ "resh", "-vv" }`.

## Development

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

Licensed under MIT. See [LICENSE](LICENSE) for details.
