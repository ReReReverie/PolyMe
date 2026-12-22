# PolyMe manager transfer

The user requested a new manager after direct file editing. The outgoing manager is `01a29516-5e19-7c71-b141-934162ba56ff`. Use registered local project `b5180eb9-3cbb-4619-92ce-6679e862e59a` at `C:\Users\LANZ MARTENE GUIAB\Documents\ChatGPT\PolyMe` and the existing working tree. Read `work/manager-state.md`, `work/tasks.md`, `work/plan.md` and `work/decisions.md`.

PolyMe is an offline Windows Rust/Tauri editor for combining a JPEG, PDF and static HTML into one file. The extension selects the view. Recent milestones added export settings and size estimates, the desktop UI, extension selection, attribution to Bryl Lim’s one-file project, Change format with copy or confirmed rename, and a guided tutorial. The linked GitHub repository is ReReReverie/PolyMe. The last authorized main push was `dd2cc3b`. The newer milestones are local.

M14 adds direct opening and saving on `codex/direct-file-editing`. Open file loads all three embedded views or puts a standalone source in its matching slot. Save file offers Create a copy or Replace original for an opened or saved combined file. Copy requires an unused path. Replacement confirms the path and checks for outside changes. Save uses the existing combined file encoding, with no separate project file. Change format still switches the initial view without editing the content.

Independent synthetic verification confirmed that replacing only HTML preserved JPEG pixels, both PDF pages’ text and rendered pixels, and exactly recovered the new HTML after repeated cycles. See `work/handoffs/M14E.md`, `work/handoffs/M14U.md` and the integration handoff `work/handoffs/M14B.md` for commands, checks and the Windows release.

The app is `outputs/PolyMe.exe`. Visual checks and native dialog testing remain with the user. No app, browser or viewer launches. Do not touch the user’s personal exports or commit verification fixtures. Push only on explicit request. Major changes get a short local commit on a new `codex/` branch.

Reconcile the branch, commit and worker statuses before assigning future work. Work is coordinated through the active manager only. Use separate GPT-6 Luna Max implementation chats under the registered project. The tracker records existing chats and ownership. Await the user’s next request after takeover.
