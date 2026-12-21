# PolyMe tasks

| Task | Luna Max chat | Ownership | Status and evidence | Dependencies |
|---|---|---|---|---|
| M4U | 01a296ec-5ba7-7dd3-8a0e-09e29e7ef5c6 | index.html, src/main.ts, src/style.css | Done. npm run build passed, source reviewed, work/handoffs/M4U.md | Handed off |
| M4E | 01a296ec-4609-7582-ad09-440177ded79c | export.rs, Cargo.toml and lock | Done. Three exporter tests passed, CLI output verified, work/handoffs/M4E.md | Handed off |
| M4B | 01a29516-f981-7a11-93f7-f9a188e858be | main.rs, document.rs, README, gitignore, all integration fixes and final executable | Done. Integrated release and CLI checks passed. Manager verified portable hash. Local checkpoint owner, work/handoffs/M4B.md | M4U/E complete |
| M3 | User | UI and viewer tests | Manual only, unverified | M4 release |

Manager coordinates shared records. M4B owns the Git workflow checkpoint following mixer commit a82de33. The user authorized initial publication to origin/main. Future pushes require an explicit request. No worktrees or app/viewer launches. Historical M1 at 7052e37 and M2 at 97bda52 are documented in work/handoffs/M1.md and M2.md.
