# LTF MediaBox

Windows desktop media discovery and Torbox manager, built in Rust with native WinUI 3 controls.

## Build and run

Install Rust's `x86_64-pc-windows-msvc` target, Visual C++ Build Tools, the Windows SDK, and the Windows App Runtime required by Windows Reactor. Then run:

```powershell
cargo build --release --target x86_64-pc-windows-msvc
```

The executable is `target/x86_64-pc-windows-msvc/release/LTF-MediaBox.exe`.

## Initial setup

Open **Settings**:

- **Integrations**: enter your Torbox API key and a TheMovieDB API key, which is needed for series and movies. For AniList, a username is enough for a public list; **Instructions** explains how to get a token for a private one. **Test** checks each connection.
- **Downloads**: choose the destination folder and how many files download at the same time.

Select **Save** after typing values. Switches and lists are saved at once. Settings are stored in `%APPDATA%\LTF\LTF MediaBox\settings.json`, keys and tokens in `credentials.dat` beside it, encrypted for the current Windows user.

## Pages

- **Discover**: popular and searched anime, series, movies, and games. **Explore** shows the full list of one kind. Select a cover to see its details and torrents.
- **Torbox**: your cloud items. Download or delete single files, packs, or a selection, and add magnets, torrent files, or links of supported sites.
- **My**: your AniList anime by status. Drag a cover onto a status to change it.
- **Shows** and **Movies**: your Refract series and movies by status, in the same way. A personal key with library access is needed.
- **Downloads**: local transfers, with several connections per file and the fastest Torbox server. Drag a transfer to change its priority. Unfinished transfers are kept when the app closes and return paused.

The chosen font is copied to a `fonts` folder beside the program, the only place WinUI loads fonts from.

Icons: Font Awesome Free, Tabler Icons, Lucide, Material Icons, and Fluent UI System Icons. Fonts: SIL Open Font License. All licenses are in `assets/licenses`. Game data comes from the Steam store.

This product uses the TMDB API but is not endorsed or certified by TMDB.
