# Status
## Resume here (2026-11-24 night)
0.1.0 first cut built overnight, local git only (no GitHub repo, nothing pushed or published, no paid model calls).
**Checked:** 27 Rust tests, 6 UI tests; live core test on ES 7.17.28, 8.19.0, 9.2.0 and OpenSearch 2.19.4, 3.3.2 (security off);
13-step browser check on ES 9.2 (`tests/e2e.cjs`, screenshots in docs/screens; before the last look fix: node columns, no wrapping in responses);
an independent code review (20 findings), findings fixed; fixes not re-reviewed.
**Not checked:** the desktop window itself (no display here), the keychain, Windows/macOS, TLS/mTLS/proxy against a real cluster,
real sign-in, the assistant with a real model, MCP from Claude Code.
**Known limits:** no SSH tunnel, SigV4, users/roles, updater, CI or telemetry; ES|QL tab also shows on servers too old for it;
pages stop at 10,000 rows; typing a new secret replaces all secrets of that cluster; counts and ranges can still be probed by AI
when values are hidden; the MCP token is shown to the web layer so it can be copied; assistant answers don't stream.
**Owner:** try the .deb / a Windows build, name (Shardglass is a working name), GitHub repo, then CI, updater, site.
**Next build work:** Windows check, assistant with a real model, SSH tunnel, updater + CI from Dispatch.
