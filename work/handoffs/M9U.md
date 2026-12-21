# M9U — Rebuilder interface

- Outcome: Implemented the toolbar picker and accessible Rebuilder dialog with copy as the default and explicit replacement selection.
- Changed: `index.html`, `src/main.ts`, `src/style.css`.
- The dialog shows the selected filename and size, suggested copy name or replacement name, and the effect of each action. Same-format replacement is disabled. Native confirmation and Save As remain backend operations.
- Pending work prevents duplicate submissions and dismissal. Cancellation and errors remain visible for retry, with focus returned to the action. Editor assets, preferences and estimates are untouched.
- `npm run build` exited 0, including TypeScript and Vite.
- A transient CLI Node harness with mocked invoke and DOM exited 0: picker cancellation, copy defaults, names, replacement gating, busy/escape, duplicate prevention, error/cancel retry, success, reset and editor isolation passed.
- No UI, viewer or browser was launched. Native dialogs and visual behavior remain unverified. No Git writes were made.
