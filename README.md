<div align="center">

<img src="docs/images/logo.png" width="96" alt="LTF MediaBox logo">

# LTF MediaBox

**Discover anime, series, movies and games, and manage your Torbox cloud and downloads in one native Windows app.**

[![Release](https://img.shields.io/github/v/release/LatinoF/LTF-MediaBox?style=flat-square)](https://github.com/LatinoF/LTF-MediaBox/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue?style=flat-square)](LICENSE)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=flat-square&logo=windows)
![Rust](https://img.shields.io/badge/Rust-WinUI%203-B7410E?style=flat-square&logo=rust)
![AI-assisted](https://img.shields.io/badge/AI-assisted-8A2BE2?style=flat-square)

</div>

> [!NOTE]
> **AI-assisted project.** The code was written largely with AI tools, under the author's direction.

![Discover](docs/images/discover.png)

## Features

- **Discover**: popular and searched anime, series, movies and games, with details and torrent results from several providers.
- **Your lists**: AniList anime and Refract series and movies by status; drag a cover to change it.
- **English dubs**: which anime have one, and how many episodes are out, on their page and under the covers of your list, and the latest finished dubs in Discover.
- **Seasons**: the page of an anime shows its other seasons, movies and specials, with their status in your list.
- **Torbox**: browse, download and delete cloud items, and add magnets, links or torrent files.
- **Downloads**: several connections per file, a priority queue, and transfers that resume after a restart.
- **Fluent design**: light and dark themes, accent colors, icon libraries, fonts, and a tray icon.
- **Your data**: encrypted export and import, and updates from GitHub releases.

![Torbox](docs/images/torbox.png)
![Settings](docs/images/settings.png)

## Install

1. Download `LTF-MediaBox.exe` from the [latest release](https://github.com/LatinoF/LTF-MediaBox/releases/latest). It is a single file, with nothing to install.
2. It needs the [Windows App Runtime](https://learn.microsoft.com/windows/apps/windows-app-sdk/downloads) and the [Visual C++ Redistributable](https://learn.microsoft.com/cpp/windows/latest-supported-vc-redist).
3. Open **Settings > Integrations** and enter your Torbox and TheMovieDB keys. AniList and Refract are optional.

New versions can be installed from **Settings > General**, or automatically.

## Build

```powershell
cargo build --release --target x86_64-pc-windows-msvc
```

This needs Rust with the `x86_64-pc-windows-msvc` target, Visual C++ Build Tools, and the Windows SDK.

## Responsible use

LTF MediaBox does not host or distribute any content. It only shows results from public sources and works with the accounts you connect. It is not meant to help obtain copyrighted material without permission, and it does not encourage doing so. Download only what you have the right to, and follow the laws of your country and the terms of each service.

This project is not affiliated with Torbox, AniList, TheMovieDB, Refract, Steam or any search provider. It uses the TMDB API but is not endorsed or certified by TMDB. English dub information comes from [MAL-Dubs](https://github.com/MAL-Dubs/MAL-Dubs) and [Anime Dub Status](https://animedubstatus.com), and the list of finished dubs from [Kenny_Stryker](https://myanimelist.net/forum/?topicid=1692966) on MyAnimeList.

## License

[MIT](LICENSE). Bundled fonts and icons keep their own licenses, listed in [`assets/licenses`](assets/licenses). The vendored `windows-reactor` crate is under MIT or Apache 2.0.
