# Shardglass (working name)

A free desktop app for looking after Elasticsearch and OpenSearch clusters, with AI help you stay in charge of. By OGCrafts. MIT.

- Several clusters side by side, with health and plain findings about what needs attention.
- Search with simple text, Query DSL, ES|QL or PPL, and SQL. Numbers keep every digit; an edit never overwrites someone else's.
- A console, index management, and confirmation before anything that can't be undone.
- MCP for AI apps on your computer, and a built-in assistant on your own key or a local model. Off per cluster until you turn it on. Document values stay hidden unless you share them, and every change waits for your click.

No account, no tracking. Passwords live in the system keychain.

Elasticsearch is a trademark of Elasticsearch B.V., registered in the U.S. and in other countries. Shardglass isn't affiliated with Elastic or OpenSearch.

## Develop
    npm ci && npm test && npm run build
    cargo test -p shardglass-core            # SHARDGLASS_LIVE=http://127.0.0.1:9200 adds the live test
    npm run tauri dev                        # desktop
    cargo run -p shardglass-core --example bridge -- 5298 /tmp/sg   # then SHARDGLASS_BRIDGE=http://127.0.0.1:5298 npm run dev
