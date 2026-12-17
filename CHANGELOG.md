# Changelog

## v1.29.1 - 2026-12-17
- **Type:** patch
- **Description:** The executable is now called LTF-MediaBox.exe, also in GitHub releases.
- **Notes:** A copy installed as ltf-mediabox.exe takes the new name by itself at the next start.

## v1.29.0 - 2026-12-17
- **Type:** minor
- **Description:** Updates from GitHub releases: Settings, General can check for a new version at start, install it automatically, or check and install on request.
- **Notes:** A download is installed only when its SHA-256 matches the one published with the release. Automatic installs wait until no download is running, then the app restarts on the new version.

## v1.28.0 - 2026-12-17
- **Type:** minor
- **Description:** LTF Boxarr is now LTF MediaBox: new name for the app, its executable (ltf-mediabox.exe), data folders, shortcuts, startup entry, and exports (.ltfmediabox).
- **Notes:** The first start moves the data from the LTF Boxarr folders, after checking the copy; it waits if LTF Boxarr is still open. The startup entry and a magnet association of the old name are taken over, and exports of LTF Boxarr can still be imported.

## v1.27.2 - 2026-12-17
- **Type:** patch
- **Description:** The add-to-Torbox field takes several magnets and links, one per line, and the name field is gone.
- **Notes:** Each line is checked; the first wrong line is named. The password applies to the web links.

## v1.27.1 - 2026-12-17
- **Type:** patch
- **Description:** The add-to-Torbox dialog is a single form: a drop zone for torrent files, one field for magnets and links, a password, and an optional name. User data exports no longer include the download queue.
- **Notes:** Importing an older export keeps the queue of this PC. The password is disabled for magnets, and the field is hidden while torrent files are chosen.

## v1.27.0 - 2026-12-17
- **Type:** minor
- **Description:** Settings, Data: Export user data writes settings, API keys and tokens, the download queue, and cached lists to one file encrypted with a password; Import user data restores it and restarts the app.
- **Notes:** AES-256-GCM with a key derived from the password (PBKDF2-SHA256, 600,000 rounds), so the file opens on any PC with the password and not without it.

## v1.26.1 - 2026-12-16
- **Type:** patch
- **Description:** Every setting saves by itself; the Save button is gone. Typed values are checked and saved shortly after the last key.
- **Notes:** A value that cannot be used is reported and not saved until it is fixed. Lists, Torbox, and the provider check reload only when a value they depend on changed.

## v1.26.0 - 2026-12-16
- **Type:** minor
- **Description:** New setting Resume on launch, in Settings, Downloads: paused downloads continue by themselves when the app starts.
- **Notes:** Off by default. It acts as Resume all, 1.5 seconds after the start.

## v1.25.2 - 2026-12-16
- **Type:** patch
- **Description:** After a restart, queued downloads show the progress they already had instead of 0 until they start.
- **Notes:** The progress is read from each partial file, only reading it.

## v1.25.1 - 2026-12-16
- **Type:** patch
- **Description:** Starting a download no longer switches to the Downloads page; the page stays and says how many files were added.

## v1.25.0 - 2026-12-15
- **Type:** minor
- **Description:** The window reopens where it was and fades out when closed, search results can be limited to Torbox-cached ones and can hide excluded words, and the Torbox page shows what the app is downloading.
- **Notes:** Excluded words are set in Settings, Search, separated by commas or semicolons. The torrent page button is gone, as the provider logos open the pages. A thirteenth tray icon matches the accent row, and covers of pages opened again are kept in memory.

## v1.24.2 - 2026-12-15
- **Type:** patch
- **Description:** Every provider logo of a result opens its page there, merged results keep the page of each provider, and Torrentio and Il Corsaro Viola keep only Italian and English releases.
- **Notes:** A merged result kept only the page of the provider that answered first, often none. Knaben results now open on The Pirate Bay or Nyaa directly, and SubsPlease results open on the page of their show.

## v1.24.1 - 2026-12-15
- **Type:** patch
- **Description:** Torrentio and Il Corsaro Viola leave out Russian releases, and Il Corsaro Viola has its own icon.
- **Notes:** A release is left out when its name is in Cyrillic or it comes from RuTracker, Rutor, NNM-Club, or Kinozal.

