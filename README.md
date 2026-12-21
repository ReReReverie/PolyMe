# PolyMe

PolyMe is an offline Windows portfolio editor that exports identical bytes for JPEG, PDF, and HTML views. Viewer compatibility depends on the exact export and viewer version. Test each export manually.

## Run

The portable executable is `outputs/PolyMe.exe`. Windows requires Microsoft Edge WebView2 Runtime. The PDF renderer uses the Windows Segoe UI font.

To build from source, install Node.js, Rust with the MSVC toolchain, and Visual Studio C++ Build Tools.

```powershell
npm ci
npm run tauri -- dev
npm run tauri -- build --no-bundle
```

The release executable is also at `src-tauri/target/release/polyme.exe`.

## Editing

Replace the synthetic image with a JPEG, edit the title and description, and choose PDF and HTML viewer preferences independently. Save a `.polyme` project to preserve the fields and normalized image. Opening a project restores both. Export creates a single file; its extension can be changed without changing its bytes.

There is no autosave. Save the project before opening another project or closing PolyMe.

JPEG imports are limited to 12 MB, 12 megapixels, and 8,192 pixels per side. Images are orientation-normalized and re-encoded. A JPEG containing HTML comment terminators after normalization is rejected with a suggestion to re-export it. A rejected or canceled import leaves the current image intact.

PDF text is rasterized using Segoe UI, so it is not selectable or searchable. Unsupported glyphs and text that exceeds the one-page layout produce an error. The PDF renderer does not perform complex-script shaping. Viewer preferences are saved as unverified.

The HTML portfolio assembles its embedded image locally from segments using a small script. It has no network dependencies and is opened as a local file outside the editor.

## Manual test

1. Replace the image with a JPEG, including one larger than 64 KB. Edit both text fields and choose different PDF and HTML viewers.
2. Save a project, close the editor, reopen the project, and confirm the image, fields, and preferences.
3. Cancel an import, then try an invalid or oversized JPEG. Confirm the previous image remains. Try saving to an unwritable location and confirm any existing file remains usable.
4. Export, close PolyMe, and rename the same file through `.jpg`, `.pdf`, and `.html`. Compare `Get-FileHash` after each rename.
5. Open the JPG in Photos, the PDF in the selected PDF viewer, and the HTML in the selected browser. Confirm the image and the updated document text where applicable. Disconnect the network and reopen HTML. Record the viewer versions and outcomes.

## Checks

```powershell
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri -- build --no-bundle
```

The original synthetic M1 artifact and its evidence remain in `outputs/feasibility` and `work/handoffs/M1.md`.
