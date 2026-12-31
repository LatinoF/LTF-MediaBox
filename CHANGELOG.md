# Changelog

## v1.33.1 - 2026-12-31
- **Type:** patch
- **Description:** Fixed missing torrents in anime searches, such as releases listed only under the Japanese name.
- **Notes:** All the names of an anime are searched even when AniList does not answer, and many more results of Nyaa and AnimeTosho are loaded instead of only the first ones.

## v1.33.0 - 2026-12-30
- **Type:** minor
- **Description:** The page of an anime shows its other seasons, movies and specials, with their year, episodes, English dub and status in your list.
- **Notes:** Long series show the seasons around the open one, and Show all shows the rest. Anime that are not out yet no longer say "No dub".

## v1.32.0 - 2026-12-27
- **Type:** minor
- **Description:** New Recently dubbed anime section in Discover, with the anime whose English dub was finished lately, the latest first.
- **Notes:** Explore opens the full list, and the genre and year filters work there too. The list comes from Kenny_Stryker on MyAnimeList.

## v1.31.2 - 2026-12-27
- **Type:** patch
- **Description:** Dubs of ongoing series without a known total, such as One Piece, also show their bar, compared with the episodes out in Japan so far.
- **Notes:** The day of new dub episodes is no longer cut off on the page of an anime.

## v1.31.1 - 2026-12-27
- **Type:** patch
- **Description:** Finished English dubs also show a full bar, and the covers in My AniList no longer show the list status and the year.

## v1.31.0 - 2026-12-27
- **Type:** minor
- **Description:** English dub information for anime, below the description on their page and under the covers in My AniList.
- **Notes:** Shows whether there is a dub, the episodes out so far with a progress bar, and the start date of announced dubs. The information comes from MAL-Dubs and Anime Dub Status.

## v1.30.5 - 2026-12-27
- **Type:** patch
- **Description:** Torrents found on several sites show their most complete name, and the filters check all of their names.
- **Notes:** Filters such as Dual Audio no longer hide releases whose shown name left it out. Anime releases with shorter names, such as "Magi BDrip 720p", are found again.

## v1.30.4 - 2026-12-27
- **Type:** patch
- **Description:** Anime searches no longer show unrelated torrents, Torbox items show a readable name instead of a code, and status messages go away after a few seconds.
- **Notes:** Releases are compared with all the names of the anime on AniList. A search also no longer fails completely when one provider's answer contains certain special characters.

## v1.30.3 - 2026-12-24
- **Type:** patch
- **Description:** The app no longer opens behind other windows.
- **Notes:** This applies after an update you install yourself, after importing user data, and when you open the app again while it is already running.

## v1.30.2 - 2026-12-24
- **Type:** patch
- **Description:** The app opens in front after an update you install yourself, and the retry message goes away when the downloads finish.
- **Notes:** This also applies after importing user data, and with "Start minimized" on. Automatic updates still follow that setting.

## v1.30.1 - 2026-12-24
- **Type:** patch
- **Description:** Downloads with very long names no longer fail at the end with "Cannot finalize downloaded file".
- **Notes:** Files that failed this way are kept: Retry completes them without downloading them again.

## v1.30.0 - 2026-12-20
- **Type:** minor
- **Description:** Anime torrent results show which releases SeaDex lists as the best or an alternative.
- **Notes:** These results come first, with the SeaDex logo among the providers: hovering it describes the release and clicking it opens the anime's page on SeaDex.

## v1.29.4 - 2026-12-20
- **Type:** patch
- **Description:** Torrent names that a site shortens never cause a result to be hidden or dropped.
- **Notes:** When a shortened name can't be completed, the language filters and the torrent search keep it, and it is no longer discarded as unrelated to the title.

## v1.29.3 - 2026-12-20
- **Type:** patch
- **Description:** Torrent names that a site shortens are shown in full, so filters such as DUAL no longer miss them.
- **Notes:** The whole name comes from another provider with the same torrent, or from the name inside the magnet link.

