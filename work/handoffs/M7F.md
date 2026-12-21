# M7F — Export format

Added a visible JPEG (.jpg), PDF (.pdf), HTML (.html) selector with HTML as the default. The chosen format is passed only to export, independently of settings and estimates. Save As suggests an editable PolyMe-export filename, avoiding source-name collisions. The matching native filter sets the Windows default extension.

The backend validates the returned path before writing. Missing, conflicting and repeated format extensions are rejected without changing the confirmed path. Atomic writing and legacy protection remain in place. Project saves use a separate PolyMe-project.polyme suggestion.

## Verification

```powershell
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npm run build
npm run tauri -- build --no-bundle
```

All passed. Rust ran 19 test executions, including format and suffix cases. A transient TypeScript/Node mock verified the three export arguments, no format-change invocation, cancellation and unchanged project-save arguments.

The release executable was copied to `outputs/PolyMe.exe`, 12,071,424 bytes. Both copies have SHA-256 `2522A15D635C142428F691101B460EBAF9D5474B0C92C0968C94D9C33FEFA36F`.

No UI or viewer was launched. Native Save As behavior remains for manual testing.
