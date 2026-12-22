# Decisions

- M18 treats ZIP as a source for the existing HTML slot. Resolve `index.html` at the archive root or one enclosing folder, inline local CSS, and encode referenced images directly into the HTML. Archive reads are bounded and in memory. The resulting page follows the existing static content rules and 8 MiB limit.

- M16 adds standalone conversion to Change format. Standalone conversion creates a new output. Combined files use the existing byte-preserving view switch. JPG output writes a single image for a single page or publishes a new folder of numbered images for multiple pages. HTML inputs follow the application's static, self-contained rule. HTML-to-PDF uses isolated WebView2 printing and PDF rasterization uses Windows.Data.Pdf.

- M14 supersedes the separate .polyme project workflow. A combined file is the editable document. Restore the actual embedded versions of all three parts, with no second copy of the original uploads. Opening a standalone file changes only its matching slot. Save and Export require all three parts. Existing files on disk are untouched until the user chooses to save.

- When a combined file is open, Save file offers Create a copy and Replace original. Copy is the default and requires a new destination. Replacement preserves the opened path and extension, checks for outside changes and writes atomically after confirmation.

- M9 adds a Rebuilder for existing combined files. Default to copying. An explicit replacement renames the original in its current directory, preserving every byte. Never overwrite a different file. Both actions are independent of editing the three source assets.

- Rebuild checks the structure of current PolyMe exports, with a 256 MiB input limit to bound memory use. Store the selected path and a SHA-256 fingerprint in the backend and check for source changes after native confirmation. This is a format switch, with no recovery of already damaged bytes.

- M7 chooses the initial extension in the editor and lets the user change the base name in Save As. Keep the extension separate from the content and the preparation cache. Use a suggested name distinct from source files. HTML remains the default.

- M6 applies the supplied HIG overview to the existing Windows app. Retain native Windows chrome, dialogs, conventions and system fonts. Use an adaptive editor, restrained surfaces and accessible controls. Keep manual UI testing with the user.

- Git workflow. Verify and commit each major cohesive change locally with a short, simple title. Push only when the user explicitly requests it. The current request authorizes the initial GitHub push of the completed mixer and these workflow notes. It does not authorize future pushes.

- M4 integration. Project files retain the PDF and HTML sources plus a normalized JPEG. The export rewrites PDF references, retains page text and disables web link actions. Static self-contained HTML runs inside a sandbox with external resources restricted. These choices maintain offline behavior. UI and viewer support remain manual checks.

- M4. The user explicitly approved Astra High for the existing manager and Luna Max for implementation. They requested independent JPG, PDF and HTML imports. Replace the generated views in new projects with file sources. Preserve one export, offline use, separate viewer preferences and manual UI testing.

- Implement the approved Rust/Tauri 2/TypeScript direction in milestone order. Prove the exact same-byte viewer combination before the broader editor workflow.
- Use one Luna Max worker initially because the small GUI, exporter, and fixture share integration dependencies. Manager coordinates only.
- Report observed viewer compatibility only; separate exports cannot replace the primary deliverable without user direction.
- User scope update: stop computer-use testing, prioritize editable MVP, and hand viewer testing to user. This supersedes the initial requirement to wait for M1 viewer passes before M2. Keep compatibility unverified where unobserved. No UI automation or viewer launching is needed for completion.

- User pause: stop implementation while user sleeps; preserve changes and resume from durable state only when requested.

- User explicitly resumed the MVP; finalize existing reviewed implementation without computer use. Reuse passing check evidence and verified executable. Manual UI/viewer testing remains with user.

- M5. The user accepted the three export options and requested a size estimate before export. Measure the actual prepared bytes in memory including wrapping overhead, keep only the latest result and avoid a target size limit. Preserve quality is the default. Optimize prioritizes avoiding size increases. Custom offers image quality, maximum dimensions and PDF compression. Keep uploaded sources unchanged when changing modes.

- M5 supersedes M4 JPEG normalization for newly imported assets. Keep validated JPEG data through its end marker, including any EXIF metadata. Previous re-encoding cannot be undone for older projects. Optimize tries quality 78 and a 1,600 px long edge without enlarging images. Keep the smaller compatible JPEG and PDF independently, with the Preserve output as a fallback. Count HTML encoding expansion as overhead.
