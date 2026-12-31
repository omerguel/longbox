# Longbox

A macOS and iOS app built on Coffee, a Rust UI framework. Before writing UI code, read
Coffee's docs. They're all you need, and you shouldn't have to read Coffee's source:

- https://github.com/Cafekery/Coffee/blob/main/.docs/README.md: which file answers what
- https://github.com/Cafekery/Coffee/blob/main/.docs/guide.md: the model, how to structure an app, the build/drive/verify loop, common mistakes
- https://github.com/Cafekery/Coffee/blob/main/.docs/reference.md: every API and `coffee` CLI command; look names up here instead of guessing
- https://github.com/Cafekery/Coffee/blob/main/.docs/recipes.md: complete, compiling programs for common screens and patterns
- https://github.com/Cafekery/Coffee/blob/main/.docs/ios.md: iPhone apps
- https://github.com/Cafekery/Coffee/blob/main/.docs/web.md: browser apps
- https://github.com/Cafekery/Coffee/blob/main/.docs/ship.md: release builds, signing, updates

(The same files are on this Mac in the `docs` folder of the crate, below `~/.cargo/registry/src/`.)

Workflow: `coffee dev` builds and runs the app and patches it on every save. Verify each change
in the running app: `coffee tree` for structure and state, `coffee shot /tmp/x.png` for pixels
(look at the image), and `coffee click` / `type` / `key` / `scroll` to drive it.
`coffee build --release` makes the shippable .app.

The icon is `bundle/AppIcon.icon`, for Icon Composer. After a change, run `bundle/icon.sh`.

iOS: `coffee ios run` builds the same app for a simulator, boots it headlessly, installs and
launches it, and leaves `coffee tree`, `coffee tap X Y`, `coffee ios shot` and the rest pointed at
it with no --pid; `coffee ios dev` does that on every save. The app's icon, accent colour and
launch background are in assets/Assets.xcassets, and its bundle keys (name, bundle-id, min-ios,
orientations, device-family, team-id, provisioning-profile, entitlements) in
[package.metadata.coffee]. `coffee ios doctor` names anything missing and its fix. A physical
device is driven over TCP: `coffee ios run --device --foreground` prints the inspector's address,
and `coffee --tcp HOST:PORT tree` (or `$COFFEE_TCP`) drives the app from there.
