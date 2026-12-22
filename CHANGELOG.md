# Changelog

All notable changes to **Pomodorum** are documented in this file.

## [0.4.4] - 2026-12-22

### Fixed
- **Live Sync & Pre-Session Breathing**: Separated breathing duration (`breathing_duration_ms`) from planned focus duration (`planned_duration_ms`) so 25-minute focus sessions are no longer shortened to 12 seconds when syncing mid-breathing, and fixed the breathing overlay progress (`1/3 → 2/3 → 3/3`).
- **Native File Export (macOS, Windows, Linux)**: Added a native `save_text_export` Tauri command using OS Save dialogs and atomic writes so CSV, JSON, and PPF exports save reliably on desktop (including macOS WebKit/WRY) while keeping Blob downloads in web mode with save/error feedback.
- **Manual & Edit Session Modals**: Added an explicit date picker to `ManualSessionModal` (defaulting to **today** when opened from Analytics instead of the 1st of the month) and switched duration editing in `EditSessionModal` and `ManualSessionModal` to a free string draft so clearing and typing `40` no longer turns into `140`.
- **Midnight Day Rollover & Daily Backups**: Added automatic local midnight rollover detection (interval + window focus/visibility) in the client store without overriding manually selected past dates, and added a periodic 30-minute daily backup loop (`spawn_daily_backup_loop`) across desktop and `pomodorum-web`.
- **macOS Dock Reopen & Native Window Theme**: Handled `RunEvent::Reopen` on macOS so clicking the Dock icon restores the main window when hidden during an active focus session, and synchronized the native window titlebar theme (`Dark`/`Light`/`System`) on startup and preference changes across desktop platforms.
- **Distraction Blocker Matching**: Changed `is_protected_app` from substring matching to exact normalized basename matching (preventing false positives such as Photoshop, Dashlane, or Google Sheets from matching `sh`), added `Info.plist` parsing (`CFBundleExecutable` / `CFBundleIdentifier`) on macOS, and enabled quitting macOS apps by bundle ID or executable name.
- **Honest Platform Capabilities**: Reported `system_dnd: false` on macOS and added `url_scheme: false` to `PlatformCapabilities`, disabling the Do Not Disturb toggle with an explanatory note where OS automation is unavailable and hiding the unimplemented `pomodorum:///` URL scheme card.
- **Session Events Integrity**: Removed duplicate `SessionCompleted` / `SessionAbandoned` / `BreakCompleted` / `SessionExtended` inserts in `session_events`, and recorded signed `delta_ms` (`+300_000` / `-300_000`) on duration adjustments (backwards-compatible with historic `extra_ms` records).
- **Internationalization (EN / ES)**: Propagated `UiLanguage` into the timer engine for localized notifications, tray labels, and break titles; displayed **Paused** instead of **Focusing** while paused; localized break headers dynamically from `active_break_kind`; translated **Session Log** in Spanish; and added a dedicated `CannotRestoreBackupDuringActiveSession` error message localized in both languages.
- **Bidirectional P2P Sync**: Automatically registered authenticated remote peers via `SocketAddr` + optional reply metadata in `P2pExchangeRequest` so the pairing code generator can also initiate P2P sync directly.
- **Responsive UI & Visual Polish**: Fixed narrow-window scrolling in `AgendaView`, moved the Analytics `+` manual session button into the top toolbar so it never overlaps the chart Y-axis, moved the crash-recovery notice into normal flow, replaced the trash icon with `Archive` in `CategoriesModal`, shortened the `QuickCaptureModal` placeholder, aligned the `ImportPlanModal` close button, added a mobile/narrow utility toolbar in `AppShell`, and unified `NotesPane` surfaces.

### Security & Dependencies
- **Tauri CSP & Unix Data Permissions**: Replaced `"csp": null` in `tauri.conf.json` with an explicit Content Security Policy and enforced `0700` on private data/backup directories and `0600` on SQLite databases, WAL/SHM sidecars, and backups on Unix (macOS & Linux).
- **Dependency Modernization (Zero Audit Ignores)**: Upgraded `sqlx` to `0.9.1` (`libsqlite3-sys 0.40`, dropping `rsa`), migrated all timezone/calendar logic from `chrono`/`chrono-tz` to `jiff 1.1.1` (`tzdb-bundle-always`), and cleared all advisories from `deny.toml` and `.cargo/audit.toml`.
- **Hardening & Accessibility**: Replaced ReDoS-prone regexes with linear trimming helpers, migrated `previewBridge` random IDs/tokens to Web Crypto, and resolved ARIA/HTML label and static-analysis findings (SonarQube Quality Gate `PASSED` with `0` unresolved issues).
