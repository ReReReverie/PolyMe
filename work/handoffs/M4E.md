# M4E — Exporter handoff

Status — Implemented and verified with CLI checks.

## Changes
- `src-tauri/src/export.rs` validates and rewrites static PDFs with lopdf, retaining page streams and text. External PDF URI actions are disabled. Encrypted, repaired, active, oversized, or incompatible PDFs are rejected.
- Static UTF-8 HTML is validated with scraper and loaded into a sandboxed iframe with a restrictive content security policy. Original HTML bytes are recoverable from segmented base64 comments.
- JPEG is decoded and validated before export. PDF offsets are relative to the located header at byte 6 for PDFium compatibility.
- `src-tauri/Cargo.toml` and `Cargo.lock` add lopdf and scraper and remove unused fontdue.

## Verification
- `cargo test --manifest-path src-tauri/Cargo.toml export::tests --quiet` passed 3 tests, including multipage export, HTML recovery, JPEG decoding, static URI links and invalid inputs.
- `rustfmt --edition 2021 src-tauri/src/export.rs` completed.
- PDFium independently opened `work/verification/combined.polyme-test` with 2 pages and extracted “First page: Alpine survey” and “Second page: River survey”. PIL decoded the same file as JPEG 320×180.
- HTML marker “Offline portfolio marker” and full source bytes recovered by the Rust test.
- Full Clippy currently fails on a separate `document.rs` type-complexity warning at line 77. No exporter warnings reported before that failure.

## Limits
25 MiB PDF, 200 pages, 8 MiB UTF-8 HTML. Static HTML only. PDF streams containing HTML comment delimiters are rejected to keep raw PDF data outside the HTML document. Browser and viewer rendering remain unverified. No Git operations or UI launches performed.
