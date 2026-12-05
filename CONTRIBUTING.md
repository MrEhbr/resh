# Contributing to resh

## Prerequisites

- Rust toolchain pinned in `rust-toolchain.toml` (rustup installs it on first use)
- Nightly rustfmt, for the unstable options in `rustfmt.toml`
- [just](https://github.com/casey/just), the task runner
- Nix (optional), for a reproducible environment

### Nix development shell

The flake's dev shell provides the toolchain, just and the other tools the
tasks use:

```bash
nix develop     # enter the dev environment
# or
direnv allow    # load it automatically with direnv
```

Without Nix, `just setup` installs the missing cargo tools and the git hooks.

## Common tasks

```bash
just build      # build the project
just test       # run tests (cargo nextest)
just test-doc   # run documentation tests
just lint       # clippy (applies its fixes) and a rustfmt check
just fmt        # format code
just typos      # check for typos
just bench      # run benchmarks
just schema     # regenerate config/resh.schema.json from the config types
just run [ARGS] # run resh
```

`just` with no arguments lists every task.

## Project structure

```
src/
  main.rs             # Binary entry point
  lib.rs              # Module list
  logging.rs          # tracing setup; logs to a state file
  ext.rs              # PathExt: ~ expansion and contraction, typed text to a dir, short names;
                      # StrExt: text without control characters
  config/
    mod.rs            # Config file and validation
    template.rs       # Template: {path}/{name} rendering and shell quoting
    sort_order.rs     # SortOrder: groups of running, config and zoxide sessions
    pattern.rs        # Pattern: a directory glob for [[wildcard]]
  session/
    mod.rs            # Session = Running | Spec; preview choice; Discard: kill or forget it;
                      # what creating one runs
    sessions.rs       # Sessions: gathers and merges Rex, config and zoxide; finds by name or dir;
                      # opens
  preview/
    mod.rs            # Preview, Content: what a session shows, gathered for the picker
    command.rs        # the preview command, run with a timeout in its own process group
    folder.rs         # Folder: a directory's entries and its Repo
    repo.rs           # Repo: branch, HEAD, changes and activity of a git repository (gix)
  rex/
    mod.rs            # Rex: the operations resh uses, called on this thread's client;
                      # RexCli calls them through `rex`
    sessions.lua      # session.list with each session's program status records (OSC 7501)
    ids.rs            # SessionId, WindowId, BlockId, ClientId
    api/
      mod.rs          # Method: each input names its method and output
      session.rs      # session.*: list, create (NewSession), focus, destroy, view
      target.rs       # target.resolve
      terminal.rs     # terminal format and blob reads
      client.rs       # client.list, client.perform session.select
    error.rs          # RexError; API messages parsed from `rex` stderr
    fake.rs           # tests only: FakeRex, Rex in memory
  zoxide/
    mod.rs            # zoxide directories folded into repo roots, within include and exclude;
                      # add and remove, through this thread's Zoxide client; ZoxideCli runs `zoxide`
    fake.rs           # tests only: FakeZoxide, zoxide in memory
  cli/
    mod.rs            # Args, Command, route
    pick.rs           # resh pick
    list.rs           # resh list; text and JSON entry format
    connect.rs        # resh connect
    kill.rs           # resh kill
    preview.rs        # resh preview; the picker's preview pane printed as text
    add.rs            # resh add
  tui/
    mod.rs            # run(): event loop; opens and discards sessions for the picker's actions;
                      # preview(): the preview pane `resh preview` prints
    event.rs          # Event; read() waits for a key press, a resize or the tick
    state.rs          # State: all picker state, handle(Event) -> Option<Action>
    preview/
      mod.rs          # PreviewPane: runs the preview at its size, draws its Content
      callout.rs      # Callout: a status waiting on the user
      terminal.rs     # Terminal: a screen or command output emulated by vt100
      folder.rs       # FolderView: a Folder's entries with file icons, below its RepoSummary
      repo_summary.rs # RepoSummary: labeled rows of a Repo's branch, HEAD, changes and history
    ui.rs             # layout, prompt, tabs and footer
    list.rs           # Scope; List: sessions, shown rows and selection, drawn as rows
    theme.rs          # ANSI styles from the terminal palette
    fixtures.rs       # test fixtures: sessions, states, key events, buffer text
config/               # Example configuration and its JSON schema (`just schema` writes it)
tests/                # CLI tests through the binary, with no rex or zoxide on PATH;
                      # one file per command, plus config.rs for loading and validating -c
  rex.rs              # resh against a private Rex server; ignored when the build finds no `rex`
  support/mod.rs      # resh command, config writer, private Rex server
benches/              # criterion benchmarks (`just bench`)
```

## CI/CD

GitHub Actions workflows:

- **Checks**: runs on every pull request and push to `main` (build, test, lint,
  format, dependency audit); the test job installs Rex for tests/rex.rs
- **Prepare Release**: manual workflow that runs Checks, bumps the version,
  updates the changelog and creates the version tag
- **Publish Release**: builds binaries and publishes a GitHub release on `v*`
  tags (GoReleaser), and updates the `resh` package in
  MrEhbr/nur-packages (token in the `PAT_TOKEN` secret)
- **Audit**: weekly check for new security advisories

Dependabot opens weekly grouped dependency updates.
