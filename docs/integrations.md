# Installed apps and custom actions

Call `contextwiz::selection_menu` for a physical selection and `contextwiz::dialogs(ctx)` on every frame, including after the popup closes. The latter displays the HashWiz result. For a lower-level integration, poll `tools::commands` while the menu is open, pass the activated ID to `tools::launch` and draw `tools::hash_results(ctx)` each frame. `tools::catalog()` returns every editable command even on a machine without the apps.

## Launch contracts

The command names below identify executables. Each argument is passed individually. Windows adds the `.exe` extension. File selections must exist and contain at most 256 paths totaling at most 64 KiB. ContextWiz checks eligibility and installation again at activation. An older installed version may reject an option. Successful desktop launch means the OS started the program.

| Command | Selection | Program and arguments | What opens |
| --- | --- | --- | --- |
| `wiz.space` | One folder | `spacewiz FOLDER` | Disk usage scan |
| `wiz.search` | One item with a Unicode name | `searchwiz --search STEM` | Search by name without the last extension |
| `wiz.copy` | Files or folders | `copywiz-desktop` | Transfer setup. Choose or drop the source and select the destination in CopyWiz. Its only paste switch starts a clipboard transfer, so ContextWiz leaves the clipboard alone. |
| `wiz.compress` | Files or folders | `zipwiz-desktop --compress -- PATHS` | Archive creation form |
| `wiz.extract` | Archive files | `zipwiz-desktop --extract -- PATHS` | Extraction form |
| `wiz.hash` | Regular files | `hashwiz --json hash -- PATHS` | Cancellable calculation with a copyable result. Only one job runs at a time. The report is capped at 1 MiB and stderr is discarded. |
| `wiz.grep` | Files or folders | `gwz desktop PATHS` | Content search with the locations selected |
| `wiz.term` | One file or folder | `termwiz FOLDER` | Terminal in the selected folder or file’s parent |
| `wiz.sort` | One folder | `sortwiz FOLDER` | Organization preview |
| `wiz.note` | One Markdown file | `notewiz PARENT` | Containing folder as a vault. NoteWiz accepts a vault directory, so choose the file in the sidebar. |
| `wiz.exe` | One `.ewz` or `.ewiz` package | `ExeWiz --manage PACKAGE` | Package review. Passing a bare package could run it. |

The supported desktop arguments were checked against the application entry points for [SpaceWiz](https://github.com/BatchRouter/SpaceWiz/blob/dev/src/main.rs), [SearchWiz](https://github.com/BatchRouter/SearchWiz/blob/dev/src/bin/searchwiz.rs), [CopyWiz](https://github.com/BatchRouter/CopyWiz/blob/dev/crates/copywiz-desktop/src/main.rs), [ZipWiz](https://github.com/BatchRouter/ZipWiz/blob/dev/crates/desktop/src/main.rs), [HashWiz](https://github.com/BatchRouter/HashWiz/blob/dev/src/cli.rs), [GrepWiz](https://github.com/BatchRouter/GrepWiz#quick-start), [TermWiz](https://github.com/BatchRouter/TermWiz/blob/main/src/main.rs), [SortWiz](https://github.com/BatchRouter/SortWiz/blob/dev/src/main.rs), the local NoteWiz `src/main.rs`, and [ExeWiz](https://github.com/BatchRouter/ExeWiz/blob/dev/src/desktop.rs).

## Discovery and trust

Discovery checks known program names in fixed install locations. Windows checks the per-user Programs directory and both Program Files roots, each under the app name. Unix checks `~/.local/bin`, `/usr/local/bin`, `/usr/bin`, `/opt/homebrew/bin` and `/opt/<App>`. macOS also checks system and user Applications bundles. Redirects outside the chosen installation root are rejected. Discovery never searches the current directory or PATH, starts programs, installs software, or asks for elevation. These checks assume the user trusts their own installations. They do not authenticate publishers.

Installed paths are cached per viewport for 30 seconds. The selection result lasts five seconds. The first call can show no rows while discovery runs. Missing apps stay hidden. The editor can still customize their entries.

Custom actions require user trust in the program and the complete argument list. Use an absolute executable path and one argument per token. On Windows choose an `.exe` file. Whole tokens `{path}`, `{paths}` and `{dir}` expand to the first path, every selected path as a separate argument, and the first directory or first file’s parent. Embedded placeholders remain literal. Expansion is capped at 1,024 arguments and 128 KiB. No shell is added. An explicitly configured interpreter can still execute code, so review its options before enabling an action.

## Add a provider

Keep a separate `tools::Provider` for each service. Poll it while drawing the popup and route its enabled IDs through your own host action handler. The lookup must perform discovery only. Use `host.` IDs when appending these rows to the host list for `selection_menu`.

```rust
use contextwiz::{engine::Command, tools::Provider};
use std::time::{Duration, Instant};

let provider = Provider::new(Duration::from_millis(250), |paths, deadline| {
    if Instant::now() >= deadline || paths.len() != 1 {
        return Ok(Vec::new());
    }
    Ok(vec![Command::new("host.inspect", "Inspect selection")])
});
// Store provider in application state. On each popup frame call
// let rows = provider.commands(ui.ctx(), paths);
```

The provider runs one lookup at a time with a process limit of eight concurrent lookups. Each lookup contributes at most 64 rows. Errors, unwinding panics and results completed after the deadline yield no commands. Set explicit I/O timeouts in your lookup and check its deadline. Rust cannot forcibly stop a blocked in-process callback. It occupies its worker slot until it exits. Run untrusted code outside the host process.
