# PolyMe

PolyMe is an offline Windows editor for combining an independent JPEG, PDF and HTML document into one file. Rename the export to view each representation. Viewer compatibility remains unverified until tested.

PolyMe was inspired by Bryl Lim’s [one-file](https://github.com/bryllim/one-file) project.

## Run

Use `outputs/PolyMe.exe`. Windows requires Microsoft Edge WebView2 Runtime.

To build from source, install Node.js, Rust with the MSVC toolchain, and Visual Studio C++ Build Tools.

```powershell
npm ci
npm run tauri -- dev
npm run tauri -- build --no-bundle
```

The release executable is at `src-tauri/target/release/polyme.exe`.

## Tutorial

Open PolyMe and select **Tutorial** in the top menu bar. Use **Next** and **Back** to move through the highlighted controls. Select **Finish**, **Close**, or press Escape to exit. You can start the tutorial again at any time. The tutorial leaves the current project unchanged.

## Editing

Choose a JPEG, PDF and HTML file independently. Each choice replaces only its own file. The editor starts empty and permits partial project saves. All three files are required for export. PDF and HTML viewer preferences are independent and do not certify compatibility.

Save a `.polyme` project to preserve the source assets and preferences without relying on original paths. Opening a project restores them. There is no autosave. Save before opening another project or closing PolyMe. Export may rewrite the PDF structure to relocate its index while preserving its pages and text.

Preserve quality is the default export mode. Optimize tries JPEG quality 78 with a maximum long edge of 1,600 pixels and lossless PDF compression. It keeps the smaller result, so it can retain the original JPEG and its metadata. Custom lets you select JPEG quality, maximum long edge and lossless PDF compression independently. A maximum edge of zero keeps the original dimensions. The editor estimates the actual prepared file size before export.

Choose JPEG (.jpg), PDF (.pdf), or HTML (.html) under Export format. Save As suggests an editable name with that extension. The export contains all three views regardless of the chosen extension. Project saves remain separate `.polyme` files.

JPEG imports retain their original image bytes and metadata through the end marker. Trailing data is removed. Preview respects orientation metadata. Preserve retains metadata, including potentially sensitive location information. Custom JPEG encoding can remove that metadata.

Version 1 projects can recover their JPEG and viewer preferences. The original is protected from overwrite during the session. Save the recovered project under a new name. Legacy title and description remain in the original file.

## Change format

Use Change format (formerly Export as) to change the extension of an existing PolyMe export, for example `report.pdf` → `report.jpg`. The bytes stay identical and all three views remain in the file. The open project is unchanged.

1. Select **Change format** and choose the existing PolyMe file.
2. Choose JPG, PDF or HTML as the new format.
3. Select **Create a copy** to keep the original and choose a new destination, or **Replace original** to rename it in the same folder after confirmation. Existing destinations are never overwritten.

Change format accepts intact PolyMe exports up to 256 MiB. Links and ordinary files are unsupported. If selection fails, choose an intact PolyMe export. Replacing requires a different format.

## Input limits

- JPEG: 12 MiB, 12 megapixels and 8,192 pixels per side. Incompatible JPEG comment sequences are rejected.
- PDF: 25 MiB and 1–200 pages. Use an unencrypted, static PDF without forms or active content. Standard web links are disabled during export. Other unsupported actions are rejected.
- HTML: 8 MiB, UTF-8, static and self-contained. Use embedded data URLs for images and local anchors for links. Scripts and frames are unsupported in the input. External stylesheets and images are not bundled. PolyMe's local wrapper uses JavaScript to display the document in a sandbox.
- Project: 61 MiB. Unsupported byte sequences can prevent export; the editor reports an actionable error. Canceled or invalid imports preserve the previous selection.

## Manual test

1. Choose a JPEG, a multipage PDF with selectable text, and a self-contained HTML page. Confirm filenames, preview and readiness.
2. Replace each file independently. Cancel a dialog and try an invalid or oversized input. Confirm other selections remain intact.
3. Choose different viewer preferences, save a partial or complete project, close PolyMe, and reopen it. Confirm assets and preferences are restored.
4. Export, close PolyMe, and rename the same file through `.jpg`, `.pdf`, and `.html`. Compare `Get-FileHash` after each rename.
5. Open the JPG in Photos, the PDF in the selected PDF viewer, and HTML in the selected browser. Check the actual PDF pages and text and the supplied HTML content. Disconnect the network and reopen HTML. Record viewer versions and results.
6. Change between Preserve, Optimize and Custom. Check that the source sizes stay unchanged and the estimate updates. Export each mode and compare the actual file length with the displayed estimate. Try invalid Custom values and confirm export is disabled until corrected.
7. Use Change format on a synthetic PolyMe export to create a copy in another format. Compare SHA-256 hashes with `Get-FileHash`. Repeat with Replace original on a disposable copy. Check cancellation and an existing destination, then confirm the original bytes remain available.

## Checks

```powershell
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri -- build --no-bundle
```

Historical M1 evidence remains in `outputs/feasibility` and `work/handoffs/M1.md`.
