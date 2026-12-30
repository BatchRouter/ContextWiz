# Add a configurable file menu

When a user searches or opens a group, ContextWiz limits shortcuts to matching commands in that view. At the top level, shortcuts for commands inside groups are still available. After navigating to a row with the arrow keys, press Enter or Space to activate it. While typing a search, Space separates words and Enter selects the result.

The editor and your host read the same local profile. The editor is optional. When there is no profile, the engine uses the commands your app supplies and the applicable built-in actions.

## Choose a boundary

- Use `menu`, `button` and `item` for a hand-built menu. These helpers apply no profile and launch nothing.
- Use `engine::show` for a menu made from your own commands. It returns an ID. The host decides whether to execute it. Use this approach when working with virtual items, restricted views or a custom permission model.
- Use `selection_menu` for trusted, real filesystem selections where external programs and file changes are allowed. It offers built-in commands and trusted custom actions as well as your host commands. A host must check its own permissions before calling it.
- Add `native_menu` separately to show desktop actions. On Windows call it on the owning UI thread with the window handle. Native extensions execute under the rules of the desktop.

## Example

Run the following inside your app's frame. The command ID stays the same when the displayed text changes. Supply paths for the entire selection. The example assumes that the host has already checked that every path is eligible.

```rust
use contextwiz::engine::Command;
use std::path::PathBuf;

fn file_row(response: &egui::Response, paths: &[PathBuf], owner: isize) {
    egui::Popup::context_menu(response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let mut copy = Command::new("host.copy_path", "Copy the path");
            copy.enabled = paths.len() == 1;
            match contextwiz::selection_menu(ui, paths, &[copy]) {
                Some(Ok(id)) if id == "host.copy_path" && paths.len() == 1 => {
                    ui.ctx().copy_text(paths[0].to_string_lossy().into_owned());
                }
                Some(Err(message)) => eprintln!("{message}"),
                Some(Ok(_)) => {} // A built-in command was handled.
                None => {
                    if let Some(Err(message)) = contextwiz::native_menu(ui, paths, owner) {
                        eprintln!("{message}");
                    }
                }
            }
        });
}
```

Call `contextwiz::dialogs(ctx)` once per frame in the same viewport, outside the row and popup, even after the menu closes. This is where the user reviews proposed changes and sees asynchronous results. Send errors to the app's normal notification UI.

## Commands and profiles

Use stable `host.` IDs. The editor's standard commands are listed in [the catalog](../src/selection.rs). Only register commands that apply in this view. Set `enabled` to false for temporarily unavailable commands. Commands marked advanced appear with Shift or the profile's advanced setting. Keep destructive operations behind the host's normal confirmation.

Use `engine::Profiles::load()` to read the current user's store, and `engine::Profile::import` for exchanged profiles. Import resets trust for custom commands. Never copy an untrusted file into the live store. A trusted program can read or change the files it receives. Any interpreter you explicitly choose can interpret its own arguments.

Use [Provider](../src/tools/provider.rs) to collect optional commands off the UI thread. Bound your provider's work and I/O. Timeouts discard results and limit concurrency. They cannot stop an arbitrary blocked OS call. Use a separate process for untrusted or unreliable extensions.
