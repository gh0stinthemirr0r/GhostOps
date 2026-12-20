# GhostOps user guide

**Windows x64 · Version 1.0.0**

GhostOps shows how your PC is using its resources. Start with the dashboard to see what is busy now. Use snapshots to compare two points in time or a report to keep a copy of the current readings.

## Install and open GhostOps

1. Open the [latest release](https://github.com/gh0stinthemirr0r/GhostOps/releases/latest) and expand **Assets**.
2. Download the Windows x64 installer and run it. The source code archives contain the project files for developers.
3. Launch **GhostOps** from the Start menu. Give the dashboard a few seconds to collect its first samples.

The desktop app uses the Microsoft Edge WebView2 Runtime. If Windows prompts you to install it, finish that step and reopen GhostOps.

To install a newer release, choose **Quit GhostOps** from the Windows system tray and run the new installer.

## Check the source of your readings

Select the status beside the page title to open **Telemetry source**.

| Status | Meaning |
| --- | --- |
| Connecting | GhostOps is waiting for its first reading. |
| Live | The app is receiving readings from the collector. |
| Paused | The display is holding its last readings. |
| Offline | The connection failed. Any readings still visible are from the last successful refresh. |
| Demo | The development browser preview is showing sample data. |

The installed desktop app uses real readings. The browser preview can display live telemetry when it reaches the local GhostOps app. If it starts in Demo mode, it retries every minute. Select **Retry connection** to try sooner.

Use the desktop app for **Software**, **Benchmarks**, **Reports**, **Snapshots**, **Alerts** and **Fleet**, even when a browser preview shows Live.

## Find your way around

| Shortcut | Action |
| --- | --- |
| Ctrl + K | Search for a page by name. |
| ↑ or ↓, then Enter | Pick a search result and open it. |
| Esc | Dismiss search or a dialog. |
| Ctrl + B | Collapse or expand the navigation panel. |
| Ctrl + Space | Pause or resume display updates. |

### Pause the display, pause collection or quit

- **Freeze the display** with Ctrl + Space to read a value. The collector keeps recording in the background. Press the shortcut again to return to current readings.
- **Pause recording** from the GhostOps tray menu with **Pause Collection**. Choose **Resume Collection** to collect new samples again.
- **Hide the window** with the close button. By default, GhostOps stays in the system tray. Choose **Open Dashboard** to bring it back.
- **Exit the app** with **Quit GhostOps** from the tray menu. This also stops the collector.

The animation on the dashboard has a separate pause button. It affects only the animation.

## Investigate a slowdown

1. In **Dashboard → System activity**, select **30s** for a brief spike, **1m** for a recent change or **5m** for a longer trend.
2. Select a metric in the legend to hide or show its line. Hover over the chart to read the values at a particular time. Select **Events** to see available event markers.
3. Under **Top processes**, select **CPU** or **Memory** to rank the five busiest processes by that resource. Choose **View all** to inspect the tracked processes.
4. Open the relevant page for a closer look.

| Page | What to look for |
| --- | --- |
| CPU | Compare individual cores with total usage. One busy core can be easy to miss in the overall average. |
| GPU | Compare GPU load with video memory use. The readings available depend on the graphics driver. |
| Memory | Check how much memory is available and how much swap is in use. |
| Storage | Compare current read and write speeds with the space remaining on each drive. |
| Network | Check which adapters are active and compare receive and transmit rates. |
| Sensors | Select an available sensor to inspect its history. |

CPU percentages for individual processes represent a share of the machine's total CPU capacity. Process tracking defaults to 100 entries. The process list shows the latest sample, so a short-lived process may already have ended by the time you inspect a spike.

## Compare the PC before and after a change

1. Before the change, open **Snapshots → Capture Snapshot**.
2. Name it something recognizable, such as *Before driver update*. Choose which details to include, then select **Capture**.
3. After the change, take another snapshot with the same options. Give it a distinct name.
4. Open **Compare**. Set **Baseline (A)** to the earlier snapshot and **Target (B)** to the later one.
5. Select **Compare** to review changes in the health score and the inventory you included.

A snapshot records readings and inventory. It cannot roll back changes to Windows.

## Run a benchmark

Open **Benchmarks** and choose **CPU Integer**, **CPU Float**, **Memory BW** or **Stability**. Select **Run Test** and wait for the result. The stability test runs several workloads together.

For a useful comparison, repeat the same test with similar background activity and power settings. Compare the results in benchmark history.

## Create an alert

1. Open **Alerts → New Rule** and give the rule a descriptive name.
2. Choose a sensor category, condition and threshold. Check the units against the readings in **Sensors**.
3. Select the severity and cooldown in seconds. The cooldown limits how often the same rule can trigger.
4. Select **Create Rule**. Use the bell in the header to review notifications.

Acknowledging an alert marks that occurrence as reviewed. To stop future alerts from the same rule, turn the rule off in **Alerts**.

## Save a report

Open **Reports → On-Demand Export**, enter a report title and select a format. The preview explains what the selected report will include.

| Format | Best for |
| --- | --- |
| CSV | Sorting or filtering rows of measurements. |
| XLSX | Exploring several worksheets in a spreadsheet application. |
| PDF | Printing a system overview. |
| HTML | Opening a self-contained report in a browser. |

Choose **Generate Report**. The confirmation shows where GhostOps saved the file. You can find previous report entries in **Export History**.

## Adjust collection and find your files

**Settings → Collection Engine → Polling Interval** controls the time between samples. The default is 1,000 milliseconds. A longer interval produces fewer samples and can miss brief spikes.

**Settings → Storage** shows the database path, export directory and retention period. The default retention period is 90 days. Maintenance runs at startup and daily while GhostOps is open. By default, it reduces the detail of snapshots older than seven days.

| Item | Default location |
| --- | --- |
| History database | `%LOCALAPPDATA%\GhostOps\ghostops.db` |
| Optional settings file | `ghostops.toml` in the app's working folder |
| Reports | `.\exports` in the app's working folder |
| Backups | `backups` under the export directory |

Paste `%LOCALAPPDATA%\GhostOps` into the File Explorer address bar to open the database folder. The working folder can vary with the way you launch GhostOps. For a predictable report location, set **Export Directory** to a full folder path you can write to, then quit and reopen the app.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| Values seem frozen | Check for **Paused** in the header and **Resume Collection** in the tray menu. These controls work independently. |
| The status says Offline | Select the status and choose **Retry connection**. If the desktop app stays offline, quit it from the tray and reopen it. |
| The chart is empty | Wait for at least two samples and ensure a metric is selected in the legend. |
| A temperature or GPU reading is missing | Some devices report only their model. Detailed NVIDIA readings depend on driver support for NVML. An unavailable reading has no measured value. |
| Storage shows capacity but no transfer rates | Allow time for Windows disk counters to respond. An idle drive can report zero transfers. **Disk throughput unavailable** means GhostOps has no current counter readings. |
| A report is hard to find | Check the path shown after export and the **Export Directory** setting. Restart GhostOps after changing the folder. |
| Closing the window leaves GhostOps running | This is the default tray behavior. Choose **Quit GhostOps** from the tray menu to exit. |
