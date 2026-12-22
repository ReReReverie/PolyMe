# PolyMe project plan

## Goal and scope

### M14 — Open and save combined files directly

Replace the .polyme project workflow with direct access to HTML, PDF and JPEG. The user wants to open a previously exported file and replace only one part, such as HTML, without re-uploading the others.

- Both Open file and Save file show supported extensions together. Recognize combined exports by content and safely recover the embedded JPEG, PDF and HTML. Selecting a standalone source changes only that slot. Do not silently accept malformed combined files as ordinary inputs. Cancellation and validation failures preserve the editor.
- Opening a combined file selects its extension and starts in Preserve quality. Use the existing estimate and export path for Save file and Export file. Require three valid parts. After opening a combined file, Save file offers Create a copy or Replace original. A copy requires a new destination. Replacement uses the opened path, checks that the file still matches and writes atomically after confirmation. No project or sidecar file is required. Preserve Change format.
- Update the File menu, toolbar, tutorial and README. Verify round trips, selective replacement, malformed inputs, multi-page documents, cancellation, extension handling, estimate correctness and Windows build. Use synthetic fixtures, no UI or viewer launches, no push.

### M13 — Tutorial

Add a compact top menu bar with a directly visible Tutorial option. Start a guided walkthrough on click. Highlight the associated controls and cover Change format, copying and replacing, source files, saving and opening projects, quality settings, viewer preferences, size estimation and export. Keep all tutorial content local.

Provide step progress, Back, Next, Finish and a way to leave at any time. Support keyboard use, smaller windows, dark mode and high contrast. Do not open file dialogs or change user data during the tour. Keep all existing actions available. Verify the frontend behavior and Windows build without launching the app. Commit locally only.

### M12 — Change format

Rename the existing file action to Change format throughout the interface. Add a dedicated README walkthrough with the format choices, copy and rename options, and an example. Keep the initial Export file workflow and all file behavior unchanged.

### M11 — Export as

Use Export as for the existing combined file workflow. Clarify the PDF, JPG and HTML choices and that all three views stay in the file. Remove repair language from the workflow. Preserve copying, renaming, validation and file contents.

### M10 — Rebuilder copy names

When the format changes, keep the source basename in both the preview and Save As. For example, report.pdf becomes report.jpg. Keep the existing -copy suffix for same-format copies, leave replacement unchanged and retain protection against overwrites.

### M9 requested change — copy or replace

The user requested both options following the Rebuilder discussion. Apply them to an existing combined export. No changes to the three source imports, editable project, normal export or estimate.

- Select a PolyMe export and choose JPEG, PDF or HTML. Create a copy is the default and leaves the original untouched. Replace original changes only the extension in the same directory after confirming the exact change.
- Preserve all bytes. Reject unsupported inputs, unchanged replace targets, stale sources and destination conflicts. Cancellation and failures must leave the original usable. No file repair, new archive format or extra output set.
- Verify with synthetic files, including both actions and error paths. Test frontend state and build the Windows executable. No GUI or viewer launches. Local checkpoint only.

### M7 reported issue — choose the export extension

The user saw a file named portfolio and could not change its format. Replace the hardcoded export suggestion with an explicit JPG, PDF or HTML choice in the editor. Keep the name editable in Save As and use the chosen extension. One export still contains all three views. Keep editable .polyme saves separate.

- Make the extension visible before export. Retain the existing HTML default. Choosing the extension does not affect file bytes, quality, estimates or viewer preferences.
- Avoid double extensions, unsupported file types and accidental replacement of an unconfirmed path. Keep cancellation, save errors, legacy protection and atomic writes intact.
- Check all three choices and file naming with CLI tests and a Windows build. Manual UI and viewer tests stay with the user. Local checkpoint only.

### M6 approved change — desktop interface

Apply the user's pasted Apple Human Interface Guidelines overview to the Windows editor. Adapt the guidance on hierarchy, layout, restrained color, depth, typography and accessibility to the existing file workflow.

