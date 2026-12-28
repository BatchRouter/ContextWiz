# ContextWiz

A Rust library for file context menus in Wiz desktop apps. The menu ships inside the host, with no background process, global right-click hook or separate installation.

## Native actions

- **Windows** opens the Shell selection menu on demand, including compatible third-party extensions. Hold Shift to request additional verbs. Windows decides which commands apply to the selected items.
- **Linux** looks up installed applications and compatible KDE service menus when the submenu opens. A service that only runs inside a particular file manager may be unavailable.
- **macOS** offers registered applications through Launch Services. This does not load Finder extensions.

The host owns the standard commands and their confirmation dialogs. Native actions run under the selected application's own rules. Pass real, absolute filesystem paths only. Skip native actions in archive views, read-only pickers and synthetic folders.

## Integrate

Use the Git release in your Cargo manifest.

```toml
[dependencies]
contextwiz = { git = "https://github.com/BatchRouter/ContextWiz.git", tag = "v0.1.0" }
```

See the [egui example](src/lib.rs) for a menu with a host command and native actions. On Windows, pass the owning window's HWND on its UI thread. Check the returned result to report errors.

## Development

Use stable Rust. Run `cargo test --locked` and `cargo clippy --locked --all-targets -- -D warnings`. Send changes to `dev` and promote tested revisions to `main`.

[Apache License 2.0](LICENSE)
