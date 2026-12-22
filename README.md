# PolyMe

PolyMe is an offline Windows editor for combining an independent JPEG, PDF and HTML document into one file. Change the extension to view each representation. Viewer compatibility remains unverified until tested.

## References and inspiration

- Bryl Lim’s [one-file](https://github.com/bryllim/one-file) directly inspired PolyMe.
- p2r3’s [beheader](https://github.com/p2r3/beheader) is a reference for polyglot files.
- PortalRunner’s [Renaming This File Changes what it Does](https://www.youtube.com/watch?v=o7qx-wgl3jo) showed me how one file can hold multiple formats, with the extension selecting the viewer.

## Run

Use `outputs/PolyMe.exe`. Windows requires Microsoft Edge WebView2 Runtime.

To build from source, install Node.js, Rust with the MSVC toolchain, and Visual Studio C++ Build Tools.

```powershell
npm ci
npm run tauri -- dev
npm run tauri -- build --no-bundle
```

The release executable is at `src-tauri/target/release/polyme.exe`.

## How one file holds three formats
A polyglot file arranges its bytes so different viewers can recognize and read their own format. PolyMe keeps the JPEG structure intact, stores the HTML in variable-length JPEG comment segments, and appends the PDF data with an adjusted index. Changing the extension tells Windows which viewer to open. The file’s bytes stay the same.

ZIP readers typically look near the end of the file for an index that points to the archive’s contents. That’s why a ZIP can sometimes be appended after another file’s data and still open as an archive. PolyMe currently imports portfolio ZIPs by embedding their HTML, CSS, and images into a self-contained offline page. ZIP format specification

The 240-byte figure is worth clarifying before adding it. PolyMe uses variable-length segments, and beheader describes roughly 200 bytes of extra data for its own layout.

## Tutorial

Open PolyMe and select **Tutorial** in the top menu bar. Use **Next** and **Back** to move through the highlighted controls. Select **Finish**, **Close**, or press Escape to exit. You can start the tutorial again at any time. The tutorial leaves the current files unchanged.

## Editing

Choose a JPEG, PDF and HTML file independently. Each choice replaces only its own file. The editor starts empty. PDF and HTML viewer preferences are independent and do not certify compatibility.

For the HTML slot, choose a standalone HTML page or a ZIP containing `index.html` at the root or inside one enclosing folder. Include linked local CSS and referenced JPEG, PNG, GIF or WebP images in the archive. Paths resolve relative to the page or stylesheet. PolyMe embeds the assets into a self-contained, offline page that must fit the 8 MiB HTML limit. The same picker is available during onboarding. Missing assets, external references and active content are rejected. ZIP files may be up to 16 MiB compressed, 32 MiB expanded and 256 entries.

Use **Change contents** to load all three views of a combined PolyMe file for editing, or to replace only the matching slot with a standalone JPEG, PDF or HTML file. Opening a combined file starts in Preserve quality. Viewer choices remain session preferences.

Use **Save file** or **Export file** to write a combined file after all three slots are ready. Choose JPEG (.jpg), PDF (.pdf), or HTML (.html) under Export format. The output contains all three views regardless of the extension. There is no autosave. Save before closing PolyMe. Export may rewrite the PDF structure to relocate its index while preserving its pages and text.

After opening or saving a combined file, **Save file** offers **Create a copy** or **Replace original**. A copy suggests a new name and never overwrites an existing file. Replacement asks for confirmation, keeps the original filename and extension, and stops if the file has changed or disappeared. **Export file** always opens Save As. A new workspace also uses Save As for its first save.

Preserve quality is the default export mode. Optimize tries JPEG quality 78 with a maximum long edge of 1,600 pixels and lossless PDF compression. It keeps the smaller result, so it can retain the original JPEG and its metadata. Custom lets you select JPEG quality, maximum long edge and lossless PDF compression independently. A maximum edge of zero keeps the original dimensions. The editor estimates the actual prepared file size before export.

Reopened views contain the exported content. Optimized images and rewritten PDFs may differ from the original inputs. Keep the original source files if you need them later.

JPEG imports retain their original image bytes and metadata through the end marker. Trailing data is removed. Preview respects orientation metadata. Preserve retains metadata, including potentially sensitive location information. Custom JPEG encoding can remove that metadata.

## Change format

Use Change format with an intact PolyMe export or a standalone JPG, PDF or HTML file. The editor's open files stay unchanged. Combined exports retain identical bytes and all three views when copied or renamed. Standalone files are converted to either other format.

1. Select **Change format** and choose a file.
2. Choose JPG, PDF or HTML as the new format.
3. For a combined file, select **Create a copy** or **Replace original**. Renaming requires confirmation. For a standalone file, select **Convert** and choose a destination. Existing destinations are never overwritten.

Combined exports can be up to 256 MiB. Converting a JPG to PDF or HTML creates a single page. PDF pages appear in order in HTML. JPG conversion produces one image per page, in a new folder for multi-page documents. HTML must be static, self-contained and offline. Canceled or failed operations leave the original intact.

## Input limits

- JPEG: 12 MiB, 12 megapixels and 8,192 pixels per side. Incompatible JPEG comment sequences are rejected.
- PDF: 25 MiB and 1–200 pages. Use an unencrypted, static PDF without forms or active content. Standard web links are disabled during export. Other unsupported actions are rejected.
- HTML: 8 MiB after embedding, UTF-8, static and self-contained. Standalone pages use embedded data URLs for images and local anchors for links. ZIP imports can include local stylesheets and images. Scripts and frames are unsupported in the input. PolyMe's local wrapper uses JavaScript to display the document in a sandbox.
- Combined files: 256 MiB. Unsupported byte sequences can prevent export. Canceled or invalid imports preserve the previous selection.

## Manual test

1. Choose a JPEG, a multipage PDF with selectable text, and a self-contained HTML page. Confirm filenames, preview and readiness.
2. Replace each file independently. Cancel a dialog and try an invalid or oversized input. Confirm other selections remain intact.
3. Save a combined file, close PolyMe, and open that file again. Replace only its HTML with a new page. Save using Create a copy, then confirm the JPG and PDF views are unchanged and the HTML view has changed. Try Replace original on a disposable file and confirm the prompt.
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

## Windows releases

GitHub Actions verifies pull requests and pushes to `main` on Windows x64. Pushing a stable `vMAJOR.MINOR.PATCH` tag also builds the tagged source and publishes a portable GitHub Release. The executable requires Microsoft Edge WebView2 Runtime on the target machine.

Before releasing, align the version in `package.json`, the root entries of `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, and `src-tauri/tauri.conf.json`. Update the lockfiles with the corresponding package tools. CI checks version consistency on pull requests and `main`. Merge the changes and verify the successful `main` workflow before creating and pushing the matching tag. For example, after updating to 0.1.0 and checking out the verified `main` commit

```powershell
git tag -a v0.1.0 -m "PolyMe 0.1.0"
git push origin v0.1.0
```

The workflow creates a release with `PolyMe.exe` and `SHA256SUMS.txt`. Verify the downloaded executable with `Get-FileHash .\PolyMe.exe -Algorithm SHA256` against the checksum file.

If publishing fails, rerun the failed publish job to reuse the existing artifact. A matching draft can be resumed after its existing assets are verified. Published releases are left unchanged. If a draft contains different assets, inspect it in GitHub and remove the incomplete draft manually before rerunning. If the artifact has expired, rerun the full workflow; a rebuilt executable may differ from the previous build. For an incomplete published release, investigate and repair it manually before retrying.
