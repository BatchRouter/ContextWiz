<h1><img src="assets/contextwiz.svg" width="38" alt=""> ContextWiz</h1>

Build a file menu in Rust with your own commands, keyboard hints and the actions available on the user's desktop. ContextWiz draws compact egui rows using the host's colors and typography. It ships inside the app and needs no separate installation or background process.

[Try the menu preview](https://batchrouter.github.io/ContextWiz/) · [Product icons](https://github.com/BatchRouter/ContextWiz/releases/download/v0.1.1/contextwiz-icons-0.1.1.zip) · [Latest release](https://github.com/BatchRouter/ContextWiz/releases/latest) · [API and example](src/lib.rs)

## Integrate

Add ContextWiz alongside egui 0.34 in your Cargo manifest. Use Rust 1.92 or newer.

```toml
[dependencies]
contextwiz = { git = "https://github.com/BatchRouter/ContextWiz.git", tag = "v0.1.1" }
```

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

See [Contributing](CONTRIBUTING.md) for local checks and [Security](SECURITY.md) for private reporting.

[Apache License 2.0](LICENSE) · [DesignWiz product mark](https://github.com/BatchRouter/DesignWiz)
