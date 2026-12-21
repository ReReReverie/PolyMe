# M4B — Backend and integration

## Outcome

Implemented empty-start editor state, independent validated JPEG/PDF/HTML imports, transactional replacement, snapshot responses, independent viewer preferences, partial and complete version 2 projects, and atomic writes. Version 1 recovery preserves the JPEG and preferences, provides a notice, and protects the original project from overwrite during the session.

Integrated the frontend and exporter contracts. PDF and HTML source bytes are stored in the project. Export requires all three inputs. The README describes limits, static HTML sandboxing, PDF web-link handling, legacy recovery and manual testing.

## Verification

All commands below passed on Windows after integration.

```powershell
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npm run build
npm run tauri -- build --no-bundle
```

- Rust: 11 test executions passed across two binaries, including the repeated fixture test. Coverage includes partial/complete round trips, legacy recovery, replacement independence, bounds, atomic overwrite/failure, and multipage export.
- TypeScript and Vite production build passed.
- Windows release build succeeded at `src-tauri/target/release/polyme.exe`.
- `outputs/PolyMe.exe` is 11,904,512 bytes. Its SHA-256 matches the release binary: `46E570842F219A5E4D3BDE1C76400E41F4D3309F0262ADCE3B148D9FC6463ECF`.
- The manager independently checked JPEG decoding, PDFium page/text recovery and HTML recovery using CLI evidence. UI and actual viewer behavior remain for manual testing.

## Limits and follow-up

JPEG is limited to 12 MiB, 12 megapixels and 8,192 pixels per side. PDF is limited to 25 MiB and 200 pages. HTML is limited to 8 MiB of static UTF-8. Projects are capped at 61 MiB. Unsupported active content and incompatible byte sequences produce errors. Web links in PDFs are disabled during export. Legacy title and description remain in the protected original project. There is no autosave.

No app, browser or viewer was launched. Manual viewer checks remain outstanding.