- Keep the native window and dialogs, present project actions in a toolbar, and make the three source files, quality choice, measured size and primary export action easy to scan. Preserve image preview, independent replacement, project persistence, viewer preferences, privacy notes, failure and cancellation handling.
- Use system typography, light and dark appearances, visible focus, keyboard-accessible controls, text labels and readable contrast. Adapt to narrow windows, zoom and long filenames. Keep all assets local and do not change file formats or export logic.
- Verify the frontend and Windows release with CLI checks only. Manual UI and viewer testing remains with the user. Commit locally on a new branch without pushing.

### M5 approved change — export options and size preview

The user accepted Preserve quality (default), Optimize and Custom. Show each source size and the estimated combined file size before export. There is no required output-size target. Existing input safety limits still apply.

- Preserve quality avoids unnecessary JPEG recompression. Optimize uses a smaller image when useful and lossless PDF compression without increasing the output over Preserve. Custom controls JPEG quality, maximum long edge and PDF compression independently. Keep source assets unchanged when switching modes.
- Measure the actual prepared output in memory, including the encoded HTML, rewritten PDF and container overhead. Use the same preparation path for preview and writing. Update on all asset and setting changes. Clear stale sizes, debounce rapid changes, avoid overlapping expensive jobs and show errors without losing inputs.
- Keep project save/reopen, legacy recovery, viewer choices, single-file export and atomic writes. Save settings with projects and use sensible defaults for older files.
- Verify sizes, modes, replacement, persistence and error paths through CLI checks. Run formatting, lint, tests, frontend and Windows release builds. No application or viewer launches. Commit locally with a short title and do not push.

### M4 approved change — independent source files

The user requested independent JPEG, PDF and HTML uploads combined into one export. This supersedes the title/description generator for new projects. The same manager continues on Astra High with Luna Max implementation workers. The user will test the UI and viewers manually. No desktop automation or viewer launches.

- Provide three independent choose/replace actions, file names, JPEG preview and explicit readiness. Start empty. Each valid replacement changes only that slot. On cancellation or invalid input preserve existing content.
- Save and reopen the three assets and viewer preferences inside a versioned .polyme project without relying on original paths. Support partial saves. Preserve a recovery path for v1 projects.
- Require all three inputs for the single export. Renaming it should show the selected photo, supplied PDF pages and supplied offline HTML respectively. Preserve actual multipage PDF content and text where present. Do not recreate imported documents from a title and description.
- Treat imports as data. Keep uploaded markup out of privileged editor DOM, validate sizes and formats, isolate the offline HTML, and give explicit errors for unsupported inputs. Keep atomic writes.
- Verify with non-UI checks of actual combined bytes, multipage PDF content, HTML and JPEG recovery, project round trips, independent replacement and errors. Run Rust fmt, Clippy, tests, frontend and Windows release build. Deliver outputs/PolyMe.exe and update the manual checklist. Viewer interoperability remains unverified.

### Earlier scope

### Approved scope update

The user has now directed implementation to prioritize the editable MVP and stop computer-use testing. Proceed with import, replacement, fields, project persistence, independent viewer selections, and single-file export without waiting for automated viewer validation. The user will manually test viewer interoperability. Preserve the single-file goal and label unobserved compatibility as unverified. Deliver a Windows build and concise manual test instructions. This supersedes the M1 viewer gate and automated M3 checks below; it does not establish a PDF or Photos pass.

PolyMe is an offline Windows editor for creating a single file that presents a JPEG image, a PDF document, or an HTML portfolio depending on the extension and the viewer. Renaming the export preserves its bytes. Opening it in a supported viewer requires only that viewer.

The agreed direction is Rust and Tauri, a GUI from the first milestone, a replaceable JPEG, editable document and portfolio content, and separate HTML and PDF viewer selections. The architecture below proposes one shared title, a short description, and one image as the first editable document model. It uses a fixed PDF layout and a responsive portfolio template. Compatibility with the exact JPEG/PDF/HTML combination remains unverified.

The editable project stores the image asset and fields authored in PolyMe. The JPEG view shows the selected image. The PDF and portfolio views use that image and the edited fields. OCR, extraction of text baked into imported images, and additional résumé and card layouts are later proposals.