## v1.29.2 - 2026-12-20
- **Type:** patch
- **Description:** Opening a magnet link no longer brings the app forward, and anime torrent searches find more releases.
- **Notes:** Several magnets can be opened from the browser one after another while the app stays in the background and on its current page. Nyaa and AnimeTosho are also searched with the season as release groups write it (for example S03) and the anime's other names from AniList.

## v1.29.1 - 2026-12-17
- **Type:** patch
- **Description:** The executable is now named LTF-MediaBox.exe, including in GitHub releases.
- **Notes:** Existing installs named ltf-mediabox.exe switch to the new name automatically on the next start.

## v1.29.0 - 2026-12-17
- **Type:** minor
- **Description:** The app can update itself from GitHub releases. In Settings > General, you can have it check for a new version at start, install updates automatically, or check and install only when you ask.
- **Notes:** An update is installed only if its SHA-256 matches the one published with the release. Automatic installs wait until no downloads are running, then the app restarts on the new version.

## v1.28.0 - 2026-12-17
- **Type:** minor
- **Description:** LTF Boxarr has been renamed to LTF MediaBox. The new name applies to the app, its executable, data folders, startup entry and exports (.ltfmediabox).
- **Notes:** On first start, your data is moved from the LTF Boxarr folders and the copy is checked. If LTF Boxarr is still open, the move waits until it closes. The old startup entry and magnet link association are carried over, and LTF Boxarr exports can still be imported.

## v1.27.2 - 2026-12-17
- **Type:** patch
- **Description:** The add-to-Torbox field now accepts several magnets and links at once, one per line. The name field has been removed.
- **Notes:** Each line is checked, and the first invalid line is shown. The password applies to web links.

## v1.27.1 - 2026-12-17
- **Type:** patch
- **Description:** The add-to-Torbox dialog is now a single form with a drop zone for torrent files, one field for magnets and links, a password and an optional name. User data exports no longer include the download queue.
- **Notes:** Importing an older export keeps the current PC's download queue. The password is disabled for magnets, and the magnets and links field is hidden while torrent files are selected.

## v1.27.0 - 2026-12-17
- **Type:** minor
- **Description:** New Export user data option in Settings > Data. It saves your settings, API keys and tokens, download queue and cached lists to one password-protected encrypted file. Import user data restores the file and restarts the app.
- **Notes:** The file is encrypted with AES-256-GCM using a key derived from your password (PBKDF2-SHA256, 600,000 rounds). It can be opened on any PC with the password and can't be opened without it.

## v1.26.1 - 2026-12-16
- **Type:** patch
- **Description:** Settings now save automatically, so the Save button is gone. Typed values are checked and saved shortly after you stop typing.
- **Notes:** An invalid value is reported and isn't saved until you fix it. Lists, Torbox and the provider check reload only when a setting they depend on changes.

## v1.26.0 - 2026-12-16
- **Type:** minor
- **Description:** New Resume on launch setting in Settings > Downloads. When it's on, paused downloads resume automatically when the app starts.
- **Notes:** It's off by default. When on, it acts like Resume all 1.5 seconds after the app starts.

## v1.25.2 - 2026-12-16
- **Type:** patch
- **Description:** After a restart, queued downloads show the progress they already had instead of 0% until they start.
- **Notes:** Progress is read from each partial file, and the file is not changed.

## v1.25.1 - 2026-12-16
- **Type:** patch
- **Description:** Starting a download no longer switches to the Downloads page. The current page stays open and shows how many files were added.

## v1.25.0 - 2026-12-15
- **Type:** minor
- **Description:** The window reopens where it was and fades out when closed. Search results can be limited to Torbox-cached ones and can hide excluded words. The Torbox page shows what the app is downloading.
- **Notes:** Set excluded words in Settings, Search, separated by commas or semicolons. The torrent page button is removed because the provider logos now open the pages. A thirteenth tray icon matches the accent row, and covers on pages you open again load from memory.

