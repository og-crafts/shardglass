# Status
## Family kit (2026-11-25, branch `feature/family-kit`, local)
Moved onto the OGCrafts kit (`~/projects/desktop-pipeline`, skill `desktop-pipeline`): family shell, tokens (accent blue kept), About and changelog,
updater code (no key yet), CI and repo files (the workflow has never run: no GitHub repo). The shard strip is the signature element.
Checked on Linux: `desk gate --rust`; `desk window` (first time the real window was opened); `tests/e2e.cjs` on ES 9.2: 12 of 13.
"edit a document" fails the same way on main: ES lists the edited document last, off the first page; the edit is saved (later step sees it).
`tests/seed.py` makes the data that check needs. Not checked: Windows, macOS, live core test on this branch, keychain.
## Resume here (2026-11-24 night)
0.1.0 first cut built overnight, local git only (no GitHub repo, nothing pushed or published, no paid model calls).
**Checked:** 27 Rust tests, 6 UI tests; live core test on ES 7.17.28, 8.19.0, 9.2.0 and OpenSearch 2.19.4, 3.3.2 (security off);
13-step browser check on ES 9.2 (`tests/e2e.cjs`, screenshots in docs/screens; before the last look fix: node columns, no wrapping in responses);
an independent code review (20 findings), findings fixed; fixes not re-reviewed.
**Not checked:** the desktop window itself (no display here), the keychain, Windows/macOS, TLS/mTLS/proxy against a real cluster,
real sign-in, the assistant with a real model, MCP from Claude Code.
**Known limits:** no SSH tunnel, SigV4, users/roles, telemetry; ES|QL tab also shows on servers too old for it;
pages stop at 10,000 rows; typing a new secret replaces all secrets of that cluster; counts and ranges can still be probed by AI
when values are hidden; the MCP token is shown to the web layer so it can be copied; assistant answers don't stream.
**Owner:** try the .deb / a Windows build, name (Shardglass is a working name), GitHub repo, then CI, updater, site.
**Next build work:** Windows check, assistant with a real model, SSH tunnel, updater + CI from Dispatch.
