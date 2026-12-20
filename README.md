# PolyMe

PolyMe is an offline Windows experiment in displaying the same bytes as a JPEG, PDF, or HTML portfolio. Viewer support depends on the viewer and the exported file. See `work/handoffs/M1.md` for the initial evidence.

## Build

Install Node.js, Rust with the MSVC toolchain, Visual Studio C++ Build Tools, and Microsoft Edge WebView2 Runtime.

```powershell
npm ci
npm run tauri -- dev
npm run tauri -- build --no-bundle
```

The release executable is at `src-tauri/target/release/polyme.exe`.

## Verification

```powershell
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
cargo run --manifest-path src-tauri/Cargo.toml --bin generate_fixture
```

For manual viewer testing, close PolyMe and rename the exported file between `.jpg`, `.pdf`, and `.html`. Compare SHA-256 hashes with `Get-FileHash` after each rename. Open JPG in Photos and PDF and HTML in the selected viewers. Disconnect the network to verify offline rendering. Record viewer versions and results for the exact export.