## v1.24.0 - 2026-12-15
- **Type:** minor
- **Description:** Torrentio and Il Corsaro Viola find films and the season packs of series and anime by IMDb or Kitsu id.
- **Notes:** Torrentio gives the size of one episode, so its packs show an estimate (≈ episode × episodes) until another source or Torbox gives the real size. Il Corsaro Viola is asked at most six times a minute, as it blocks more frequent searches.

## v1.23.0 - 2026-12-15
- **Type:** minor
- **Description:** Seven new torrent providers: TorrentGalaxy, BitSearch, Knaben, Torrents-CSV, BTDigg, TorrentDownloads, and LimeTorrents.
- **Notes:** All start enabled and can be switched off or given another address in Settings, Search.

## v1.22.4 - 2026-12-15
- **Type:** patch
- **Description:** Closing a dropdown no longer leaves the window frozen; a dropdown closes completely every time.
- **Notes:** Since 1.22.2 a dropdown closed for the second time never finished closing and stopped taking clicks.

## v1.22.3 - 2026-12-15
- **Type:** patch
- **Description:** A dropdown with nothing chosen, such as Add to, opens below its box again instead of over it.

## v1.22.2 - 2026-12-15
- **Type:** patch
- **Description:** Every dropdown opens below its box with the slide of Fluent menus, and its box keeps showing the chosen entry while the list is open.

## v1.22.1 - 2026-12-15
- **Type:** patch
- **Description:** Pressing the status box while its list is open closes the list every time.

## v1.22.0 - 2026-12-15
- **Type:** minor
- **Description:** A title can be removed from AniList or Refract from its list, every status in the list has its icon, and pressing the box again closes the list.
- **Notes:** Removing asks first, because AniList and Refract also delete the progress, rating, and review of the title.

## v1.21.3 - 2026-12-15
- **Type:** patch
- **Description:** The Add to list is back to its earlier look and opens below the box.

## v1.21.2 - 2026-12-15
- **Type:** patch
- **Description:** The Filter button on Discover sits as close to the search field as other buttons, and the Add to list opens downward.

## v1.21.1 - 2026-12-15
- **Type:** patch
- **Description:** The refresh buttons beside the status bars of AniList, Shows, and Movies sit as close as the buttons on other pages.

## v1.21.0 - 2026-12-15
- **Type:** minor
- **Description:** A green or red dot before each torrent shows whether Torbox already has it cached.
- **Notes:** One read-only request per search, which does not count toward the hourly limit for adding. Switched in Settings, Search, Torbox availability.

## v1.20.2 - 2026-12-15
- **Type:** patch
- **Description:** Watching comes first on every list, and Refract statuses carry the AniList names.
- **Notes:** Planned is Planning, In progress is Watching, On hold is Paused. The pages open on Watching.

## v1.20.1 - 2026-12-15
- **Type:** patch
- **Description:** Refract is split into a Shows and a Movies page, and the statuses follow the same order and symbols as AniList.
- **Notes:** Covers load faster: smaller pictures, the ones on screen first, and the Refract list is prepared when the app starts.

## v1.20.0 - 2026-12-15
- **Type:** minor
- **Description:** Refract integration for series and movies: a My Refract page by status, drag to change a status, and Add to on series and movie pages.
- **Notes:** Torrent sources are checked when the Search settings open, with their answer time. Test in Integrations no longer moves the focus to a field. The window and shortcuts use an icon file of their own, so Windows shows the new icon.

## v1.19.1 - 2026-12-15
- **Type:** patch
- **Description:** Deleted Torbox items leave the list at once, and several are deleted ten at a time; new application icon.
- **Notes:** An item comes back only when Torbox refuses to delete it. The tray icon is unchanged.

## v1.19.0 - 2026-12-15
- **Type:** minor
- **Description:** Faster downloads over several connections and the fastest Torbox server, download priorities by drag and drop, and adding magnets, torrent files, or links.
- **Notes:** Start with Windows and start minimized, a choice of tray icons, Font Awesome 7 icons, a search field on the Downloads page, a refresh button for torrents, and multi select that ends with the last selection. My comes before Torbox in the menu.

