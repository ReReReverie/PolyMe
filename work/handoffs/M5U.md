# M5U — Export settings and size preview

- Changed `index.html`, `src/main.ts`, and `src/style.css`.
- Added Preserve quality, Optimize and Custom settings, validated numeric controls, PDF compression, source sizes and prepared export size breakdown.
- Estimates are debounced and serialized. Revision checks discard stale responses. Export stays disabled until the current estimate succeeds. Retry is available after failure. Canceled operations retain the current estimate.
- Settings restore on project open and remain unchanged during source replacement. Partial saves remain available with valid settings.
- `npm run build` exited 0. TypeScript passed and Vite 7.3.8 built 6 modules in 330 ms.
- A transient CLI Node harness used the installed TypeScript compiler, mocked invoke, a minimal DOM and controlled timers. It exited 0 with `PASS: serialized estimates, stale gating, retry, import settings, cancellation/save reuse, invalid settings`. It checked that stale results cannot enable export, the latest quality is sent, failure permits retry, and invalid settings disable save and export.
- No UI or viewer was launched. Visual layout and native runtime behavior remain unverified.
