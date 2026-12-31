# Longbox

A comic book reader for the Mac. Reads CBZ, CBR, CB7 and CBT.

```sh
coffee dev               # run, and patch on save
cargo test               # drive the app in process, hidden
coffee build --release   # target/release/Longbox.app
cargo run --example icon -- icon.png
```

One Metal scene draws the shelf, the table and the book (`src/scene.metal`, `src/press.rs`), and Coffee draws the toolbar. The page turn, the zoom, the panel camera and the panel finder are ports of Blood Comics.

Made with Coffee: <https://instant.coffee>