## v1.24.2 - 2026-12-15
- **Type:** patch
- **Description:** Every provider logo on a result opens that provider's page, merged results keep each provider's page, and Torrentio and Il Corsaro Viola show only Italian and English releases.
- **Notes:** Before, a merged result kept only the page of the provider that answered first, which was often none. Knaben results now open directly on The Pirate Bay or Nyaa, and SubsPlease results open on their show's page.

## v1.24.1 - 2026-12-15
- **Type:** patch
- **Description:** Torrentio and Il Corsaro Viola no longer show Russian releases, and Il Corsaro Viola has its own icon.
- **Notes:** A release is hidden when its name is in Cyrillic or it comes from RuTracker, Rutor, NNM-Club or Kinozal.

## v1.24.0 - 2026-12-15
- **Type:** minor
- **Description:** Torrentio and Il Corsaro Viola find movies, plus season packs of series and anime, by IMDb or Kitsu ID.
- **Notes:** Torrentio gives only the size of one episode, so its packs show an estimate (≈ episode × episodes) until another source or Torbox gives the real size. Il Corsaro Viola is searched at most six times a minute because it blocks more frequent searches.

## v1.23.0 - 2026-12-15
- **Type:** minor
- **Description:** Added seven torrent providers: TorrentGalaxy, BitSearch, Knaben, Torrents-CSV, BTDigg, TorrentDownloads and LimeTorrents.
- **Notes:** All are on by default. You can turn each one off or give it another address in Settings, Search.

## v1.22.4 - 2026-12-15
- **Type:** patch
- **Description:** Fixed the window freezing after a dropdown closed. Dropdowns now close completely every time.
- **Notes:** Since 1.22.2, a dropdown closed for the second time never finished closing and stopped responding to clicks.

## v1.22.3 - 2026-12-15
- **Type:** patch
- **Description:** Dropdowns with nothing selected, such as Add to, open below their box again instead of on top of it.

## v1.22.2 - 2026-12-15
- **Type:** patch
- **Description:** All dropdowns now open below their box with the Fluent menu slide animation.
- **Notes:** The box keeps showing the selected entry while the list is open.

## v1.22.1 - 2026-12-15
- **Type:** patch
- **Description:** Clicking the status box while its list is open now always closes the list.

## v1.22.0 - 2026-12-15
- **Type:** minor
- **Description:** You can now remove a title from your AniList or Refract list using the status list.
- **Notes:** The app asks before removing a title, because AniList and Refract also delete its progress, rating, and review. Each status in the list now has an icon, and clicking the box again closes the list.

## v1.21.3 - 2026-12-15
- **Type:** patch
- **Description:** The Add to list has its previous look again and opens below the box.

## v1.21.2 - 2026-12-15
- **Type:** patch
- **Description:** The Filter button on Discover now sits as close to the search field as buttons on other pages, and the Add to list opens downward.

## v1.21.1 - 2026-12-15
- **Type:** patch
- **Description:** The refresh buttons next to the status bars on the AniList, Shows, and Movies pages now have the same spacing as buttons on other pages.

## v1.21.0 - 2026-12-15
- **Type:** minor
- **Description:** A green or red dot next to each torrent shows whether Torbox already has it cached.
- **Notes:** The check uses one read-only request per search and doesn't count toward the hourly limit for adding. Turn it on or off in Settings > Search > Torbox availability.

## v1.20.2 - 2026-12-15
- **Type:** patch
- **Description:** Watching now comes first on every list, and Refract statuses use the AniList names.
- **Notes:** Planned is now Planning, In progress is now Watching, and On hold is now Paused. Pages open on Watching.

## v1.20.1 - 2026-12-15
- **Type:** patch
- **Description:** Refract now has separate Shows and Movies pages, and statuses use the same order and symbols as AniList.
- **Notes:** Covers load faster: images are smaller, visible covers load first, and the Refract list is loaded when the app starts.

