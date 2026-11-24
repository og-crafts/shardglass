# Shardglass design (working name)

2026-11-24. The owner chose approach A (new Tauri app) and asked for end-to-end work overnight with recommended
decisions. Everything marked **call** was decided by Claude without the owner and can be changed.

## Intent
A free, open-source OGCrafts desktop app for looking after Elasticsearch and OpenSearch clusters, with AI help and
MCP that are safe to leave on. The owner works with local, dev and QA Elasticsearch clusters.

## Goals
Several clusters side by side; search, edit, console, index management and diagnosis; MCP tools; an assistant on the
person's own key or a local model; nothing leaves the machine unless asked.
## Non-goals (0.1)
Accounts, hosted sync, dashboards, alerting, users/roles editing, SSH tunnels, SigV4, browser extension.
## Anti-goals
A password reaching the web layer, a model or a log; AI changing data unseen; silently losing big-number precision;
overwriting another person's edit; copying another product's name, look or wording.

## Approaches
A new Tauri app reusing Dispatch parts (**picked by the owner**); B fork of an existing Vue tool (derivative);
C inside Dispatch (clutters an API client).

## Shape
- `crates/core`: no Tauri. Clusters, secrets, transport, gate, diagnosis, MCP, assistant. One entry: `App::call(cmd, args)`.
- `src-tauri`: thin shell, one command `call`, events.
- `src`: React UI. Never holds a stored secret.
- `crates/core/examples/bridge.rs`: test-only HTTP bridge, so the UI can run in a browser. Never shipped.

## Gate
Requests are classified by endpoint: Read, Write, Admin, Destructive, Unknown. Paths that don't normalise cleanly
are refused. People: writes blocked on read-only clusters; destructive needs a confirmation, and the cluster's name
typed on QA and prod (**call**). AI: only typed tools, never raw requests. Off by default per cluster; `read`, or
`write` where every change waits for a click in the app. Prod can't be set to AI write in 0.1 (**call**).
Index allow-lists and field masks apply to AI tools. Document values are replaced by their type unless the cluster
shares values (**call**, default off). These are guard rails; the real boundary is a limited server API key.

## Secrets
OS keychain. If there is none, secrets are kept in memory for the session and the UI says so. Never a plain file.

## Server versions
Elasticsearch 7.17, 8.19, 9.x; OpenSearch 2.19, 3.x. Features are detected, not assumed.
