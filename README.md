<p align="center">
  <img src="static/ghost.svg" width="70" alt="">
</p>

<h1 align="center">GhostOps</h1>

<p align="center"><strong>Live hardware monitoring, snapshots and performance reports for Windows.</strong></p>

<p align="center">
  <a href="https://github.com/gh0stinthemirr0r/GhostOps/releases/latest"><strong>Download for Windows x64</strong></a> ·
  <a href="docs/user-guide.md">User guide</a> ·
  <a href="docs/developer-guide.md">Build from source</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

GhostOps puts CPU, GPU, memory and network activity on one timeline. When a game stutters or a build slows down, you can see what spiked, open the relevant hardware view and compare the result with an earlier snapshot. A Rust collector saves readings in a local SQLite database so the desktop app can keep recording while the window is hidden.

[![GhostOps dashboard showing the interactive WebGL sculpture, four resource charts, activity history and top processes](docs/screenshots/dashboard.png)](docs/screenshots/dashboard.png)

*The dashboard is a screenshot of the running app in its built-in Demo mode. This keeps the computer name and process list private. The CPU and GPU screenshots below show live readings captured during a Windows build.*

## Install on Windows

1. Open the [latest release](https://github.com/gh0stinthemirr0r/GhostOps/releases/latest) and expand **Assets**.
2. Choose **one** of the Windows x64 downloads below. If you are upgrading, first choose **Quit GhostOps** from the system tray.
3. Start GhostOps and wait for **Live** beside the page title. Give the charts a few seconds to collect samples.

| Download | When to choose it |
| --- | --- |
| `*-setup.exe` | Standard interactive setup. Recommended for most users. |
| `*.msi` | Windows Installer package for an MSI-based installation. |
| `*-standalone.zip` | Extract the folder somewhere writable and run `ghostops.exe` directly. History still uses your Windows profile. |
| `SHA256SUMS.txt` | Compare the checksum of your download with the published value. |

The app uses the Microsoft Edge WebView2 Runtime. The downloads are unsigned, so Windows may display an unknown-publisher prompt. Updates are manual through **Settings → View GitHub Releases**. The release page also includes GitHub's automatic source archives for developers.

<details>
<summary>Check a download in PowerShell</summary>

Open PowerShell in the download folder. Replace the filename if you chose another package. Compare the hash with the matching line in `SHA256SUMS.txt`.

```powershell
Get-FileHash -Algorithm SHA256 .\GhostOps-1.0.0-windows-x64-setup.exe
```

</details>

## Find out what changed

| Question | Where to look |
| --- | --- |
| Which resource is busy? | **Dashboard** overlays CPU, GPU and memory activity over 30 seconds, one minute or five minutes. Toggle individual traces and sort the top processes. |
| Is one thread doing most of the work? | **CPU** lets you select a logical core and compare its history with total CPU usage. |
| Is the graphics card running out of memory? | **GPU** shows VRAM usage, clocks, temperature, power and video engines where available. |
| Is a drive busy or just full? | **Storage** separates capacity from transfer rates, I/O operations and queue depth. **Network** shows traffic by interface. |
| Which program is using resources? | **Processes** shows CPU and memory consumption. **Software** lists installed programs, drivers and services. |
| What changed after a driver update? | **Snapshots** compares a named baseline with a later capture. **Benchmarks** records integer, floating-point, memory bandwidth and stability results. |
| Which protections need attention? | **Security** groups the latest report, protection details and recommendations by severity. Some Windows details depend on permissions. |
| How do I keep a record? | **Alerts** tracks thresholds and cooldowns. **Reports** exports CSV, XLSX, PDF or HTML. |

### Live hardware views

| CPU usage and logical cores | GPU usage, temperature and video memory |
| :---: | :---: |
| [![Live CPU page comparing logical core 3 with overall utilization across 32 threads](docs/screenshots/cpu.png)](docs/screenshots/cpu.png) | [![Live GPU page showing utilization spikes, a temperature trace, VRAM and PCIe throughput](docs/screenshots/gpu.png)](docs/screenshots/gpu.png) |

Select an image to see the full capture. Sensor availability depends on the hardware, driver and operating system. Detailed NVIDIA data comes from NVML. Windows disk activity comes from WMI performance counters. A dash means the collector has no reading for that field.

### Try a before-and-after comparison

1. Open **Snapshots → Capture Snapshot**, name it *Before*, and select the inventory details you want to keep.
2. Make one change, such as switching a power plan. Run the same workload for the same length of time.
3. Capture *After* with the same options. In **Compare**, set *Before* as the baseline and *After* as the target.
4. Check the differences alongside **Benchmarks** or save a report for later. Snapshots record state and cannot roll back Windows changes.

## Controls

| Shortcut or control | Action |
| --- | --- |
| <kbd>Ctrl</kbd> + <kbd>K</kbd> | Search pages. Use the arrow keys and Enter to navigate. |
| <kbd>Ctrl</kbd> + <kbd>B</kbd> | Collapse or expand the sidebar. |
| <kbd>Ctrl</kbd> + <kbd>Space</kbd> | Freeze or resume display updates. Collection continues in the background. |
| <kbd>Esc</kbd> | Close search or an open dialog. |
| Dashboard animation | Drag or use the arrow keys to rotate the sculpture. Pause it or expand it independently of telemetry. |
| Tray menu | Pause collection, reopen the dashboard or quit the app. By default, closing the window hides it in the tray. |

## Data and connections

| Setting | Default |
| --- | --- |
| Collection interval | 1 second |
| History retention | 90 days, with older snapshots compacted after 7 days |
| SQLite database | `%LOCALAPPDATA%\GhostOps\ghostops.db` |
| Optional configuration | `ghostops.toml` in the app's working directory |
| Reports and backups | `.\exports` and `.\exports\backups` relative to the working directory |
| Local API | Enabled on `127.0.0.1:7700` with no token configured by default |
| Fleet and webhooks | Fleet disabled and no webhook destinations configured |

The desktop interface uses Tauri commands. The browser preview reads selected endpoints from the local API. Review **Settings** before sharing a machine or enabling integrations. Reports and snapshots can include machine identifiers, software inventory and process names. Keep local settings, databases and exports out of public issue attachments.

For a local integration, see the [OpenAPI reference](docs/api/openapi.yaml) and [route definitions](src-tauri/src/api/mod.rs). With the default API settings, this PowerShell command displays the service status.

```powershell
Invoke-RestMethod http://127.0.0.1:7700/api/v1/health
```

## Build from source

The published binaries target **Windows x64**. The project uses Tauri 2, Rust, SvelteKit, Svelte 5, TypeScript, Chart.js and WebGL 2. The Windows build requires Node.js with npm, stable Rust for MSVC, WebView2, and Visual Studio's **Desktop development with C++** workload with the Windows SDK. The Windows build was tested with Node.js 24.

```powershell
git clone https://github.com/gh0stinthemirr0r/GhostOps.git
Set-Location GhostOps
npm ci
npm run tauri dev
```

Tauri starts Vite on port 1420. For a browser-only preview, run `npm run dev` on its own and open [localhost:1420](http://localhost:1420). If the local collector is unavailable on first load, the development preview can show labeled sample data. The installed app and production build never substitute demo measurements.

| Command | Result |
| --- | --- |
| `npm run check` | Check Svelte and TypeScript. |
| `npm run build` | Generate the static frontend in `build/`. |
| `cargo test --locked --manifest-path src-tauri/Cargo.toml` | Run the Rust tests against the committed lockfile. |
| `npm run tauri build -- --ci --bundles nsis,msi` | Build the optimized app and Windows installers under `src-tauri/target/release/bundle/`. |

For startup issues, data paths and chart behavior, see the [user guide](docs/user-guide.md). The [developer guide](docs/developer-guide.md) maps a reading from the Rust collector to a chart and explains how to package a build.

## Contributing

[Report a bug](https://github.com/gh0stinthemirr0r/GhostOps/issues/new) with the GhostOps version, Windows version, steps to reproduce and what you expected. For a missing reading, mention the device model and driver version. Redact personal data before posting screenshots. For code changes, include the checks you ran and a screenshot when the interface changes.

## License

GhostOps uses the [MIT License](LICENSE). Fonts, icons and dependencies retain their respective [third-party licenses](THIRD_PARTY_NOTICES.txt).
