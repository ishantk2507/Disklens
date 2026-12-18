# DiskLens 2.7.1 for Windows

DiskLens is a Windows disk analyzer and cleaner built with Rust, Tauri, and React. It scans drives and folders locally and keeps its file index in memory.

- **Explore storage** with an interactive treemap, largest files and folders, search, and app and file-type breakdowns.
- **Smart scan** ranks storage areas worth reviewing and shows the largest files with likely app ownership.
- **Find duplicates** through staged BLAKE3 checks that account for hard links.
- **Clean up** eligible caches, temporary files, and build output through a preview and explicit confirmation. DiskLens uses the Windows Recycle Bin.
- **Monitor drive health** with available SMART readings, live temperature, and SSD endurance estimates.
- **Keep the notch where you want it** with floating placement, edge docking, swipe navigation, and outside-click collapse.

![Expanded DiskLens overview](overview271.jpg)

## Quick start

Download the per-user setup executable from [GitHub Releases](https://github.com/ishantk2507/Disklens/releases) for your Windows architecture. Check **Settings → System → About → System type** if unsure. These unsigned Windows builds may trigger SmartScreen. Verify their origin before running.

| Windows system | Installer |
|---|---|
| 64-bit Intel or AMD | DiskLens-2.7.1-x64-Setup.exe |
| Windows on ARM64 | DiskLens-2.7.1-arm64-Setup.exe |
| 32-bit Intel or AMD | DiskLens-2.7.1-x86-Setup.exe |

The installer includes an uninstaller and requests Microsoft Edge WebView2 Runtime if missing. That step requires internet access. For a portable launch on an x64 computer with WebView2, open **DiskLens-2.7.1.exe**. The target platforms are desktop Windows 10 and 11 with WebView2 support. Use a normal user account. The app starts a read-only scan of the system drive. Choose a drive or folder from the drive menu, or cancel the automatic scan. Review the selected files in Overview. Storage Map opens folders and file details. Large Files searches the index. Duplicates starts optional local hashing. No results go to a server.

## Versions

| Build | Added |
|---|---|
| 2.0 | Likely app, Windows opener, risk-ranked duplicate copies and retained-file preview |
| 2.1 | Storage goals, keyboard shortcuts, Explorer, copy path and saved worker count |
| 2.2 | Clickable app totals, read-only storage suggestions and isolated review tests |
| 2.3 | One-confirmation cleanup, collapsible overview, real Shell recycling tests |
| 2.4 | Borderless notch, saved locations, startup favorites and bounded result selection |
| 2.5 | Windows disk status, interactive Overview, live compact progress and reduced-motion support |
| 2.6 | Native NVMe SMART, live temperature, endurance estimates and drive alerts |
| 2.7 | Smaller expansion, four-edge docking, swipe navigation, taskbar minimize and Windows installers |
| 2.7.1 | Anchored notch animation, outside-click collapse and Smart scan |

## Using the notch

![Compact DiskLens](notch26.jpg)

- Swipe horizontally across the panel with a finger or mouse, scroll horizontally on a trackpad, or use the left and right arrows. The four dots track Overview, Storage map, Large files and Duplicates. Navigation wraps. Vertical scrolling stays inside the current view.
- Drag the DiskLens name or logo, or drag the folded notch itself. Release within 16 logical pixels of an edge of the usable desktop to snap. Release elsewhere to float. Double-click the name or logo to return to the top center. The monitor and relative placement are stored locally.
- The expanded panel is 600 logical pixels wide and grows to 540 pixels tall before scrolling. The folded notch stays at 336 × 38 and rotates on the left and right edges. The panel expands inward and preserves its anchor. Animations honor reduced motion.
- The chevron folds the window into an always-on-top status strip. Click to expand. Esc closes open details first, then toggles the notch. The minus button minimizes to the taskbar. The X button exits.
- Ctrl+O opens Locations. Paste an absolute local path or Browse, then choose Scan or Save. Save with no input bookmarks the current location. Star a location to make it the next startup target. Forget removes a shortcut only. One root is indexed at a time. The worker count and saved paths persist locally.
- Choose Likely app, File type or Extension to compare the three largest groups by logical size. Click an app or extension to search for it. Open Scan details for inaccessible paths and skipped-link counts.
- Click the pulse icon next to Rescan to expand drive details. Escape closes the details. The compact notch shows temperature while idle and gives warnings priority.

## Smart scan

Open Smart scan in Overview after scanning. It groups review suggestions from path, size, and modification dates and lists the five largest individual files with likely app ownership when available. Select a file to inspect its path. The review totals are logical sizes. The separate Cleanup section shows only files that pass the eligibility checks.

The notch expands from its saved position and folds when focus moves to another app. Folder selection and native cleanup confirmation keep the panel open.

## Drive health and SSD life

The app opens read-only Windows storage queries after scanning and samples native sensors every 15 seconds, including in the folded notch. It maps the selected drive letter to a disk number for each reading. No drive statistics are saved. The details timestamp is local time.

- **NVMe** uses the [SMART / Health Information log](https://learn.microsoft.com/en-us/windows/win32/api/nvme/ns-nvme-nvme_health_info_log). Readings include composite temperature, critical warnings, power-on hours, power cycles, spare capacity, host writes in decimal TB, unsafe shutdowns and media errors. The controller may report values shared by several volumes.
- **ATA and SATA** use Windows failure prediction when supported. Attribute 194 is a temperature hint on drives with a valid attribute checksum. The Windows temperature property provides another fallback. Vendor-specific wear attributes are not guessed.
- **Windows status** refreshes independently via a hidden PowerShell Storage query every five minutes on NVMe or every minute otherwise. For other disks Windows may supply [reliability counters](https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-storagereliabilitycounter) if the physical disk matches uniquely. Drivers, permissions, USB bridges and virtual disks can restrict readings. A dash means unavailable. No elevation is requested.
- **Life left** is 100 minus reported percentage used, floored at zero. This measures estimated endurance, not the probability of a healthy drive. Expand Endurance estimate to see the calculation when available. At a constant workload, approximate powered-on hours left equal power-on hours times life left divided by percentage used. This linear extrapolation is especially uncertain at low wear because the controller reports whole percentages. It is omitted when inputs are missing, zero or a warning is present. It does not predict a failure date. Keep backups regardless of status.

## What is using my storage?

Choose **Storage Map → By folder → By app**. The map still represents the current folder while the list shows scan-wide totals. Click an app name to see the matching files in descending size order. Click the filter to clear it.

The totals group paths by likely app, publisher, game or tool. Games can be listed separately from Steam. Unidentified files stay in their own group. This is a path-based estimate, not a list of running processes or an installed-app inventory.

## One-confirmation cleanup

Overview preselects eligible suggestions from the scanned location. Expand **Cleanup** and then a category to review paths, clear individual checkboxes or use **Clear all**. Larger cache groups appear first, followed by older temporary files. **Clean selected** opens one native Yes/No confirmation. No leaves the preview intact. Yes requests recycling and reports moved and skipped counts. Rescan for current totals. Restore items through the Windows Recycle Bin if needed. DiskLens never empties it.

| Current profile only | Eligible files |
|---|---|
| Chrome and Edge | Recognized cache data entries in default or numbered profiles, at least 24 hours old, with that browser closed |
| Rust | Recognized incremental compiler objects and metadata under a marked Cargo target, at least 24 hours old, with Cargo and rustc closed |
| Python | CPython bytecode in __pycache__ with matching source, at least 24 hours old |
| Temp | Direct .tmp files under AppData\\Local\\Temp at least 14 days old |

The build rules cover Documents, Desktop, Projects, source, repos, code and dev inside the current profile. Dependencies, final executables, whole build trees, downloads, cookies and browser history are outside these rules. Caches can regenerate. Old temp files can still matter. Review suggestions before accepting.

The Rust backend pins each preview to the scan generation and a single plan token. Only IDs in that plan can be submitted. It checks process activity per batch and rechecks file identity, timestamps, size, allocation, link count, path rules and exclusive access before recycling. Locked, changed or ineligible entries are skipped. A Windows Shell failure may skip a batch. There is no permanent-delete fallback.

## Planning a cleanup

**Duplicates → Worth reviewing** is informational. Expand a row to inspect its largest example. The size describes the files in that category, not promised savings. Browser caches, temporary files, possible build outputs, Node.js dependencies, older downloads and large personal files require separate review. Modification age does not establish last use. Use the owning application's own tools for managed data.

**Duplicates → Compare files** performs a separate local duplicate pass. Start with a smaller folder if reading many gigabytes would be inconvenient. Duplicate selections stay separate from the Overview cleanup.

### Goals and shortcuts

Set a goal in GiB to suggest lower-risk copies, largest first, within a 30-item review page. A shortfall is displayed without adding higher-risk items. Switching pages clears the selection. Click a file or right-click a Files row to show it in Explorer or copy the path. Ctrl+F searches, Ctrl+R rescans and Backspace navigates up in Map. Worker count is saved locally.

## File details and cleanup

Click a file on the map or in Files. **Likely app** uses folder and system-file rules. **Opens with** asks Windows for the default application for its extension. Neither proves current use, ownership or that a file can be removed. Unknown means insufficient evidence.

Open Duplicates and choose Compare files. DiskLens keeps one matching personal file, prefers a copy outside Downloads and favors an unnumbered name. The suggestions list ranks individual copies across the scan before pagination.

1. **Lower risk** includes matching names outside and inside Downloads or numbered copies like report (1).pdf directly under Downloads.
2. **Review** includes renamed and nested copies. These must be selected individually.
3. Each tier orders by allocated bytes descending, then path. **All groups** is read-only and includes protected groups.

Review both paths before confirming. Application-managed paths, system folders and unsupported files are excluded. The app checks each pair again before requesting Windows recycling. A matching file may still play a different role in another folder.

## Source guide

| Area | Files |
|---|---|
| Traversal, scheduling, aggregate index | src/scanner.rs, src/parallel.rs, src/models.rs |
| File queries and storage reports | src/query.rs, src/insights.rs |
| File association evidence | src/association.rs |
| BLAKE3 and hard links | src/duplicates.rs |
| Eligibility and ordering | src/cleanup.rs |
| Review, confirmation and Windows Shell | src/maintenance.rs, src/cleaner.rs, src/recycle.rs |
| Desktop commands and UI | src/desktop.rs, src/health.rs, src/smart.rs, frontend/telemetry.ts, frontend/ |
| Window position and gestures | src/placement.rs, frontend/Notch.tsx |
| Windows distribution | Tauri.toml, package-windows.ps1 |
| CLI | src/main.rs |

The historical src/storage.rs is inactive and excluded from both binaries.

## Development

Install Rust stable for MSVC, Visual Studio C++ Build Tools with Windows SDK, Node.js and WebView2. In PowerShell from the project directory run

```powershell
npm ci
npm run build
cargo fmt --check
cargo clippy --release --all-targets
cargo test --release
cargo build --release --bin DiskLensDesktop
.\target\release\DiskLensDesktop.exe
cargo run --release --bin Disklens -- C:\ 12 10
```

The CLI accepts a directory, worker count and ranking limit. The desktop executable embeds dist through Tauri. Rebuild the frontend before Cargo whenever UI sources change. React and TypeScript use esbuild. No database is needed.

## Packaging

Run the following from a PowerShell session in the checkout after installing dependencies. The ARM64 and x86 builds also require the matching Visual Studio C++ toolchains and Rust targets. The script uses Tauri CLI 2.13.1 and NSIS. The first build may download packaging tools.

```powershell
.\package-windows.ps1
rustup target add aarch64-pc-windows-msvc i686-pc-windows-msvc
.\package-windows.ps1 -Arch arm64
.\package-windows.ps1 -Arch x86
Get-ChildItem target\installer-* -Recurse -Filter *-setup.exe
```

Only the desktop executable goes into the installer. The CLI remains available from source. The packaging script stages the GUI separately in target so NSIS can patch its copy without changing the portable executable.

## Implementation

Workers take directories from the existing synchronized DFS stack, retain per-worker buffers, publish progress under the scheduler lock and merge after joining. The sorted index aggregates sizes bottom-up. Browsing, filtering, sorting and extension analysis use that index. DiskLens reads nonempty size collisions for a 4 KiB BLAKE3 prefix, then verifies full hashes for remaining candidates. Multi-link candidates are excluded. Cleanup rechecks metadata and hashes for retained and selected files, then requests recycling through Windows IFileOperation with a progress sink that rejects missing recycle flags.

## Verification and reproducible measurements

For 2.7.1, all 33 Rust test executions and 14 frontend assertions passed. The x64 and 32-bit installers were installed, launched, and uninstalled on the x64 test laptop. Both installed apps completed a scan and displayed Smart scan findings. The ARM64 installer and its executable were verified for archive integrity, version, and architecture. ARM64 execution and WebView2 bootstrap on a clean machine were not tested.

Windows x64 release build. Run these separately from ordinary tests. The fixtures use generated data. The health check reads the system drive status.

```powershell
cargo test --release --bin DiskLensDesktop benchmark_fixture -- --ignored --nocapture
cargo test --release --bin DiskLensDesktop query_benchmark -- --ignored --nocapture
.\node_modules\.bin\esbuild.cmd frontend/telemetry.test.ts --bundle --platform=node --outfile=target/telemetry.cjs
node target/telemetry.cjs
cargo test --release --bin DiskLensDesktop native_sample -- --ignored --nocapture
cargo test --release --bin DiskLensDesktop local_status -- --ignored --nocapture
```

v2.7 passed 24 desktop and 9 CLI test executions, Rust formatting, Clippy with unused-code warnings, the TypeScript build and 14 telemetry assertions. Placement tests cover all four edges. On the x64 development laptop, manual checks covered mouse swipes, arrows, floating and docked placement, reset, collapse, taskbar minimize and restore. The 600 × 393 Overview measurement describes the test machine at 100% scale with health and cleanup collapsed. Content and display scaling affect the height.

The three NSIS archives passed integrity checks. Each extracted desktop executable matched its build after accounting for the Tauri NSIS marker, with the expected version and PE machine ID. The x64 and x86 payloads completed scans on the x64 test laptop. Prefer the native architecture. The x86 process sees a different view of some Windows folders under WOW64 and has a smaller address space. Full installation, uninstallation, a missing WebView2 runtime, ARM64 hardware, touchscreens, physical trackpads and mixed-DPI monitor setups were not tested.

v2.6 passed the TypeScript build, formatting checks, Clippy with unused-code warnings, 23 desktop and 9 CLI test executions, and 14 frontend telemetry assertions. The hardware check used the development machine's NVMe SSD without elevation. Its SMART log reported 2% wear and zero media errors. Live refresh in the desktop app showed the temperature moving from 47 °C to 46 °C over one 15-second interval. These observations describe this device at test time. ATA checksums and unavailable readings were tested with synthetic data. Physical SATA, USB and RAID configurations were not tested.

### Previous measurements (v2.5)

The v2.5 release passed TypeScript checking, cargo fmt --check, Clippy with unused-code warnings, 21 desktop and 9 CLI test executions. Some tests are shared. The separately run mixed cleanup test recycled four synthetic files, skipped two, and left unselected and protected files in place. All four were restored and their full contents checked. The Windows disk query returned Healthy, Online and NVMe on this machine.

| Measurement | Observed value |
|---|---|
| C drive, 12 workers, 709,731 files and 118,976 folders | 5.19 s scan, merge and aggregation |
| Peak host working set after opening cleanup | 296,554,496 bytes |
| 512 files of 64 KiB, shared prefix, 12 workers | 2.56 ms scan and aggregation |
| Full duplicate pass on that fixture | 119.11 ms, 256 groups |
| 700,000 synthetic records, median first page | 9.34 ms |
| Same records, median search for ENTRY-123 | 34.09 ms |

The drive and duplicate fixture figures are single observations. The drive scan reported 154 access errors. Report generation, cleanup eligibility, health lookup and rendering are outside that scan time.

The query test builds 700,000 synthetic records in memory and times the first 100 results over nine runs. It excludes disk traversal and WebView rendering. The original query medians on this laptop were 21.79 ms for the largest files and 54.49 ms for ENTRY-123. DiskLens now partitions batches while retaining the requested prefix and reuses a case-folding buffer for ASCII paths. Deep pages can still require substantial memory. The maintenance pass skips directories whose names cannot match the supported rules.

Monitor the executable after a full-drive scan with `(Get-Process -Name DiskLens-2.7).PeakWorkingSet64`. This excludes WebView2 children and the short-lived health query. The historical 738.25 ms scanner-only result used a different workload of approximately 407,000 entries.

### Optional real Recycle Bin test

`cargo test --release --bin DiskLensDesktop live_mixed_batch -- --ignored --nocapture` sends four test files under a unique target subdirectory to the real Windows Recycle Bin. The fixture calls the post-confirmation backend directly and deliberately modifies and locks two other files. Use the printed fixture directory to identify and restore just those four files. Avoid running all ignored tests together because the separate real_shell_dummy test also exercises the live Recycle Bin.

## Limits and safety

- Files and directories show logical bytes. Hard links, compression, inaccessible paths and sparse files can make these totals differ from used space. Reparse points including junctions and cloud placeholders are skipped. The map shows up to 12 large immediate items. Tiny items below 0.4% of the top 12 total remain in the list. The bar shows actual drive usage, with approximate color shares for the largest root items.
- Scanning is a snapshot. Cancellation waits for current directory reads. Large searches and full-volume hashing can use substantial memory and time. File types are extension hints.
- Duplicate cleanup is limited to selected duplicate media, PDFs and archives in the current user's standard Downloads tree with a retained personal copy. Review the paths. The estimate uses allocated bytes. Windows may retain that space until you empty the bin separately. No permanent-delete command, automatic cleanup or guaranteed space target.
- Hashes cover the default data stream. Metadata and alternate streams can differ. Concurrent path changes remain possible. Close programs modifying files before cleanup. Live recycling was tested on synthetic files only. Cancel any unexpected Windows deletion prompt.
- Unsigned release. No background indexing. Tests exercise the scanner, cancellation, junctions, aggregation, rankings, categories, filtering, duplicate groups and rejection of protected cleanup targets.