## v1.18.3 - 2026-12-14
- **Type:** patch
- **Description:** Dragging in the color picker is smooth.
- **Notes:** Every mouse movement was worked on, which left no time to draw; now the newest position is used once per frame.

## v1.18.2 - 2026-12-14
- **Type:** patch
- **Description:** The color picker follows the pointer without skipping, and dialogs close when the space around them is clicked.
- **Notes:** The AniList refresh button has exactly the height and frame of the tab bar beside it.

## v1.18.1 - 2026-12-14
- **Type:** patch
- **Description:** Memory no longer grows while browsing covers, and it is given back when the window is minimized or in the tray.
- **Notes:** Only covers near the visible part of a page are kept, at the size they are shown. Integrations have instructions for TheMovieDB and Torbox instead of notes, and the AniList refresh button has the hover of a normal button.

## v1.18.0 - 2026-12-14
- **Type:** minor
- **Description:** Add anime to AniList or change their status from the title page, and test the connection of each integration.
- **Notes:** Each kind of title now searches only suitable providers, so games no longer show anime. Fonts are listed in their own typeface. Settings tabs have equal widths and a new order, and all buttons with text have icons, also in dialogs.

## v1.17.0 - 2026-12-14
- **Type:** minor
- **Description:** Popular games, Explore pages, fonts, two more icon libraries, and reorganized settings.
- **Notes:** Settings and encrypted keys are now in AppData\Roaming\LTF\LTF Boxarr; existing ones are moved at the first start. Explore loads more titles while scrolling. The back button of the mouse works. BitTorrented and the About tab were removed.

## v1.16.0 - 2026-12-14
- **Type:** minor
- **Description:** Drag an anime onto a status in My to change it on AniList, and every page stays as you left it.
- **Notes:** My uses the same joined tab bar as Settings, with new Completed and Dropped tabs, and the bar stays visible while scrolling. Open titles, their torrent lists, and scroll positions are kept when switching pages.

## v1.15.6 - 2026-12-14
- **Type:** patch
- **Description:** Settings tabs are now one joined bar with icons.
- **Notes:** In narrow windows the bar shows only names, then only icons. Fixed the Light and Dark button icons keeping the wrong color after switching mode.

## v1.15.5 - 2026-12-14
- **Type:** patch
- **Description:** The Torbox list updates by itself within a few seconds while its page is open.
- **Notes:** A light check every 2 seconds looks for changes and loads the full list only when something changed. It pauses when the window is minimized or another page is open. The slower refresh while idle from 1.15.4 is removed.

## v1.15.4 - 2026-12-14
- **Type:** patch
- **Description:** Faster Torbox list refresh with fewer requests.
- **Notes:** Uses the combined Torbox list, loads it together with the queues, and falls back to the separate lists. Automatic refreshes are less frequent while nothing is downloading.

## v1.15.3 - 2026-12-12

### Description
Turn torrent results into proper list rows.

### Type
Patch.

### Notes
- Removed the lines between torrents.
- Every torrent row shows the hand cursor and is highlighted under the pointer. Clicking a row selects it and starts multi select.
- Rows in the torrent, Torbox, and Downloads lists stay highlighted while the pointer is on their buttons.

## v1.15.2 - 2026-12-12

### Description
Make the torrent filter change smoothly and remember whether it was open.

### Type
Patch.

### Notes
- The Filter button of the torrent table only shows its icon.
- Whether the filters are open is saved, together with the chosen languages.
- The language buttons fade in and out. Rows fade before and after they change, while the header and everything else stay in place.

## v1.15.1 - 2026-12-12

### Description
Simplify the torrent filters and put all controls on one row.

### Type
Patch.

### Notes
- Search, Filter, and Multi select share one row above the torrents.
- The Filter button shows the ENG, ITA, DUB, and DUAL buttons and applies them. Pressing it again hides them and shows all results. The last choice is remembered, also after a restart.
- Removed the MULTI, SUB, 4K, 1080p, and 720p filters.
- The button column of the table is labeled Actions.

## v1.15.0 - 2026-12-12

### Description
Add filters, a remembered sort order, and multi select to the torrent table.

### Type
Minor.

