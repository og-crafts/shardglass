# CLAUDE.md
OGCrafts app; read docs/DESIGN.md, then STATUS.md. Same rules as Dispatch: own look and wording, no comparisons with other products, no Elastic mark in a name or domain; commits use OG Crafts <ogcrafts20@gmail.com> (owner, 2026-11-30; older commits use the og-crafts noreply address, leave them).
- `crates/core` holds everything; `App::call` is the only door. AI tools are typed (`tools.rs`), searches are an allow-list (`privacy.rs` Rules): add a construct only with a test for what it could leak.
- A new endpoint goes into `gate.rs` with a test. Unknown stays Unknown.
- Document JSON goes through `src/lib/json.ts`, never `JSON.parse`.
- node and cargo aren't on PATH in tool calls: `export PATH=~/.local/node/bin:~/.cargo/bin:$PATH`. The box is short on memory: `nice`, `-j2`, one cluster container at a time.
- Browser check: `tests/e2e.cjs` (seed an `orders` index of 120 documents first; needs libasound on LD_LIBRARY_PATH).
- Follow the `desktop-pipeline` skill. `kit/` and `src/tokens.css` are copied or generated: never edit them here; `desk sync`.
