# M5B — Export options integration

## Outcome

Implemented settings persistence with defaults for older projects, source-size snapshots, and the `estimate_export` command. Estimation and export share the same prepared bytes. A single cache entry is keyed by source revision and settings. A separate preparation gate serializes expensive work without holding the session lock. Revision and request checks prevent stale results from replacing the cache.

JPEG imports retain the original image through its end marker, preserving quality and metadata. Trailing data is removed. Preview applies orientation metadata. The UI and README warn that Preserve and Optimize can retain location metadata.

## Verification

All commands passed on Windows after integration.

```powershell
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npm run build
npm run tauri -- build --no-bundle
```

- Rust: 17 test executions passed across two binaries, including the repeated fixture test. Coverage includes cache invalidation and stale publication, preserved JPEG bytes and trailing data, partial and complete settings persistence, legacy defaults, size accounting and export modes.
- TypeScript and Vite production build passed.
- Windows release build produced `src-tauri/target/release/polyme.exe`.
- Copied to `outputs/PolyMe.exe`, 12,143,616 bytes. Both binaries have SHA-256 `4ECDE6EF03D869BBC3B9E6C18D79B6EC695568A78C2E712D296947027D56BDBE`.
- `git diff --check` passed.

No app, browser or viewer was launched. Native UI and viewer behavior remain for manual testing. The README includes instructions to compare estimated sizes against actual exports.