### Notes
- Search field that narrows the results while typing. If nothing matches, the typed words can be searched with the providers.
- Filters for ENG, ITA, DUB, DUAL, MULTI, SUB, 4K, 1080p, and 720p, read from whole words in the release name. All chosen languages must be present; qualities are alternatives.
- The sort column and direction are saved and used for every title, also after a restart. Size starts with the largest.
- Multi select with Ctrl+A and Shift+click, to add several torrents to Torbox or copy their magnet links.
- Clearer sort arrows and Back arrow. Add to Torbox uses the download icon.
- The source column only shows provider icons, one for each provider that has the torrent.

## v1.14.5 - 2026-12-12

### Description
Make the multi select shortcuts work in both directions.

### Type
Patch.

### Notes
- Ctrl+A deselects the visible items when all of them are already selected.
- Shift+click on a selected item deselects the range from the last clicked item.

## v1.14.4 - 2026-12-12

### Description
Add keyboard selection to multi select and restyle the Torbox status.

### Type
Patch.

### Notes
- Multi select: Ctrl+A selects every visible item, and Shift+click selects the range from the last clicked item.
- The multi select controls have no background.
- Status is a colored symbol with plain text, using the Windows system colors for success, activity, and waiting in each theme.

## v1.14.3 - 2026-12-12

### Description
Keep the Torbox list still in multi select and refine its details.

### Type
Patch.

### Notes
- Multi select actions are anchored at the bottom of the window. Rows keep their exact position, and expanded items stay open.
- Download and delete buttons are muted during multi select instead of hidden.
- Status is a rounded label with an icon for ready, downloading, or queued.
- Search fields start with a search icon.
- Expand arrows are as tall as the text.
- The title bar shows the version.
- Opening the app again only brings its own window forward, never a folder with the same name.

## v1.14.2 - 2026-12-12

### Description
Reorder the Torbox columns and make every gap at the end of a row equal.

### Type
Patch.

### Notes
- The size comes after the status, directly above the sizes of the files inside an item.
- Status and size columns are as wide as their widest visible value, so all gaps match the one between the download and delete buttons.

## v1.14.1 - 2026-12-12

### Description
Make row arrows easier to see and even out the spacing at the end of rows.

### Type
Patch.

### Notes
- Expand arrows in Torbox and Downloads are larger and no longer dimmed.
- Size, status, buttons, and row edge in Torbox are all the same distance apart. Status badges share one width.
- File sizes and buttons inside an item line up with those of the item.
- Row buttons in Downloads and the torrent table use the same spacing.

## v1.14.0 - 2026-12-12

### Description
Add Discover filters and icon packs, and fix focus, contrast, and row behavior reported by the user.

### Type
Minor.

### Notes
- Discover: Filter button beside the search bar, by type, genre, and year. It applies to popular titles and to search results. The dark / light button was removed; the choice is in Settings > Theme.
- Settings > Theme: icon pack choice between Tabler filled (new default) and Windows Fluent.
- Torbox: cloud icon in the navigation. Clicking anywhere on an item expands or selects it, with a single background. Files inside an item are closer together. Packs in Downloads work the same way.
- Fixed: the search bars took the focus at startup and could not be left by clicking elsewhere.
- Accent buttons, check marks, and switches use white instead of black on the accent color.
- Clickable controls show the hand cursor.
- windows-reactor 0.100.0 is now built from `vendor/windows-reactor` with a small addition for cursors and focus; see its BOXARR-CHANGES.md.

## v1.13.0 - 2026-12-12

### Description
Rebuild every page on the layouts and workflows of both reference apps, and add the features that were still missing.

### Type
Minor.

