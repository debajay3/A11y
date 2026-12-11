# Native clipboard shortcut patch

Vendored egui-winit 0.35.0 from the Cargo registry, retaining its original license metadata and including the MIT license notice from https://raw.githubusercontent.com/emilk/egui/0.35.0/LICENSE-MIT.

The upstream paste handler consumes Cmd/Ctrl+V even when its text-only clipboard reader returns no content. Emit a Key::Paste request in that case so A11y can read images, HTML, SVG and files through its existing external clipboard handler. Plain-text paste remains unchanged; no empty Paste text event is emitted to text widgets. The editor suppresses duplicate requests when a Paste event is already present.

Remove this patch when the upstream integration preserves non-text paste intent. Regression tests: `cargo test -p egui-winit --lib a11y_clipboard_tests`.