## v1.20.0 - 2026-12-15
- **Type:** minor
- **Description:** Added Refract integration for series and movies: a My Refract page grouped by status, drag and drop to change a status, and an Add to button on series and movie pages.
- **Notes:** Opening the Search settings now checks torrent sources and shows their response times. Test in Integrations no longer moves focus to a field, and Windows now shows the new icon for the window and shortcuts.

## v1.19.1 - 2026-12-15
- **Type:** patch
- **Description:** Deleted Torbox items now disappear from the list right away, multiple deletions run ten at a time, and the app has a new icon.
- **Notes:** An item reappears only if Torbox refuses to delete it. The tray icon has not changed.

## v1.19.0 - 2026-12-15
- **Type:** minor
- **Description:** Faster downloads using multiple connections and the fastest Torbox server, drag-and-drop download priorities, and support for adding magnets, torrent files, and links.
- **Notes:** Added Start with Windows, Start minimized, a choice of tray icons, Font Awesome 7 icons, a search field on the Downloads page, and a refresh button for torrents. Multi-select now extends to the last item selected, and My now comes before Torbox in the menu.

## v1.18.3 - 2026-12-14
- **Type:** patch
- **Description:** Dragging in the color picker is now smooth.

## v1.18.2 - 2026-12-14
- **Type:** patch
- **Description:** The color picker follows the pointer without skipping, and dialogs now close when you click outside them.
- **Notes:** The AniList refresh button now matches the height and border of the tab bar next to it.

## v1.18.1 - 2026-12-14
- **Type:** patch
- **Description:** Memory use no longer grows while browsing covers and is released when the window is minimized or sent to the tray.
- **Notes:** Integrations now has setup instructions for TheMovieDB and Torbox instead of notes. The AniList refresh button now has the same hover effect as other buttons.

## v1.18.0 - 2026-12-14
- **Type:** minor
- **Description:** Add anime to AniList or change their status from the title page, and test the connection of each integration.
- **Notes:** Each kind of title now searches only suitable providers, so games no longer show anime results. Fonts are previewed in their own typeface, settings tabs have equal widths and a new order, and all text buttons, including those in dialogs, have icons.

## v1.17.0 - 2026-12-14
- **Type:** minor
- **Description:** Added popular games, Explore pages, font selection, two more icon libraries, and reorganized settings.
- **Notes:** Settings and encrypted keys now live in the AppData folder and are moved there automatically on first start. Explore loads more titles while scrolling, the mouse back button now works, and BitTorrented and the About tab were removed.

## v1.16.0 - 2026-12-14
- **Type:** minor
- **Description:** Drag an anime onto a status in My to change it on AniList, and every page now stays as you left it.
- **Notes:** My uses the same joined tab bar as Settings, adds Completed and Dropped tabs, and keeps the bar visible while scrolling. Open titles, their torrent lists, and scroll positions are kept when switching pages.

## v1.15.6 - 2026-12-14
- **Type:** patch
- **Description:** Settings tabs are now one joined bar with icons.
- **Notes:** In narrow windows the bar shows only names, then only icons. Fixed the Light and Dark button icons keeping the wrong color after switching mode.

## v1.15.5 - 2026-12-14
- **Type:** patch
- **Description:** The Torbox list now updates by itself within a few seconds while its page is open.
- **Notes:** A light check every 2 seconds loads the full list only when something changed, and pauses when the window is minimized or another page is open. This replaces the slower idle refresh from v1.15.4.

## v1.15.4 - 2026-12-14
- **Type:** patch
- **Description:** Faster Torbox list refresh with fewer requests.
- **Notes:** The list and queues now load together. Automatic refreshes happen less often while nothing is downloading.

## v1.15.3 - 2026-12-12
- **Type:** patch
- **Description:** Torrent results now look and behave like proper list rows.
- **Notes:** Removed the lines between torrents. Rows show a hand cursor and highlight on hover, clicking a row selects it and starts multi-select, and rows in the torrent, Torbox, and Downloads lists stay highlighted while the pointer is on their buttons.