## Architecture

| Component | Responsibility |
|---|---|
| Tauri 2 editor | One Windows window built with TypeScript, HTML, CSS, and Vite. Includes the photo preview, replace action, document fields, viewer selections, and project and export dialogs. |
| Tauri commands | Run scoped operations for loading, saving, and exporting. Keep image processing and file I/O off the UI thread. Return errors the editor can show beside the failed action. |
| Rust document model | Save a versioned JSON document and its source JPEG together locally. Keep the original asset available so the user can reopen the project and rebuild its export. |
| Rust rendering and export | Keep JPEG, PDF, and HTML renderers testable independently, with single-file export behind a separate Rust interface. Use the `image` crate for JPEG handling. Evaluate `printpdf` for the fixed PDF page in the feasibility milestone. Render offline HTML with embedded assets and escaped user text. |
| Compatibility records | Record the Windows version, viewer names and versions, export fixture, and observed outcome. A compatibility claim applies to the same artifact and tested viewer combination. |

Use local files for project and export data. Validate JPEG content and dimensions before decoding, apply image orientation consistently, and use a reduced-size image for the editor preview. Keep generated portfolio content isolated from privileged Tauri commands. Commit a replacement to the editable project only after import succeeds. Preserve the previous usable project or export if a write fails.

## Viewer targets

| View | Initial target | Additional choices |
|---|---|---|
| JPG | Microsoft Photos | |
| PDF | Google Chrome | Firefox, Microsoft Edge, Adobe Acrobat |
| HTML | Google Chrome | Firefox, Microsoft Edge |

The editor starts with Chrome selected independently for PDF and HTML. Additional choices may be shown as unverified until their tests pass. Report each result with the viewer and version. When several viewers are selected, mark the export compatible only when that same file has passed the selected set.

## Milestones and acceptance criteria

### 1. Establish viewer compatibility

- Start with a small Tauri window and one synthetic JPEG. Export a file with a distinguishable test photo, one-page PDF, and a portfolio title with static styling.
- With PolyMe closed, rename the same file through `.jpg`, `.pdf`, and `.html`. Confirm that its bytes compare equal before and after each rename.
- Open the JPG in Microsoft Photos, the PDF in Chrome's PDF viewer, and the HTML in Chrome. Verify that the photo, readable PDF, and styled portfolio render as intended. Verify that the portfolio opens offline.
- Record exactly which viewers and versions passed. If a required initial view fails, record the symptom and stop before broader GUI work. Bring the reproducible result to the user for a scope decision.

### 2. Add the editable project workflow

- Import a JPG, edit the title and description, save the project, close and reopen it, and recover the same photo and fields.
- Replace the photo and export again. Verify that the new image appears in the JPEG, PDF, and HTML views and that the latest fields appear in the PDF and HTML. Confirm that the first export still opens separately.
- Verify that a canceled dialog, invalid JPEG, oversized image, or failed save leaves the last usable project and export available. Show an actionable error for failed operations.
- Test the document model and export failure paths in Rust. Run Rust formatting, linting and tests, TypeScript checking, and a Windows Tauri build before the implementation checkpoint.

### 3. Expand the viewer matrix

- Test Firefox and Edge for HTML. Test Firefox, Edge, and Adobe Acrobat for PDF. Use the same bytes for every viewer claimed compatible with a given export.
- Mark a target as tested only after an observed pass. Record failures and unverified versions alongside passes.

## Project setup and handoff

- The registered local PolyMe project uses [ReReReverie/PolyMe](https://github.com/ReReReverie/PolyMe) as `origin`. The remote reported no branches at setup.
- This Windows host has Rust and Cargo with the MSVC toolchain, Node.js and npm, Visual Studio C++ Build Tools, and WebView2. A Tauri build remains to be verified.
- The user authorized GPT-6.2 Sol High for this planning phase. Start implementation only after an explicit request, using the separately assigned manager and worker chats under the registered PolyMe project.
