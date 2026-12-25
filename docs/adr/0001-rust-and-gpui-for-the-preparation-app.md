# Rust and GPUI for the Preparation App

The Preparation App is built in Rust with GPUI, while the Player is a static SolidJS app. Tauri with a web interface would have let both apps share the same playback code, but experimenting with Rust is a goal of this project in its own right, so we chose GPUI anyway.

## Consequences

The Lead-in calculation is written twice, once in Rust and once in TypeScript. Both implementations are checked against the same shared test cases so that a preview on the Mac matches what the Player does. We chose this over compiling the Rust to WebAssembly to keep the Player simple.