## v1.15.2 - 2026-12-12
- **Type:** patch
- **Description:** The torrent filter now changes smoothly and remembers whether it was open.
- **Notes:** The Filter button shows only its icon, and the open state is saved along with the chosen languages. Language buttons and changing rows fade in and out while the rest of the table stays in place.

## v1.15.1 - 2026-12-12
- **Type:** patch
- **Description:** Simpler torrent filters, with Search, Filter, and Multi select on one row above the torrents.
- **Notes:** The Filter button shows or hides the ENG, ITA, DUB, and DUAL filters. Hiding them shows all results, and the choice is remembered after a restart. The MULTI, SUB, 4K, 1080p, and 720p filters were removed, and the button column is now labeled Actions.

## v1.15.0 - 2026-12-12
- **Type:** minor
- **Description:** The torrent table has a search field, language and quality filters, a remembered sort order, and multi select.
- **Notes:** The sort column and direction are kept for every title, also after a restart. Multi select (Ctrl+A, Shift+click) adds several torrents to Torbox or copies their magnet links. The source column shows one icon for each provider that has the torrent.

## v1.14.5 - 2026-12-12
- **Type:** patch
- **Description:** The multi select shortcuts now also deselect.
- **Notes:** Ctrl+A deselects the visible items when all are selected. Shift+click on a selected item deselects the range from the last clicked item.

## v1.14.4 - 2026-12-12
- **Type:** patch
- **Description:** Added keyboard selection to multi select and restyled the Torbox status.
- **Notes:** Ctrl+A selects all visible items, and Shift+click selects a range. Status is now a colored symbol with plain text, using the Windows system colors of each theme.

## v1.14.3 - 2026-12-12
- **Type:** patch
- **Description:** The Torbox list no longer shifts when you use multi select.
- **Notes:** Multi select actions stay at the bottom of the window, rows keep their position, and expanded items stay open. The title bar shows the version, and opening the app again only brings its own window forward, never a folder with the same name.

## v1.14.2 - 2026-12-12
- **Type:** patch
- **Description:** Reordered the Torbox columns and made all gaps at the end of a row equal.
- **Notes:** The size comes after the status, directly above the file sizes inside an item.

## v1.14.1 - 2026-12-12
- **Type:** patch
- **Description:** Row arrows are easier to see, and the spacing at the end of rows is even.
- **Notes:** Expand arrows in Torbox and Downloads are larger and no longer dimmed. File sizes and buttons inside an item line up with those of the item.

## v1.14.0 - 2026-12-12
- **Type:** minor
- **Description:** Added Discover filters and icon packs, and fixed problems with focus, contrast, and row behavior.
- **Notes:** Discover has a Filter button for type, genre, and year, and Settings > Theme now has an icon pack choice (Tabler filled or Windows Fluent). Fixed: the search bars took focus at startup and kept it. Accent controls now use white instead of black.

## v1.13.0 - 2026-12-12
- **Type:** minor
- **Description:** Redesigned every page and added new features to Discover, the title page, Torbox, Downloads, and Settings.
- **Notes:** Adds a separate title page with a sortable torrent table, a Torbox Add magnet dialog, download retry, tabbed Settings, a single running window, and an app icon. Fixes cached magnets being forced into the Torbox queue, the accent color in the light theme, and SubsPlease and EZTV results.

## v1.12.3 - 2026-12-11
- **Type:** patch
- **Description:** Downloads now recover when temporary Torbox download links expire.
- **Notes:** The app requests a fresh link and resumes the partial file. Temporary download URLs no longer appear in error messages.

## v1.12.2 - 2026-12-11
- **Type:** patch
- **Description:** Cloud items now show as individual expandable cards, with a compact layout for narrow windows.
- **Notes:** Bulk-selection actions and AniList filters now wrap instead of being cut off. Cloud filtering and select-all now work correctly when the search has leading or trailing spaces.

## v1.12.1 - 2026-12-11
- **Type:** patch
- **Description:** Fixed status messages and results showing up on the wrong page or after an account change.
- **Notes:** An open title detail now stays open during refresh. The selected settings tab and theme mode are now highlighted with the accent color.

