# Decisions

- Implement the approved Rust/Tauri 2/TypeScript direction in milestone order. Prove the exact same-byte viewer combination before the broader editor workflow.
- Use one Luna Max worker initially because the small GUI, exporter, and fixture share integration dependencies. Manager coordinates only.
- Report observed viewer compatibility only; separate exports cannot replace the primary deliverable without user direction.
- User scope update: stop computer-use testing, prioritize editable MVP, and hand viewer testing to user. This supersedes the initial requirement to wait for M1 viewer passes before M2. Keep compatibility unverified where unobserved. No UI automation or viewer launching is needed for completion.

- User pause: stop implementation while user sleeps; preserve changes and resume from durable state only when requested.

- User explicitly resumed the MVP; finalize existing reviewed implementation without computer use. Reuse passing check evidence and verified executable. Manual UI/viewer testing remains with user.