### Notes
- Discover: results appear as each catalog answers and are grouped by type; popular sections always fill complete rows; posters have even padding; one-click dark / light switch.
- Title page: separate page with cover, plain-text description, and a torrent table sortable by name, size, or source. Results can be added to Torbox, copied, opened in the default client, or opened on the provider's site.
- Torbox: toolbar with search, refresh, multi select, and an Add magnet dialog with an optional name; several packs can be expanded at once; deletions use dialogs and disappear from the list at once.
- Downloads: compact rows with speed and time left, newest first; retry for failed pack files; cancelled transfers leave the list and delete their partial file.
- Transfers start in the order they were added. Files that are already complete are not downloaded again. A pack with one file is saved directly in the download folder.
- Settings: tabs in Windows settings style, provider cards with status, number steppers, and Clear cache. Switches and lists are saved at once.
- Only one copy runs at a time; magnet links opened later are handed to the running window.
- Added an application icon for the window, executable, and tray. Debug builds no longer open a console.
- Fixed: magnets were always forced into the Torbox queue, even when cached.
- Fixed: the accent color was ignored in the light theme and on focused fields.
- Fixed: SubsPlease was reported as unavailable when it had no match, and EZTV never returned results. EZTV now works for series.
- BitTorrented now requires an account to search, which is shown as its status.

## v1.12.3 - 2026-12-11

### Description
Recover transfers when temporary download links expire.

### Type
Patch.

### Notes
- Request a fresh Torbox link after an HTTP 401 or 403 and resume any partial file.
- Bound repeated link refresh attempts and keep temporary URLs out of error messages.
- Verified a two-file pack end to end using authenticated local mocks and a private test CA on a separate desktop.

## v1.12.2 - 2026-12-11

### Description
Aligned cloud item presentation with the reference and corrected compact layouts.

### Type
Patch.

### Notes
- Present cloud items as individual expandable cards, with a compact layout for narrow windows.
- Wrap bulk-selection actions and AniList filters instead of clipping them horizontally.
- Keep cloud filtering and select-all behavior consistent when the query contains surrounding spaces.
- Verified wide and compact cloud layouts on a separate desktop with a local mock.

## v1.12.1 - 2026-12-11

### Description
Corrected asynchronous page updates and clarified settings navigation.

### Type
Patch.

### Notes
- Keep cloud, AniList, and title-search status messages on their originating pages.
- Ignore stale AniList responses after account changes and preserve an open title detail during refresh.
- Reject stale cloud deletion results after account changes.
- Highlight the selected settings tab and theme mode using native accent styling.
- Verified delayed cloud and AniList updates on a separate desktop with local mock services.

## v1.12.0 - 2026-12-11

### Description
Added configurable application accent colors.

### Type
Minor.

### Notes
- Added the reference application's twelve accent presets and a native custom color picker.
- Apply accent changes to WinUI resources immediately and restore the saved choice on startup.
- Follow the Windows highlight color while high-contrast mode is active.
- Verified preset selection, live resource updates, custom-picker availability, and persistence on a separate Windows desktop; high contrast was simulated.

## v1.11.4 - 2026-12-10

### Description
Improved bulk cloud deletion and stabilized the retry test fixture.

### Type
Patch.

### Notes
- Delete selected cloud items concurrently with a maximum of five workers, matching the reference workflow.
- Attempt each selected item once and report failures in selection order.
- Read complete HTTP request headers on blocking accepted sockets in the local retry test server.
- Verified bulk deletion against a local mock on a separate Windows desktop.

## v1.11.3 - 2026-12-10

### Description
Corrected cloud deletion confirmation behavior.

### Type
Patch.

### Notes
- Added cancel actions to single-item and bulk deletion confirmations.
- Apply the direct-delete preference consistently to bulk deletion.
- Verified cancellation and direct bulk deletion against a local mock on a separate Windows desktop.

## v1.11.2 - 2026-12-10

### Description
Prevent queued downloads from silently using a different Torbox account.

### Type
Patch.

### Notes
- Store an account fingerprint, not the API key, with new queue records.
- Block resume and retry when the current key does not match the saved record.
- Require explicit confirmation for legacy records or a changed key, including key rotation.
- Retain compatibility with queues created before account fingerprints were introduced.

## v1.11.1 - 2026-12-10

### Description
Corrected Torbox API request formats and identifiers.

### Type
Patch.

### Notes
- Submit magnets as multipart form data as required by the Torbox API.
- Use the documented queued and web-download deletion identifiers.
- Report authentication, duplicate, rate-limit, and service errors without exposing credentials.
- Added authenticated local HTTP tests for submission, deletion, download links, and paginated listing.

## v1.11.0 - 2026-12-10

### Description
Added pack-level download progress and controls.