## v1.12.0 - 2026-12-11
- **Type:** minor
- **Description:** Added configurable accent colors, with twelve presets and a custom color picker.
- **Notes:** Accent changes apply immediately and are kept after restart. The Windows highlight color is used when high-contrast mode is on.

## v1.11.4 - 2026-12-10
- **Type:** patch
- **Description:** Bulk deletion of cloud items is faster because up to five items are deleted at the same time.
- **Notes:** Each selected item is tried once, and failures are listed in the order you selected them.

## v1.11.3 - 2026-12-10
- **Type:** patch
- **Description:** Single and bulk cloud deletion confirmations now have a Cancel button.
- **Notes:** The direct-delete setting now applies to bulk deletion as well.

## v1.11.2 - 2026-12-10
- **Type:** patch
- **Description:** Queued downloads no longer switch silently to a different Torbox account.
- **Notes:** Resume and retry are blocked when the API key changes, unless you confirm. Older queues still work, but they also ask for confirmation.

## v1.11.1 - 2026-12-10
- **Type:** patch
- **Description:** Fixed Torbox requests for adding magnets and deleting queued and web-download items.
- **Notes:** Torbox errors for authentication, duplicates, rate limits, and service problems are now reported clearly, and your credentials are never shown.

## v1.11.0 - 2026-12-10
- **Type:** minor
- **Description:** Added pack-level download progress and controls.
- **Notes:** Files from a pack are grouped on one transfer card with combined progress and pause, resume, cancel, and open-folder actions. You can still expand the card to control each file. The saved queue keeps pack grouping, and download controls wrap to fit narrower windows.

## v1.10.4 - 2026-12-10
- **Type:** patch
- **Description:** Pause, resume, retry, cancel, and open-folder now always act on the correct download.
- **Notes:** Restored downloads stay paused if their destination conflicts with another pending download. Fixed the download queue refreshing more often than its set interval.

## v1.10.3 - 2026-12-10
- **Type:** patch
- **Description:** Downloads are now checked more strictly before they are marked complete.
- **Notes:** Downloads are rejected if their size doesn't match the Torbox file size or if a resumed download returns invalid data. Finished files no longer overwrite existing files at the destination, and a cancel just before completion is now respected.

## v1.10.2 - 2026-12-10
- **Type:** patch
- **Description:** Cloud actions now target the correct item while the list refreshes and after you switch Torbox accounts.
- **Notes:** Old actions and prepared downloads are rejected after you switch Torbox accounts. A delete confirmation is cancelled if the selection changes or the items disappear.

## v1.10.1 - 2026-12-10
- **Type:** patch
- **Description:** Fixed duplicate torrent results not being merged correctly.
- **Notes:** The same torrent is now recognized when its hash is written in different formats or when a magnet link contains more than one hash. Merged results keep all provider names and fill in missing sizes.

## v1.10.0 - 2026-12-10
- **Type:** minor
- **Description:** Torrent results now appear as each provider finishes.
- **Notes:** Results and provider status update without waiting for slower sources, and your chosen size sorting is kept as more results arrive. Actions on a result now apply to the correct torrent while a search is still running.

## v1.9.0 - 2026-12-10
- **Type:** minor
- **Description:** Added a Windows folder browser for choosing the download destination and fixed number entry in settings.
- **Notes:** Numbers you are still typing are no longer reset, and both interval settings are checked when you save. Empty or relative paths, and paths to an existing file, are no longer accepted as download destinations.

## v1.8.1 - 2026-12-10
- **Type:** patch
- **Description:** Fixed cloud sync race conditions, and cached cloud data is now stored separately for each account.
- **Notes:** Refreshes that run at the same time are merged, and results made outdated by deletions or API key changes are discarded. Invalid cloud lists are treated as errors, cached groups are kept when a refresh fails, and selections are cleared for cloud items that no longer exist.

