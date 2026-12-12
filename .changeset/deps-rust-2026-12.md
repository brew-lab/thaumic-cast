---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
---

chore(deps): update the Rust dependencies, including the windows crates to 0.101

Takes the Rust updates dependabot proposed in #319 (mdns-sd 0.22, uuid, bytes, log, anyhow, tauri-plugin-shell 2.6, tauri-plugin-log and others), and moves all of the windows-rs crates that we use to 0.101 together: `windows`, `windows-sys`, `windows-core` and `windows-version`. Browser-wide capture's COM objects need `windows-core` and `windows` to match, so they move as one, and dependabot no longer holds `windows-core` and `windows-version` back.
