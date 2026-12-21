# M4U — Offline file mixer

- Outcome: Implemented frontend against the agreed Snapshot and command contract.
- Changed: `index.html`, `src/main.ts`, `src/style.css`.
- Independent JPEG, PDF and HTML selection and replacement, filenames, preview, readiness, viewer preferences, project open/save and gated export are included.
- Imports preserve unsaved viewer selections. Opening a project applies stored preferences and displays any recovery notice. Cancellation and errors leave the displayed state unchanged.
- Verification: `npm run build` exited 0. TypeScript passed and Vite 7.3.8 built 6 modules in 213 ms.
- Runtime integration and visual behavior remain unverified. No UI or viewer was launched. Backend command integration must be verified against the final implementation.
