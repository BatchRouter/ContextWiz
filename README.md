<h1><img src="assets/contextwiz.svg" width="38" alt=""> ContextWiz</h1>

Design a right-click menu for files and folders. Pin commands, hide clutter and create rules for different selections. Try the result in the standalone editor before saving a profile for compatible Wiz apps.

[Website](https://batchrouter.github.io/ContextWiz/) · [Release notes](docs/releases/0.2.0.md) · [Rust API](#integrate) · [Product icons](https://github.com/BatchRouter/ContextWiz/releases/download/v0.2.0/contextwiz-icons-0.2.0.zip)

## Install the editor

| System | Download |
| --- | --- |
| All platforms with [ExeWiz](https://github.com/BatchRouter/ExeWiz/releases/latest) | [ContextWiz-Setup.ewz](https://github.com/BatchRouter/ContextWiz/releases/download/v0.2.0/ContextWiz-Setup.ewz) |
| Windows x64 | [Portable ZIP](https://github.com/BatchRouter/ContextWiz/releases/download/v0.2.0/contextwiz-windows-x64.zip) |
| Linux x64 | [Portable tar.gz](https://github.com/BatchRouter/ContextWiz/releases/download/v0.2.0/contextwiz-linux-x64.tar.gz) |
| macOS 12 or later | [Apple silicon](https://github.com/BatchRouter/ContextWiz/releases/download/v0.2.0/contextwiz-macos-apple-silicon.tar.gz) · [Intel](https://github.com/BatchRouter/ContextWiz/releases/download/v0.2.0/contextwiz-macos-intel.tar.gz) |

Verify downloads against [SHA256SUMS](https://github.com/BatchRouter/ContextWiz/releases/download/v0.2.0/SHA256SUMS). The builds are unsigned or ad hoc signed. The Mac app is not notarized.

Open the EWZ package in ExeWiz or extract the archive for your system and launch ContextWiz. The editor runs on demand. Saving changes the menu in applications that use the ContextWiz 0.2 profile API. It leaves Explorer, Finder and other system menus alone.

## Try a profile

1. Choose a density and theme. Move a command near the top or mark it as a favorite.
2. Assign a submenu and limit a command to a file extension, folders or a specific selection size.
3. Test the selection in the playground. Try searching by typing, navigating with the arrow keys and holding Shift for advanced actions.
4. Save the profile, then open a file menu in a compatible host. Commands depend on the host, selection and [installed Wiz applications](docs/integrations.md).

Custom actions take an absolute program path and a list of individual arguments. Use `{path}` for the first selected item, `{paths}` for all items as separate arguments and `{dir}` for the first folder or file's parent. Review programs and arguments before trusting them. Imported commands start disabled. Exported profiles can contain local paths and arguments, so keep secrets out of them.

## Integrate

Add ContextWiz alongside egui 0.34 in your Cargo manifest. Use Rust 1.92 or newer.

```toml
[dependencies]
contextwiz = { git = "https://github.com/BatchRouter/ContextWiz.git", tag = "v0.2.0" }
```

The library can run without the editor. The [profile integration guide](docs/hosts.md) shows how to register commands, present the saved profile and handle follow-up dialogs. The original API below gives the host full control of row order.

Inside a file row's context menu, pass the selection to your own commands and to the native menu. This example enables **Copy path** for a single item.

```rust
fn file_menu(response: &egui::Response, paths: &[std::path::PathBuf], owner: isize) {
    response.context_menu(|ui| {
        contextwiz::menu(ui, |ui| {
            if contextwiz::item(ui, "Copy path", "", paths.len() == 1) {
                ui.ctx().copy_text(paths[0].to_string_lossy().into_owned());
            }
            if let Some(Err(message)) = contextwiz::native_menu(ui, paths, owner) {
                eprintln!("{message}");
            }
        });
    });
}
```

Use `item` for commands that close the popup and `button` for commands that keep it open. Shortcut text is a hint. Your app handles key bindings, confirmation dialogs and error messages.

## Native actions

Pass absolute paths to real files and folders. Omit native actions for virtual items, archive contents and read-only pickers. Installed applications and extensions can modify files independently of the host.

- **Windows** opens the Shell selection menu on demand, including compatible third-party extensions. Pass the owning window's HWND on its UI thread. Hold Shift to request additional commands.
- **Linux** looks up installed applications and compatible KDE service menus when the submenu opens. A service tied to a specific file manager may be unavailable.
- **macOS 12 and later** offer registered applications through Launch Services. Finder extensions are outside its scope.

## Development

Run `cargo run --locked -p contextwiz-studio` to open the desktop app. Run `cargo test --workspace --locked` for the engine and editor.

See [Contributing](CONTRIBUTING.md) for local checks and [Security](SECURITY.md) for private reporting.

[Apache License 2.0](LICENSE) · [DesignWiz product mark](https://github.com/BatchRouter/DesignWiz)
