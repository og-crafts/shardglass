# Releasing Shardglass
1. `desk bump <version>`, write the changelog entry, `desk gate --rust`, `desk window`. Merge to `main`.
2. Windows check of the CI build (recipe: desktop-pipeline `docs/WINDOWS-CHECK.md`).
3. Owner says yes: push tag `vX.Y.Z` (a suffix such as `-SNAPSHOT` makes a pre-release that no installed app is offered).
4. CI puts installers and `latest.json` on a **draft**. The owner publishes a plain version as **Latest**.
5. Install the version before, update it inside the app, and write the result in STATUS.md. A release is not done before this.
6. Site from the tag, ogcrafts.cloud `apps.json`, board, STATUS.md.

**Update key (owner, once, before the first public build):** `npx tauri signer generate -w ~/keys/shardglass-updater.key`,
put the public key and `https://github.com/og-crafts/shardglass/releases/latest/download/latest.json` under `plugins.updater` in
`tauri.conf.json`, store `TAURI_SIGNING_PRIVATE_KEY` and its password as repository secrets, then back up with
`~/bin/backup-secrets`. Losing the key strands every installed copy. The installers are unsigned until that is arranged.
