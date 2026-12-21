# M9B — Rebuilder

Implemented native source selection, copy and confirmed same-folder replacement. The source is retained privately as a path and SHA-256 fingerprint. Each action rechecks the source. Copy uses a temporary file with no-clobber persistence. Windows replacement uses MoveFileW without overwrite. The editor project and export estimates are unchanged.

Rebuilder checks the combined JPEG, HTML and PDF structure with a 256 MiB input limit. It rejects links, stale sources, ordinary or damaged files and existing destinations. It cannot repair text-editor damage.

## Verification

```powershell
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri -- build --no-bundle
```

All passed. Rust ran 22 test executions, including synthetic copy, replacement, cancellation, collision, stale source and damaged-file tests. The release command also passed TypeScript/Vite build.

`outputs/PolyMe.exe` is 12,185,088 bytes. Its SHA-256 matches `src-tauri/target/release/polyme.exe`: `DB2F49A16792AB0475BAC7FE3CDC05FFE1D36F111D116551880EF188BE8AF032`.

No UI or viewers were launched. Native dialog behavior remains for manual testing. See README for steps.
