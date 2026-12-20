# Developing GhostOps on Windows

GhostOps runs a Rust collector and a SvelteKit interface in a Tauri 2 desktop app. Use the desktop build to check real hardware readings, native dialogs and SQLite persistence. A browser preview is available for layout work.

## Set up a Windows x64 workstation

Install Git, a current Node.js LTS release with npm, stable Rust with the `x86_64-pc-windows-msvc` toolchain, and the Microsoft Edge WebView2 Runtime. In Visual Studio Installer, select **Desktop development with C++** and include the x64 MSVC tools and a Windows SDK. The repository supplies the Tauri CLI through npm and builds SQLite through Cargo.

Run these commands in PowerShell. Use the repository root for all subsequent commands.

```powershell
git clone https://github.com/gh0stinthemirr0r/GhostOps.git
Set-Location GhostOps
npm ci
npm run tauri dev
```

Tauri starts Vite at [localhost:1420](http://localhost:1420), builds the Rust executable and opens the desktop window. Stop any standalone Vite session first. The port is fixed in [vite.config.ts](../vite.config.ts) and [tauri.conf.json](../src-tauri/tauri.conf.json).

If compilation reports a missing `cl.exe`, `link.exe` or `windows.h`, let any Visual Studio update finish and verify the C++ workload and SDK. Open a fresh Developer PowerShell for Visual Studio and rerun the command.

### Preview the interface

Run `npm run dev` on its own and open [the dashboard](http://localhost:1420/dashboard). The browser tries to read telemetry from `http://127.0.0.1:7700/api/v1`. A development session without an initial connection can show a **Demo** badge and generated readings. A dropped live connection keeps the previous readings and reports the error. Desktop and production builds never substitute demo telemetry.

## Follow a reading through the app

| Stage | Where to start | Responsibility |
| --- | --- | --- |
| Startup | [main.rs](../src-tauri/src/main.rs) | Loads configuration, starts services and registers Tauri commands. |
| Sampling | [collectors](../src-tauri/src/collectors/) | `SystemCollector` assembles a timestamped `SystemSnapshot`. Platform collectors supply optional data such as Windows disk counters. |
| Processing | [lib.rs](../src-tauri/src/lib.rs) and [storage](../src-tauri/src/storage/) | `GhostEngine` applies sensor corrections, saves snapshots in SQLite, evaluates alerts and maintains the latest snapshot. |
| Transport | [tauri.ts](../src/lib/api/tauri.ts) and [api](../src-tauri/src/api/) | Desktop requests use Tauri IPC. The browser reads selected endpoints from the local Axum server. |
| History | [telemetry.ts](../src/lib/stores/telemetry.ts) | Polls the latest snapshot, skips repeated timestamps and keeps a five-minute chart history. |
| Display | [routes](../src/routes/), [components](../src/lib/components/) and [styles](../src/lib/styles/) | Pages share navigation, charts, dialogs and theme variables. The dashboard animation lives in [overview](../src/lib/components/overview/). |

When changing a metric, update the Rust model and [TypeScript types](../src/lib/types/ghost.ts) together. Check the units in the collector before doing any conversion in the UI. For example, the network collector supplies bytes per second. Dividing by the polling interval again changes the displayed traffic whenever the user adjusts the interval.

Keep a measured zero distinct from a missing sample. Update [preview data](../src/lib/stores/preview.ts) if the snapshot shape changes, and add a regression test near the Rust code that produces or stores the value.

### Local data

The default database is `%LOCALAPPDATA%\GhostOps\ghostops.db`. Development and installed builds can share it. Before testing a storage change or migration, set `db_path` to a separate test database in `ghostops.toml`. GhostOps reads that file from its working directory at startup.

Keep machine configuration, databases, backups and exported reports out of commits. Check screenshots for hostnames, account names and other private details.

## Check a change

Run these checks from a clean checkout before opening a pull request.

```powershell
npm ci
npm run check
npm run build
cargo test --locked --manifest-path src-tauri/Cargo.toml
```

`npm ci` installs the versions in `package-lock.json`. The next steps check Svelte and TypeScript, generate the static frontend in `build/` and run Rust tests against `src-tauri/Cargo.lock`. Include the relevant lockfile when a dependency changes.

For a UI change, exercise the affected page in the desktop build. Check keyboard navigation, the minimum 1024 × 700 window, and the empty state when a sensor or report is unavailable. For a chart, pause and resume the display and check that each new sample advances the time axis once.

### Optional GitHub Actions workflows

The [Windows CI template](workflows/ci.yml) checks pull requests and pushes to the main branch. The [installer template](workflows/release.yml) runs on demand and uploads the installers as build artifacts for review. To enable these workflows in a fork, copy them into `.github/workflows/` and commit them with a GitHub account that has workflow write access. The templates in `docs/workflows/` are inactive.

## Package a Windows release

Keep the version in `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json` aligned with the lockfiles and [changelog](../CHANGELOG.md). Build from the commit intended for the release tag.

```powershell
npm run tauri build -- --ci --bundles nsis,msi
```

Tauri rebuilds the frontend and embeds it in the optimized desktop executable. With the default Cargo target directory, the Windows installers are in these locations.

| Installer | Output |
| --- | --- |
| NSIS setup executable | `src-tauri/target/release/bundle/nsis/*.exe` |
| Windows Installer package | `src-tauri/target/release/bundle/msi/*.msi` |

Test the installers separately on a clean Windows system. Launch GhostOps with Vite stopped, confirm that live readings appear and verify that the app exits cleanly. Generate SHA-256 checksums for the final files and attach them with the installers to the matching [GitHub release](https://github.com/gh0stinthemirr0r/GhostOps/releases). GhostOps 1.0.0 uses manual updates through the Releases page.
