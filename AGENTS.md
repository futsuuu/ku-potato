## Repository layout

- `spec/`: SQLite archive schema, browser service gRPC contracts, and notes on upstream behavior
- `app-server/`: Rust HTTP server that retrieves and archives course data and files
- `browser-worker/`: gRPC service that uses chromedp to automate web apps without public APIs
- `user-browser/`: gRPC service that manages sign-in and WebAuthn credentials using a persistent Chrome profile
- `google-drive/`: Rust HTTP client for listing Google Drive folders and downloading files
- `desktop/`: desktop app built with Wails and Solid 2
- `tools/telemetry-view/`: telemetry viewer
- `vite.config.ts`: build, development, and verification tasks

## Working conventions

- This project has not been released yet. Feel free to make breaking changes to improve the design. Do not preserve backward compatibility or add migration logic.
- Implementations and callers must follow the relevant contract in `spec/`. Prefer names, types, and schema constraints. Document only guarantees not evident from them.
- Specifications must not depend on implementation code.
- Keep documentation outside `spec/` minimal.
- When using another program within this repository's scope, trust it completely. Each responsibility belongs to exactly one program and must never be shared.