### Type
Minor.

### Notes
- Group pack files under a single transfer card with aggregate progress, pause, resume, cancel, and folder actions.
- Retain expandable per-file controls and preserve pack membership in the persistent queue.
- Avoid duplicating an entire cloud file list in every queued record.
- Wrap download controls to better fit narrower windows; interactive layout remains unverified.

## v1.10.4 - 2026-12-10

### Description
Corrected download control targeting and queue refresh scheduling.

### Type
Patch.

### Notes
- Bind pause, resume, retry, cancel, and open-folder actions to transfer instances instead of row indices.
- Keep restored transfers paused when their destinations conflict with other pending transfers.
- Coalesce queue refresh timers to avoid duplicate periodic updates.

## v1.10.3 - 2026-12-10

### Description
Hardened transfer completion and resumed-range validation.

### Type
Patch.

### Notes
- Validate transfers against the known Torbox file size and reject inconsistent response lengths.
- Check resumed Content-Range bounds and body lengths before finalizing a file.
- Atomically move completed files without replacing existing destinations and honor cancellation before finalization.

## v1.10.2 - 2026-12-10

### Description
Corrected cloud action targeting during refreshes and account changes.

### Type
Patch.

### Notes
- Resolve cloud items and files by type, ID, queue state, and file ID rather than row position.
- Reject stale actions and prepared downloads after a Torbox account change.
- Invalidate deletion confirmations when their selection changes or disappears.

## v1.10.1 - 2026-12-10

### Description
Corrected torrent deduplication and retained provider attribution.

### Type
Patch.

### Notes
- Normalize hexadecimal and base32 BTIH hashes before merging torrent results.
- Accept a valid BTIH when a magnet contains multiple exact-topic parameters.
- Retain additional provider names and fill missing sizes when equivalent results are merged.

## v1.10.0 - 2026-12-10

### Description
Show torrent results as individual providers complete.

### Type
Minor.

### Notes
- Stream merged results and provider health without waiting for slower sources.
- Keep the selected size ordering when later providers finish.
- Bind row actions to their torrent instead of an index that can change during a search.
- Verified incremental results using two local HTTP providers; no desktop interaction was required.

## v1.9.0 - 2026-12-10

### Description
Added folder selection and corrected settings input handling.

### Type
Minor.

### Notes
- Added a native Windows folder browser for the download destination.
- Preserve incomplete numeric input while editing, and validate both intervals on Save.
- Reject empty, relative, or existing-file download destinations.
- The folder dialog was not opened during automated verification.

## v1.8.1 - 2026-12-10

### Description
Corrected cloud synchronization races and isolated cached data by account.

### Type
Patch.

### Notes
- Coalesced concurrent cloud refreshes and discard results made stale by deletions or credential changes.
- Store cloud caches under a SHA-256 fingerprint of the API key; the legacy cache is left untouched.
- Treat malformed cloud lists as errors and preserve cached groups when a refresh fails.
- Remove obsolete multi-selections after cloud items disappear.

## v1.8.0 - 2026-12-10

### Description
Improved download queue recovery and added explicit retry for failed transfers.

### Type
Minor.

### Notes
- Restored pending transfers start paused, as in the Python reference, and use the current API key when resumed.
- Failed transfers remain failed across restarts and can be retried from the Downloads page.
- Paused queued transfers no longer occupy available download slots; control buttons reflect valid states.
- Queue serialization remains compatible with existing records and contains no temporary download links.

## v1.7.1 - 2026-12-10

### Description
Corrected navigation and poster layout when resizing the window.

### Type
Patch.

### Notes
- Expanded navigation now occupies its own inline space instead of covering the active page.
- Poster grid width accounts for the navigation pane and both content margins.
- Removed the inactive navigation back button and duplicate status messages.
- Tested pane expansion, search focus, and poster bounds in an isolated Windows UI session.

## v1.7.0 - 2026-12-10

### Description
Improved AniList library navigation and cloud refresh resilience; reference parity remains in progress.

### Type
Minor.

### Notes
- Added AniList library status labels and filters, chunked loading, and deduplication across custom lists.
- Added paginated Torbox cloud loading and retained cached groups when a service fails.
- Grouped cloud entries into a shared table surface.
- Interactive UI and authenticated account flows still require verification.

