<p align="center"><img src=".github/wiz-mark.svg" width="96" height="96" alt=""></p>
<h1 align="center">ContextWiz</h1>
<p align="center">Design and try right-click menus for files and folders before sharing them with compatible Wiz apps.</p>

<a id="install-the-editor"></a>

## Install

**Windows x64, Linux x64 and macOS 12 or later**

On macOS 12, use the Apple silicon or Intel archive below. The [ExeWiz desktop launcher](https://github.com/BatchRouter/ExeWiz#install) requires macOS 13 or later.

Download [ContextWiz-Setup.ewz](https://github.com/BatchRouter/ContextWiz/releases/download/v0.2.3/ContextWiz-Setup.ewz) and check its [SHA-256](https://github.com/BatchRouter/ContextWiz/releases/download/v0.2.3/SHA256SUMS). In a terminal with [ExeWiz](https://github.com/BatchRouter/ExeWiz/releases/latest) on your PATH, run this from the download folder.

```sh
ewiz install ContextWiz-Setup.ewz
```

Open **ContextWiz** and check that the menu playground opens. You can also use a portable archive.

[Website](https://batchrouter.github.io/ContextWiz/) · [Manual](https://batchrouter.github.io/DocWiz/contextwiz/) · [Release notes](docs/releases/0.2.3.md) · [Rust API](#integrate) · [Product icons](https://github.com/BatchRouter/ContextWiz/releases/download/v0.2.3/contextwiz-icons-0.2.3.zip)

| System | Download |
| --- | --- |
| Windows x64, Linux x64 and macOS 13 or later with [ExeWiz](https://github.com/BatchRouter/ExeWiz/releases/latest) | [ContextWiz-Setup.ewz](https://github.com/BatchRouter/ContextWiz/releases/download/v0.2.3/ContextWiz-Setup.ewz) |
| Windows x64 | [Portable ZIP](https://github.com/BatchRouter/ContextWiz/releases/download/v0.2.3/contextwiz-windows-x64.zip) |
| Linux x64 | [Portable tar.gz](https://github.com/BatchRouter/ContextWiz/releases/download/v0.2.3/contextwiz-linux-x64.tar.gz) |
| macOS 12 or later | [Apple silicon](https://github.com/BatchRouter/ContextWiz/releases/download/v0.2.3/contextwiz-macos-apple-silicon.tar.gz) · [Intel](https://github.com/BatchRouter/ContextWiz/releases/download/v0.2.3/contextwiz-macos-intel.tar.gz) |

Verify downloads against [SHA256SUMS](https://github.com/BatchRouter/ContextWiz/releases/download/v0.2.3/SHA256SUMS). The builds are unsigned or ad hoc signed. The Mac app is not notarized.

Open the EWZ package in ExeWiz or extract the archive for your system and launch ContextWiz. The editor runs on demand. Saving changes the menu in applications that use the ContextWiz 0.2 profile API. It leaves Explorer, Finder and other system menus alone.

<a id="try-a-profile"></a>

## Quick start

1. Choose a density and theme. Move a command near the top or mark it as a favorite.
2. Assign a submenu and limit a command to a file extension, folders or a specific selection size.
3. Test the selection in the playground. Try searching by typing, navigating with the arrow keys and holding Shift for advanced actions.
4. Save the profile, then open a file menu in a compatible host. Commands depend on the host, selection and [installed Wiz applications](docs/integrations.md).

## Features

Pin favorite commands, hide actions you rarely use and choose which items appear for a selection. The [integration list](docs/integrations.md) describes the available actions.

Custom actions take an absolute program path and a list of individual arguments. Use `{path}` for the first selected item, `{paths}` for all items as separate arguments and `{dir}` for the first folder or file's parent. Review programs and arguments before trusting them. Imported commands start disabled. Exported profiles can contain local paths and arguments, so keep secrets out of them.

## Integrate

Add ContextWiz alongside egui 0.34 in your Cargo manifest. Use Rust 1.92 or newer.

```toml
[dependencies]
contextwiz = { git = "https://github.com/BatchRouter/ContextWiz.git", tag = "v0.2.3" }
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

<a id="development"></a>

## Build from source

Use Git, stable Rust 1.92 or newer and the native build tools for your platform. From the repository root, build and test both the menu engine and the editor.

```sh
cargo build --workspace --locked
cargo test --workspace --locked
cargo run --locked -p contextwiz-studio
```

See [Contributing](CONTRIBUTING.md) for local checks and [Security](SECURITY.md) for private reporting.

### Live development

Use a disposable account with test files and a blank profile. Saving a profile changes menus in compatible apps. Leave custom commands disabled during the preview. Save all work before editing. On Windows, a rebuild can close the old window without prompting.

Check out [CoreWiz](https://github.com/BatchRouter/CoreWiz) beside ContextWiz. From the CoreWiz folder, run [live mode](https://github.com/BatchRouter/CoreWiz/blob/dev/AI/instructions/live.md) with Python 3.10 or later in a POSIX shell.

```sh
python3 scripts/live.py ContextWiz --from .. --folder ../ContextWiz
```

On Windows, replace `python3` with `py -3`. Save a source change and check the new window after the rebuild. Close the window to stop the watcher.

## The Wiz family

[BatchRouter](https://batchrouter.com) makes ContextWiz and the [Wiz tools](https://batchrouter.github.io/StartWiz/). [CoreWiz](https://github.com/BatchRouter/CoreWiz) provides the shared development tools. [DesignWiz](https://github.com/BatchRouter/DesignWiz) supplies the editor controls and product artwork.

## License

[Apache License 2.0](LICENSE) · [Notices](NOTICE) · [DesignWiz product mark](https://github.com/BatchRouter/DesignWiz)
