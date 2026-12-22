# PolyMe tasks

| Task | Luna Max chat | Ownership | Status and evidence | Dependencies |
|---|---|---|---|---|
| M14B | 01a29516-f981-7a11-93f7-f9a188e858be | main.rs, document.rs, README, integration across released files, build and local checkpoint | Complete. Direct open and save, explicit copy and replacement, 28 tests passed and Windows release verified. work/handoffs/M14B.md | Local checkpoint only |
| M14E | 01a296ec-4609-7582-ad09-440177ded79c | export.rs | Complete. Nine tests and earlier-export smoke test passed. work/handoffs/M14E.md | Released to M14B |
| M14U | 01a296ec-5ba7-7dd3-8a0e-09e29e7ef5c6 | index.html, src/main.ts, src/tutorial.ts, src/style.css | Complete. Frontend build and mock open, save and cancellation checks passed. work/handoffs/M14U.md | Released to M14B |
| M13 | 01a296ec-5ba7-7dd3-8a0e-09e29e7ef5c6 | Frontend menu and tour, README, release, local checkpoint | Complete. Navigation mocks, simulated placement checks and Windows build passed. work/handoffs/M13.md | 837152f |
| M12 | 01a29516-f981-7a11-93f7-f9a188e858be | index.html, src-tauri/src/rebuild.rs messages, README.md, Windows release and local checkpoint | Complete. Change format label and guide, four tests and Windows build verified, work/handoffs/M12.md | afc2865 |
| M11 | 01a29516-f981-7a11-93f7-f9a188e858be | index.html, src/main.ts, src-tauri/src/rebuild.rs messages, README.md, release, checkpoint | Complete. Export as wording, four tests and release verified, work/handoffs/M11.md | 711fbbe |
| M10 | 01a29516-f981-7a11-93f7-f9a188e858be | src/main.ts, src-tauri/src/rebuild.rs, release, local checkpoint | Complete. Naming, no-overwrite checks and Windows build passed. work/handoffs/M10.md | f4bec67 |
| M9B | 01a29516-f981-7a11-93f7-f9a188e858be | Rust rebuild commands, shared validation, tests, Cargo files, README, release, local commit | Complete. Windows file tests and release passed. Manager verified executable hashes. work/handoffs/M9B.md | M9U integrated, local checkpoint only |
| M9U | 01a296ec-5ba7-7dd3-8a0e-09e29e7ef5c6 | index.html, src/main.ts, src/style.css | Complete. Frontend build and mocked checks passed. work/handoffs/M9U.md | Released for integration |
| M8D | 01a29516-f981-7a11-93f7-f9a188e858be | README.md, work/handoffs/M8D.md, local checkpoint | Complete. Reviewed credit and link against supplied repository, diff check passed | Documentation only, starts at 21f1ff9 |
| M7F | 01a29516-f981-7a11-93f7-f9a188e858be | src-tauri/src/main.rs, index.html, src/main.ts, README.md, Windows release, local commit | Complete. Extension picker, validation, mocked checks and release verified. work/handoffs/M7F.md | M6 at f12ef50, local checkpoint only |
| M6U | 01a296ec-5ba7-7dd3-8a0e-09e29e7ef5c6 | index.html, src/main.ts, src/style.css, window sizing in tauri.conf.json, integration and release | Complete. Source review, mock checks, npm and Windows release build passed. Executable verified. work/handoffs/M6U.md | M5 at dd2cc3b, local checkpoint only |
| M5U | 01a296ec-5ba7-7dd3-8a0e-09e29e7ef5c6 | index.html, src/main.ts, src/style.css | Complete. TypeScript, Vite and mocked stale-response, retry and cancellation checks passed. work/handoffs/M5U.md | Released for integration |
| M5E | 01a296ec-4609-7582-ad09-440177ded79c | export.rs and exporter helpers | Complete. Six exporter tests and three sample file checks passed. work/handoffs/M5E.md | Released for integration |
| M5B | 01a29516-f981-7a11-93f7-f9a188e858be | main.rs, document.rs, README, final integration and executable | Integrated on codex/export-options. Rust, frontend and Windows build checks passed. work/handoffs/M5B.md | U and E released. Local checkpoint only |
| M3 | User | UI and viewer tests | Manual only, unverified | Release |

M5 at dd2cc3b was pushed to origin/main by explicit request after M4 and the workflow update. No further push authorized. Short, simple titles for local commits.