## v1.6.1 - 2026-12-10

### Description
Corrected transfer safety and stale torrent search results.

### Type
Patch.

### Notes
- Preserve safe subdirectories in pack downloads and prevent concurrent transfers from using the same destination.
- Reject unexpected partial responses and sanitize Windows reserved filenames.
- Ignore stale torrent results and remove focus debug messages. Interactive focus and reference parity still require verification.

## v1.6.0 - 2026-11-12

### Description
Reference-parity work remains in progress; this is not a completed release.

### Type
Minor.

### Notes
- Added native Windows tray controls and tests for close, minimize, and restore handling.
- Changed queued transfers to request fresh Torbox links when their worker starts and added a completed-download folder action.
- Complete UI, settings, focus behavior, and authenticated end-to-end reference verification are still outstanding.

## v1.5.0 - 2026-11-12

### Description
Reference-parity implementation remains in progress; this is not a completed release.

### Type
Minor.

### Notes
- Added public AniList username lookup, cloud caching, inline expandable cloud items and multi-selection, and transfer speed, ETA, and retry handling.
- Added theme mode selection, provider status, magnet handler registration, preferences data actions, and additional reference-oriented controls.
- Full visual and behavioral parity, including tray behavior, accent configuration, search focus, and authenticated end-to-end validation, remains incomplete.

## v1.4.0 - 2026-11-11

### Description
Reference-parity work in progress; not a completed implementation or release.

### Type
Minor.

### Notes
- Connected persisted provider enablement and custom URLs, and added torrent result link and clipboard actions.
- Added queue-record persistence and automatic restoration, Torbox filtering and magnet entry, configurable cloud synchronization and deletion behavior, and bulk download controls.
- Full reference parity and live-account validation remain incomplete; the search focus issue, tray behavior, appearance settings, provider-health reporting, and complete cloud/download layouts still require work.

## v1.3.0 - 2026-11-11

### Description
Work in progress toward reference-application parity; this is not a completed implementation.

### Type
Minor.

### Notes
- Added HTTP range resume, checks for incomplete resumed downloads, and preservation of partial files on transfer errors.
- Added YTS, BitTorrented, SubsPlease, Nyaa, and FitGirl parsers and search integration, provider icons, and size sorting.
- Reference parity remains incomplete, including persistent queue recovery, provider settings wiring, tray features, full cloud/download layouts, and the remaining search/result interactions.

## v1.2.0 - 2026-11-11

### Description
Improved responsive poster layout and began aligning settings and results presentation with the reference applications.

### Type
Minor.

### Notes
- Added resize-aware poster sizing, a structured torrent results table, grouped settings tabs, and a cloud item table.
- Added a persisted, configurable simultaneous-download limit.
- Reference-app parity remains incomplete: provider management, persistent queue recovery, range resume, tray options, and other settings are not yet implemented.

## v1.1.0 - 2026-11-11

### Description
Rebuilt Discover with live search and popular media sections, and corrected Fluent navigation layout.

### Type
Minor.

### Notes
- Added debounced cross-catalog search and trending anime, series, and movies on the landing page.
- Fixed navigation expansion, placed Settings at the bottom, removed the redundant content backdrop, and standardized poster card dimensions.
- TMDb sections require a configured TMDb API key; anime trending uses AniList.

## v1.0.1 - 2026-11-11

### Description
Reworked the Windows interface using native Fluent navigation, Mica, and responsive page layouts.

### Type
Patch.

### Notes
- Replaced the stacked navigation buttons with native WinUI NavigationView and a Windows Mica backdrop.
- Rebuilt the discovery, details, settings, Torbox, and downloads page presentation using Fluent surfaces and spacing.
- Corrected the poster grid orientation and checked the search layout in a compact window.

## v1.0.0 - 2026-11-11

### Description
Initial Windows desktop application.

### Type
Major (initial application).

### Notes
- Added native WinUI navigation and media discovery through AniList and TMDb.
- Added torrent search, Torbox cloud operations, AniList library access, and local download queue controls.
- Added Windows Credential Manager settings and initial automated tests.
