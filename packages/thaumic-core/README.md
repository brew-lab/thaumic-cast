# thaumic-core

Core library for Thaumic Cast, which plays the audio of a computer or an Android phone on Sonos speakers.

## Overview

This crate provides the platform-independent core functionality for Thaumic Cast. It is used by:

- **Desktop app** (`apps/desktop`) - Tauri-based GUI application
- **Headless server** (`apps/server`) - Standalone server binary
- **Android app** (`apps/android`) - Embedded over JNI, with the phone as its only client

## Architecture

[`docs/ARCHITECTURE.md`](../../docs/ARCHITECTURE.md#cores-modules) lists the modules, what each holds and which may
import which.

## Key Types

### Abstraction Traits

These traits decouple core logic from platform-specific implementations:

- `EventEmitter` - Emitting domain events
- `IpDetector` - Local IP detection

### Bootstrap

```rust
use thaumic_core::{bootstrap_services, Config};

// Auto-detect network configuration (for desktop apps with Tauri)
let handle = tauri::async_runtime::handle().inner().clone();
let services = bootstrap_services(&Config::default(), handle)?;

// Or with explicit network configuration (for servers in #[tokio::main])
use thaumic_core::{bootstrap_services_with_network, NetworkContext};

let handle = tokio::runtime::Handle::current();
let network = NetworkContext::explicit(8080, "192.168.1.100".parse()?);
let services = bootstrap_services_with_network(&Config::default(), network, handle)?;
```

### Starting the Server

```rust
use thaumic_core::{AppInfo, AppState, AppType, ArtworkConfig, start_server};

let app_state = AppState::new(
    &services,
    config,
    ArtworkConfig::default(),
    AppInfo::new(env!("CARGO_PKG_VERSION"), AppType::Server),
);

start_server(app_state).await?;
```

## Features

- **Sonos Discovery**: SSDP multicast/broadcast and mDNS/Bonjour
- **Sonos Control**: UPnP on port 1400, or the speakers' own connection on port 1443 when UPnP is switched off
- **GENA Subscriptions**: Real-time transport state notifications, over UPnP
- **Audio Streaming**: WAV with ICY metadata, configurable buffering
- **Latency Monitoring**: End-to-end latency measurement
- **WebSocket API**: Real-time communication with browser extensions

## Configuration

See `Config` and `StreamingConfig` in `src/state.rs` for all available options.

Key configuration options:

| Option                      | Default  | Description                         |
| --------------------------- | -------- | ----------------------------------- |
| `preferred_port`            | 0 (auto) | HTTP server port                    |
| `topology_refresh_interval` | 30s      | How often to refresh Sonos topology |

## License

[AGPL-3.0](../../LICENSE), as the rest of the repository.
