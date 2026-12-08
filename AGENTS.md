## Repository layout

- `spec/`: SQLite archive schema in `app-server/schema.sql`, browser gRPC contracts in `.proto` files under `proto/`, and upstream observations in `notes.md`
- `app-server/`: Rust HTTP server in `src/http.rs`, SeaORM archive in `src/archive/`, gRPC clients in `src/browser_worker.rs` and `src/user_browser.rs`, server tools in `tools/`, and generated documentation in `docs/`
- `browser-worker/`: gRPC browser service, scheduler, and generated Go bindings in `protocol/`
- `user-browser/`: gRPC authentication service, persistent Chrome profile, and WebAuthn credentials, and generated Go bindings in `protocol/`
- `internal/`: Go code shared by the server and browser services
- `internal/appdirs/`: OS-specific directory defaults shared with desktop
- `desktop/`: Wails app, server launcher, and frontend
- `tools/`: Shared protobuf code generation and telemetry viewer
- `vite.config.ts`: Build and check tasks

## Working conventions

- This project has not been released yet. Do not preserve backward compatibility or add migration logic for breaking changes.
- Keep Rust unit tests inline with their implementations. Subsystem integration tests go in its `tests/` directory.
- Keep documentation outside `spec/` minimal to avoid multiple sources of truth. Generated references derive from their source definitions; do not maintain them by hand.
- Implementations and callers must follow the relevant contract in `spec/`. Prefer names, types, and schema constraints. Document only guarantees not evident from them, in the narrowest applicable contract. For gRPC, use the relevant `.proto` file.
- Specifications must not depend on implementation code or paths. Keep language-specific generation settings with the consumers, and keep upstream observations and hypotheses in `spec/notes.md` separate from project guarantees.
