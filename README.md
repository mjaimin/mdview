# mdview

A fast, offline Markdown reader for Linux, written in Rust. It renders GitHub Flavored Markdown
in a native WebKit window and lets you browse a whole folder of notes or docs from a sidebar.

![mdview showing a folder of Markdown files](docs/screenshot.png)

## Features

- **Folder view:** a tree of the Markdown files in a folder, with the current one highlighted.
  Drag its edge to resize it.
- **GitHub Flavored Markdown:** tables, task lists, alerts and more
- **Diagrams and math:** Mermaid and KaTeX, bundled, so no network is needed for them
- **Code highlighting** with a copy button on every block
- **Live reload** when the file changes on disk
- **Eight themes:** Auto, GitHub Light, GitHub Dark, GitHub Dimmed, Solarized Light, Sepia, Dracula, Nord
- **Safe with untrusted files:** documents are sanitised and their scripts never run

## Install

You need Rust 1.92 or newer ([rustup](https://rustup.rs)) and the WebKitGTK headers.
On Ubuntu:

    sudo apt install build-essential libwebkit2gtk-4.1-dev

Then:

    git clone https://github.com/mjaimin/mdview.git
    cd mdview
    ./install.sh

This builds mdview, copies it to `~/.local/bin` and adds it to your application menu.

To open Markdown files with it by default:

    xdg-mime default mdview.desktop text/markdown

## Use

    mdview FILE.md      # read a file
    mdview FOLDER       # browse a folder; its README opens first

You can also drop a file or folder onto the window.

| Key | Action |
|-----|--------|
| `Ctrl+O` | Open a file |
| `Ctrl+Shift+O` | Open a folder |
| `Ctrl+B` | Show or hide the folder view |
| `Alt+Left` / `Alt+Right` | Back and forward |
| `Ctrl` `+` / `-` / `0` | Zoom in, out, reset |
| `Ctrl+Shift+F` | Full width |
| `Ctrl+Q` | Quit |

Settings are kept in `~/.config/mdview/`. To add a theme, add a block to `assets/style.css`
and a line to `THEMES` in `src/render.rs`.

The folder view skips hidden files, `node_modules` and `target`, and goes six folders deep.
Remote images (`https:`) in a document are still loaded from the network.

## Uninstall

    rm ~/.local/bin/mdview ~/.local/share/applications/mdview.desktop

## License

[MIT](LICENSE). The bundled KaTeX and Mermaid keep their own MIT licenses, in `assets/vendor/`.
