<p align="center"><img src="docs/icon.png" width="128" alt=""></p>
<h1 align="center">Longbox</h1>
<p align="center">A comic reader for the Mac, with a wooden shelf and pages that turn like paper.</p>

<p align="center"><img src="docs/demo.webp" width="840" alt="A pile of comics opens on the shelf, a comic opens, a page turns with the hand, and the view goes from panel to panel"></p>

Longbox reads CBZ, CBR, CB7 and CBT files. It opens them where they are, and it never changes them.

## Install

You need a Mac with Apple silicon, macOS 14 or later, and [Rust](https://rustup.rs).

```sh
cargo install instant-coffee
git clone https://github.com/omerguel/longbox.git
cd longbox
coffee build --release
cp -R target/release/Longbox.app /Applications/
```

The build takes about a minute. Then open Longbox and drop a folder with comics on the window.

## The shelf

<img src="docs/shelf.webp" alt="Comics on a wooden shelf, with the issues of a series on one pile">

The issues of a series lie on one pile, and a click takes them apart. New comics have a red sash, and the ones that you have started have a bookmark. Type some letters to search.

## The page

<img src="docs/turn.webp" alt="A page of a comic, half turned">

Take a page at its edge and turn it, swipe on the trackpad, or use the arrow keys. Pinch to zoom. The slider in the toolbar goes to any page, also in a very long comic.

## Panel by panel

<img src="docs/panel.webp" alt="One panel of a comic on the wooden desk">

Longbox finds the panels of a page and shows them one after the other.

## The strip

<img src="docs/strip.webp" alt="A strip of small pages below the open comic">

Move the pointer to the lower edge to see all pages.

## Keys

| | |
|---|---|
| Next or previous page | <kbd>→</kbd> <kbd>←</kbd> or <kbd>Space</kbd> <kbd>⇧</kbd><kbd>Space</kbd> |
| First or last page | <kbd>⌘</kbd><kbd>↑</kbd> <kbd>⌘</kbd><kbd>↓</kbd> |
| Single page | <kbd>⌘</kbd><kbd>1</kbd> |
| Panel by panel | <kbd>⌘</kbd><kbd>2</kbd> |
| Page strip | <kbd>⌘</kbd><kbd>3</kbd> |
| Right to left | <kbd>⌘</kbd><kbd>4</kbd> |
| Group by series | <kbd>⌘</kbd><kbd>5</kbd> |
| Zoom | <kbd>⌘</kbd><kbd>+</kbd> <kbd>⌘</kbd><kbd>−</kbd> <kbd>⌘</kbd><kbd>0</kbd> |
| Bookmark | <kbd>⌘</kbd><kbd>D</kbd> |
| Full screen | <kbd>⌃</kbd><kbd>⌘</kbd><kbd>F</kbd> |
| Back to the shelf | <kbd>Esc</kbd> or <kbd>⌘</kbd><kbd>L</kbd> |

## Development

```sh
coffee dev     # run, and patch on save (needs the nightly toolchain)
cargo test     # drive the app in process, hidden
```

Longbox is written in Rust. One Metal scene draws the shelf, the desk and the book (`src/scene.metal`, `src/press.rs`), and Coffee draws the toolbar.

Made with Coffee: <https://instant.coffee>

## Pictures

The comics in the pictures are in the public domain. The scans are from the Internet Archive: [Captain Science](https://archive.org/details/captain-science-1-images) (1950), [Lars of Mars](https://archive.org/details/LarsOfMars011) (1951), [Space Busters](https://archive.org/details/space-busters-no.-1-spring-1952) (1952) and [Little Nemo](https://archive.org/details/LittleNemo1905-14FromWinsorMccayAsCbz) (1905).