## v1.8.0 - 2026-12-10
- **Type:** minor
- **Description:** Improved download queue recovery and added a retry option for failed transfers.
- **Notes:** Restored pending transfers start paused and use the current API key when resumed. Failed transfers stay failed after a restart and can be retried from the Downloads page. Paused queued transfers no longer take up download slots, and control buttons only show valid actions.

## v1.7.1 - 2026-12-10
- **Type:** patch
- **Description:** Fixed navigation and poster layout when resizing the window.
- **Notes:** The expanded navigation pane now takes its own space instead of covering the page, and the poster grid fits the available width. Removed the inactive back button and duplicate status messages.

## v1.7.0 - 2026-12-10
- **Type:** minor
- **Description:** Improved AniList library navigation and made cloud refresh more reliable.
- **Notes:** Added AniList status labels and filters, loading in batches, and removal of duplicates across custom lists. Torbox cloud items now load page by page, cached groups are kept when a service fails, and cloud entries are shown together in one table.

## v1.6.1 - 2026-12-10
- **Type:** patch
- **Description:** Made file transfers safer and fixed outdated torrent search results.
- **Notes:** Pack downloads keep their safe subfolders, transfers can no longer write to the same destination at once, unexpected partial responses are rejected, and Windows reserved filenames are sanitized. Outdated torrent results are now ignored.

## v1.6.0 - 2026-11-12
- **Type:** minor
- **Description:** Added Windows system tray controls for close, minimize, and restore.
- **Notes:** Queued transfers request fresh Torbox links when they start, and completed downloads have an option to open their folder.

## v1.5.0 - 2026-11-12
- **Type:** minor
- **Description:** Added AniList lookup by public username, cloud caching, and more detailed transfer progress.
- **Notes:** Cloud items can be expanded in place and selected in groups, and transfers show speed and ETA and can retry. Added theme mode selection, provider status, magnet link handler registration, and data actions in Preferences.

## v1.4.0 - 2026-11-11
- **Type:** minor
- **Description:** Added saved provider settings, torrent link actions, and restoration of the download queue.
- **Notes:** Provider on/off settings and custom URLs are saved, torrent results can be opened or copied, and the download queue is saved and restored automatically. Added Torbox filtering, magnet link entry, configurable cloud sync and deletion behavior, and bulk download controls.

## v1.3.0 - 2026-11-11
- **Type:** minor
- **Description:** Added resumable downloads and new torrent search providers: YTS, BitTorrented, SubsPlease, Nyaa and FitGirl.
- **Notes:** Interrupted downloads now resume where they stopped, incomplete resumes are detected, and partial files are kept when a transfer fails. Search results now show provider icons and can be sorted by size.

## v1.2.0 - 2026-11-11
- **Type:** minor
- **Description:** Poster sizes now adjust to the window size, and the settings and search results screens have been reorganized.
- **Notes:** Torrent results and Torbox cloud items now appear in tables, and settings are grouped into tabs. Added a setting for the maximum number of simultaneous downloads, which is saved between sessions.

## v1.1.0 - 2026-11-11
- **Type:** minor
- **Description:** Rebuilt Discover with live search across all catalogs and trending anime, series and movies on the home page.
- **Notes:** Trending anime comes from AniList, and trending series and movies come from TheMovieDB, which requires a TheMovieDB API key. Fixed navigation menu expansion, moved Settings to the bottom, removed an unnecessary background layer and made all poster cards the same size.

## v1.0.1 - 2026-11-11
- **Type:** patch
- **Description:** Redesigned the interface with native Windows navigation, the Mica background and layouts that adapt to the window size.
- **Notes:** Updated the look and spacing of the Discover, Details, Settings, Torbox and Downloads pages. Fixed the direction of the poster grid.

## v1.0.0 - 2026-11-11
- **Type:** major
- **Description:** First release of the Windows desktop app.
- **Notes:** Discover media through AniList and TheMovieDB, search for torrents, manage Torbox cloud items, access your AniList library and control a local download queue. Credentials are stored in Windows Credential Manager.
