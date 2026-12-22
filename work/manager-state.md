# PolyMe manager state

Active manager `01a29516-5e19-7c71-b141-934162ba56ff` on user-approved Astra High. The user requires short local commits for major changes, with pushes only on explicit request. No worktrees or UI/viewer launches.

M14 on codex/direct-file-editing adds direct HTML/PDF/JPG open and save, selective replacement, and explicit Create a copy and Replace original choices. Sparse PDF support, historical sample checks, frontend mocks, 28 Rust tests and the Windows release passed. Manager synthetic verification confirmed matching JPEG pixels, matching text and rendered pixels on both PDF pages, and exact replacement HTML. Release and output hashes match work/handoffs/M14B.md. M14B owns the local checkpoint. No remote changes authorized.

The user requested a manager transfer after M14. See work/handoffs/manager-transfer-M14.md. No application work remains. The user will verify the Windows interface and viewers manually.

M13 on codex/tutorial adds the menu and guided Tutorial. Frontend build, Windows release and navigation mocks passed. Manager checked markup, CSS, 72 simulated placements, all ten step targets in the compiled frontend, isolation from file commands and matching executable hashes against work/handoffs/M13.md. Local checkpoint only. Manual visual and native accessibility checks remain with the user.

M12 on codex/change-format supersedes Export as with Change format. Manager reviewed the README walkthrough, verified the toolbar, dialog, three choices and separate Export file action in the compiled frontend, and matched the release hashes to work/handoffs/M12.md. Four focused tests passed. Local checkpoint only. No pending assignments or push authorization.

M11 on codex/export-as renames the existing file workflow to Export as. Four focused tests passed. The manager checked the source and built HTML for the three formats and copy default, and verified the final Windows executable hash. No push authorized. Visual and native dialog checks remain manual.

M10 on codex/rebuild-names keeps the basename when changing formats and adds -copy only for same-format copies. Four Rebuilder tests and 18 mocked preview and action cases passed. Manager verified both executable hashes against work/handoffs/M10.md. Local checkpoint only. No pending approvals or assignments.

M9 on codex/rebuild-file follows 429fb87, the local README attribution checkpoint. M9U completed the dialog and mock tests. M9B integrated the picker, byte-preserving file operations and source fingerprint check. Rust formatting, Clippy, 22 Rust test executions, frontend and Windows release passed. Manager verified the release and outputs/PolyMe.exe against work/handoffs/M9B.md. Local checkpoint only. No open assignments or push authorization. The user will test the UI and native dialogs manually.

M7 fixes the missing export extension choice. M7F owns the local checkpoint on codex/export-format. Manager review checked the selector, filename validation, filter mapping and unchanged byte path. Mocked tests passed for three formats, estimate reuse, cancellation and separate project saves. Formatting, Clippy, 19 Rust test executions, frontend and Windows builds passed. Manager verified both executable hashes match work/handoffs/M7F.md. No remaining implementation assignments or push authorization. The user will check the native Save As dialog and viewers manually.

The first M7F turn hit the usage limit during inspection, before any application edits. The same worker resumed after reset at the user's request and switched to the approved branch. The Windows dialog dependency uses the first filter's extension as default. Check the path Windows returns before writing.

M6U completed the toolbar, file rows and adaptive export settings. Mock state checks, frontend build and Windows release passed. Manager checked HTML and CSS parsing, labels, ID references, local resources, JPEG placeholder handling and color contrast. The dark primary button contrast improved from 4.19 to 5.32 against white. Verified the release and outputs/PolyMe.exe match the SHA-256 in work/handoffs/M6U.md. No outstanding implementation work or push authorization. Manual visual and viewer validation stays with the user.

M5 handoffs document the previous size estimates, automated checks and release. Preserve the same export behavior, including the metadata guidance.
