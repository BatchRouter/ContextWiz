# Contributing to ContextWiz

Start a topic branch from `dev` and open a pull request against `dev`. Maintainers promote verified changes to `main`.

Run the same Rust checks as CI on stable Rust.

```sh
cargo fmt --all -- --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

For menu changes, include the host, platform, selection type and the command you tested. Check enabled and disabled rows in light and dark themes. Use disposable files for actions that change a selection.

[Open an issue](https://github.com/BatchRouter/ContextWiz/issues) with a minimal example for ordinary bugs. Remove personal paths and document names. Follow [Security](SECURITY.md) for sensitive reports.

## Preview the website

Check out [DesignWiz](https://github.com/BatchRouter/DesignWiz) alongside ContextWiz at the revision pinned in [pages.yml](.github/workflows/pages.yml). Run these commands from the ContextWiz directory with Python 3.11 or later.

```sh
python3 ../DesignWiz/website/apply.py
cp ../DesignWiz/icons/svg/folder.svg ../DesignWiz/icons/svg/file-image.svg ../DesignWiz/icons/svg/file-text.svg _site/assets/
python3 -m http.server 8000 --directory _site
```

Open [the local preview](http://localhost:8000/) and try each platform and menu action. The demo only changes explanatory text.

After updating the DesignWiz pin, inspect the generated head in `_site/index.html`. Check that the canonical URL, Open Graph and Twitter cards point to ContextWiz, that the screenshot loads from `studio.png`, and that the single SoftwareApplication entry matches the desktop version. Verify the page at 320, 360, 768 and 1400 pixels.
