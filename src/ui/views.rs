//! Page layouts. State changes live in the parent module.

use super::icons::{self, Icon};
use super::picker::{ColorPicker, PickerInput};
use super::widgets::*;
use super::*;
use ltf_mediabox::dubs::{Dub, Dubs};
use ltf_mediabox::seasons::Season;
use ltf_mediabox::{catalog, layout, torrents::SortColumn};

/// Name, symbol, and text width of the tabs in Settings.
const SETTINGS_TABS: [(&str, Icon, f64); 6] = [
    ("General", Icon::Tune, 48.0),
    ("Search", Icon::Search, 42.0),
    ("Downloads", Icon::Download, 70.0),
    ("Integrations", Icon::Puzzle, 75.0),
    ("Customization", Icon::Palette, 89.0),
    ("Data", Icon::Database, 29.0),
];
/// AniList status, symbol, and text width of the tabs in My.
const LIBRARY_TABS: [(&str, Icon, f64); 7] = [
    ("CURRENT", Icon::Play, 59.0),
    ("PLANNING", Icon::Waiting, 55.0),
    ("PAUSED", Icon::Pause, 46.0),
    ("REPEATING", Icon::Refresh, 75.0),
    ("COMPLETED", Icon::Ready, 69.0),
    ("DROPPED", Icon::Cancel, 56.0),
    (ALL_TITLES, Icon::List, 17.0),
];
pub(super) const ALL_TITLES: &str = "ALL";
/// Refract status, symbol, and text width of the tabs on the Shows page, in
/// the order of `LIBRARY_TABS`. Movies have only some of them.
const REFRACT_TABS: [(&str, Icon, f64); 7] = [
    ("in_progress", Icon::Play, 59.0),
    ("planned", Icon::Waiting, 55.0),
    ("on_hold", Icon::Pause, 46.0),
    ("up_to_date", Icon::Loading, 66.0),
    ("completed", Icon::Ready, 69.0),
    ("dropped", Icon::Cancel, 56.0),
    (ALL_TITLES, Icon::List, 17.0),
];
/// Catalog kind and the name of its list of popular titles.
pub(super) const POPULAR: [(&str, &str); 5] = [
    ("Anime", "Popular anime"),
    (discover::DUBBED, "Recently dubbed anime"),
    ("Series", "Popular series"),
    ("Movie", "Popular movies"),
    ("Game", "Popular games"),
];
/// Border of the button that fills a row; its content starts inside it.
const ROW_BORDER: f64 = 1.0;
/// Space kept free at the end of a row for its buttons.
const CLOUD_ACTIONS: f64 = ICON_BUTTON * 2.0;
const TRANSFER_ACTIONS: f64 = ICON_BUTTON * 3.0;
/// Height of the colors and icons to choose from in Settings.
const SWATCH: f64 = 40.0;
/// Room for the mark before a torrent name and its distance to the name.
const CACHED_MARK: f64 = 18.0;
const POSTER_GAP: f64 = 12.0;
/// More than the height of everything above a long grid of covers.
const GRID_TOP: f64 = 400.0;
const POSTER_PADDING: f64 = 8.0;
/// Duration of one fade when the torrent filters change.
pub(super) const FADE: std::time::Duration = std::time::Duration::from_millis(140);
const SEARCH_DELAYS: [u64; 4] = [200, 350, 500, 750];

fn cloud_size(item: &CloudItem) -> String {
    torrents::format_size(item.files.iter().map(|file| file.size).sum())
}

struct CloudStatus {
    icon: Icon,
    name: String,
    tone: Tone,
    /// Width of symbol and text.
    width: f64,
}

/// State of an item on Torbox.
fn torbox_status(item: &CloudItem) -> CloudStatus {
    let (icon, name, tone, width) = if item.queued {
        (Icon::Waiting, "Queued", Tone::Neutral, 66.0)
    } else if item.ready {
        (Icon::Ready, "Ready", Tone::Success, 56.0)
    } else {
        (Icon::Loading, "Downloading", Tone::Attention, 100.0)
    };
    CloudStatus {
        icon,
        name: name.into(),
        tone,
        width: layout::text_width(width),
    }
}

/// Widths of the status and size columns, as wide as the widest value shown.
#[derive(Clone, Copy)]
struct CloudColumns {
    status: f64,
    size: f64,
}

impl CloudColumns {
    fn fit(items: &[&CloudItem], status: impl Fn(&CloudItem) -> CloudStatus) -> Self {
        Self {
            status: items
                .iter()
                .map(|item| status(item).width)
                .fold(0.0, f64::max),
            size: items
                .iter()
                .map(|item| layout::size_text_width(&cloud_size(item)))
                .fold(0.0, f64::max),
        }
    }
}

fn file_count(count: usize) -> String {
    format!("{count} file{}", if count == 1 { "" } else { "s" })
}

fn back_button(ctx: &Ctx) -> View {
    command(ctx, Icon::Back, "Back", None, true, Message::Back)
}

fn poster_image(title: &Title, width: f64, height: f64) -> View {
    let frame = Border::new()
        .corner_radius(6.0)
        .width(width)
        .height(height)
        .background(ThemeBrush::CardBackground);
    match &title.poster {
        // Loaded by the framework while it is near the visible part of the
        // page, see vendor/windows-reactor. Another address needs a new image.
        Some(url) => frame.content(
            Grid::new().keyed_children([KeyedView::new(
                url.clone(),
                Image::new()
                    .automation_id(format!("cover-{url}"))
                    .width(width)
                    .height(height)
                    .stretch(Stretch::UniformToFill),
            )]),
        ),
        None => {
            frame.content(middle_dim("No poster").horizontal_alignment(HorizontalAlignment::Center))
        }
    }
}

/// Height that the English dub, a line of text and its bar, needs under a
/// cover beyond the line of details it replaces.
const DUB_HEIGHT: f64 = 10.0;

/// English dub under a cover, with a bar for the part that is out.
fn dub_line(dub: Option<&Dub>) -> View {
    let mut items: Vec<View> = vec![
        middle_dim(dub.map(Dub::short).unwrap_or_default())
            .font_size(12.0)
            .max_lines(1)
            .into(),
    ];
    if let Some(percent) = dub.and_then(Dub::percent) {
        items.push(dub_bar(percent));
    }
    stack_spaced(5.0, items)
}

fn dub_bar(percent: f64) -> View {
    ProgressBar::new()
        .minimum(0.0)
        .maximum(100.0)
        .value(percent)
        .into()
}

/// Grid of covers. With a visible part, given as scroll position and height of
/// the page, only the rows around it exist and the others are empty space.
/// With `dubs`, each cover shows the English dub instead of its details.
fn poster_grid(
    ctx: &Ctx,
    titles: &[Title],
    width: f64,
    visible: Option<(f64, f64)>,
    dubs: Option<&Dubs>,
) -> View {
    // The last column needs no gap, so the grid ends exactly at the margin.
    let layout = layout::poster_layout(width + POSTER_GAP);
    let card_width = (layout.cell_width - POSTER_GAP).max(100.0);
    let poster_width = (card_width - POSTER_PADDING * 2.0).max(84.0);
    let poster_height = poster_width * 1.46;
    let card_height = poster_height + 88.0 + if dubs.is_some() { DUB_HEIGHT } else { 0.0 };
    let row_height = card_height + POSTER_GAP;
    let rows = titles.len().div_ceil(layout.columns);
    let near = visible.map_or(0..rows, |(offset, height)| {
        layout::rows_near(offset, height, GRID_TOP, row_height, rows)
    });
    let before = near.start as f64 * row_height;
    let after = (rows - near.end) as f64 * row_height;
    let shown = near.start * layout.columns..(near.end * layout.columns).min(titles.len());
    let cards = titles[shown].iter().map(|title| {
        // A library only holds anime, so its status is shown instead of the kind.
        let first = match title.list_status.as_deref() {
            Some(status) => list_status(status).to_owned(),
            None => title.kind.clone(),
        };
        let details = std::iter::once(first)
            .chain(title.year.map(|year| year.to_string()))
            .collect::<Vec<_>>();
        let mut inner: Vec<View> = vec![
            poster_image(title, poster_width, poster_height),
            TextBlock::new()
                .text(title.title.clone())
                .max_lines(2)
                .height(40.0)
                .text_wrapping(TextWrapping::Wrap)
                .text_trimming(TextTrimming::CharacterEllipsis)
                .into(),
        ];
        inner.push(match dubs {
            Some(dubs) => dub_line(dubs.of(title).as_ref()),
            None => middle_dim(details.join(" · ")).font_size(12.0).into(),
        });
        let inner = stack_spaced(6.0, inner);
        let mut card = Button::new();
        if title.list_status.is_some() {
            // Makes the card draggable, see vendor/windows-reactor.
            card = card.automation_id(format!(
                "drag-{DRAGGED_TITLE}{}",
                ltf_mediabox::refract::key(&title.kind, &title.id)
            ));
        }
        KeyedView::new(
            format!("{}-{}", title.kind, title.id),
            card.width(card_width)
                .height(card_height)
                .vertical_content_alignment(VerticalAlignment::Top)
                .automation_name(title.title.clone())
                .on_click(ctx.message(Message::SelectMedia(title.clone())))
                .content(padded(POSTER_PADDING - 1.0, inner))
                .tooltip(title.title.clone()),
        )
    });
    VariableSizedWrapGrid::new()
        .orientation(Orientation::Horizontal)
        .width(width + POSTER_GAP)
        .margin(Thickness::new(0.0, before, -POSTER_GAP, after))
        .item_width(layout.cell_width)
        .item_height(row_height)
        .horizontal_alignment(HorizontalAlignment::Left)
        .keyed_children(cards)
}

impl MediaBox {
    pub(super) fn content_width(&self) -> f64 {
        layout::content_width(self.window_width, self.pane_open)
    }

    /// Scroll position of the page on screen and the height of the window.
    fn visible_part(&self) -> Option<(f64, f64)> {
        let offset = self.scrolled.get(&self.page_key()).copied();
        Some((offset.unwrap_or_default(), self.window_height))
    }

    pub(super) fn page_view(&self, ctx: &Ctx) -> View {
        if let Some(title) = &self.selected {
            return self.title_page(ctx, title);
        }
        match self.page {
            "Discover" => match self.explore {
                Some(kind) => self.explore_page(ctx, kind),
                None => self.discover_page(ctx),
            },
            "Torbox" => self.cloud_page(ctx),
            "My" => self.library_page(ctx),
            "Shows" | "Movies" => self.refract_page(ctx),
            "Downloads" => self.downloads_page(ctx),
            _ => self.settings_page(ctx),
        }
    }

    /// Identifies the visible page, so each one starts at its own top.
    pub(super) fn page_key(&self) -> String {
        match &self.selected {
            // Opening a title again starts at its top; coming back to it does not.
            Some(title) => format!(
                "{}/{}/{}/{}",
                self.page, title.kind, title.id, self.title_view
            ),
            None if self.page == "Discover" && self.explore.is_some() => format!(
                "Discover/Explore/{}/{}",
                self.explore.unwrap_or_default(),
                self.explore_view
            ),
            None if self.page == "My" => format!("My/{}", self.library_filter),
            None if matches!(self.page, "Shows" | "Movies") => {
                format!("{}/{}", self.page, self.refract_filter())
            }
            None => self.page.to_owned(),
        }
    }

    // ---------------------------------------------------------- Discover

    fn discover_page(&self, ctx: &Ctx) -> View {
        let width = self.content_width();
        let search = search_field(
            "Search anime, series, movies, and games",
            &self.query,
            ctx.callback(Message::Query),
            None,
        );
        let mut rows = vec![
            page_header("Discover", &self.status),
            // As close as other buttons; a row of its own leaves more room.
            Grid::new()
                .columns([GridLength::STAR, GridLength::Auto])
                .column_spacing(8.0)
                .children((cell(0, search), cell(1, self.filter_button(ctx, true)))),
        ];
        let filtered = self.filters.active() > 0;
        if self.query.trim().is_empty() {
            let mut disconnected = false;
            for (kind, name) in POPULAR {
                if !self.filters.includes_kind(kind) {
                    continue;
                }
                if matches!(kind, "Series" | "Movie") && self.tmdb_key.trim().is_empty() {
                    disconnected = true;
                    continue;
                }
                rows.push(self.popular_section(ctx, kind, name, width));
            }
            if disconnected {
                rows.push(section("Popular series and movies"));
                rows.push(empty_state(
                    "Connect TheMovieDB",
                    "Series and movies come from TheMovieDB, which needs a free API key.",
                    Some(button(
                        ctx,
                        Icon::Settings,
                        "Open integrations",
                        Message::OpenSettings("Integrations"),
                    )),
                ));
            }
        } else {
            let mut found = false;
            for (kind, name) in discover::KINDS {
                let titles = self
                    .titles
                    .iter()
                    .filter(|title| title.kind == kind && self.filters.matches(title))
                    .cloned()
                    .collect::<Vec<_>>();
                if !titles.is_empty() {
                    found = true;
                    rows.push(section(name));
                    rows.push(poster_grid(ctx, &titles, width, None, None));
                }
            }
            if !found {
                rows.push(if self.searching_titles {
                    loading("Searching…")
                } else if filtered && !self.titles.is_empty() {
                    empty_state(
                        "No results",
                        "No title found matches the selected filters.",
                        Some(button(
                            ctx,
                            Icon::Cancel,
                            "Reset filters",
                            Message::ResetFilters,
                        )),
                    )
                } else {
                    empty_state(
                        "No results",
                        "Try a different query, or check your settings.",
                        None,
                    )
                });
            }
        }
        stack(rows)
    }

    /// Filter button with its drop-down panel.
    fn filter_button(&self, ctx: &Ctx, with_type: bool) -> View {
        let active = self.filters.active();
        let choice = |name: &str, items: Vec<String>, selected: usize, changed| -> View {
            stack_spaced(
                4.0,
                vec![
                    label(name),
                    ComboBox::new()
                        .automation_name(format!("Filter by {}", name.to_lowercase()))
                        .width(220.0)
                        .items_source(items)
                        .selected_index(selected)
                        .on_selection_changed(changed)
                        .into(),
                ],
            )
        };
        let with_any = |first: &str, names: &mut dyn Iterator<Item = String>| {
            std::iter::once(first.to_owned())
                .chain(names)
                .collect::<Vec<_>>()
        };
        let mut choices = vec![
            choice(
                "Type",
                with_any(
                    "All types",
                    &mut discover::KINDS.iter().map(|(_, name)| (*name).to_owned()),
                ),
                self.filters.kind.map_or(0, |index| index + 1),
                ctx.callback(Message::FilterKind),
            ),
            choice(
                "Genre",
                with_any(
                    "All genres",
                    &mut discover::GENRES.iter().map(|genre| genre.name.to_owned()),
                ),
                self.filters.genre.map_or(0, |index| index + 1),
                ctx.callback(Message::FilterGenre),
            ),
            choice(
                "Year",
                with_any(
                    "All years",
                    &mut self.filter_years.iter().map(u64::to_string),
                ),
                self.filters
                    .year
                    .and_then(|year| self.filter_years.iter().position(|value| *value == year))
                    .map_or(0, |index| index + 1),
                ctx.callback(Message::FilterYear),
            ),
            command(
                ctx,
                Icon::Cancel,
                "Reset filters",
                None,
                active > 0,
                Message::ResetFilters,
            ),
        ];
        if !with_type {
            choices.remove(0);
        }
        let panel = stack_spaced(12.0, choices);
        let text = if active > 0 {
            format!("Filter ({active})")
        } else {
            "Filter".to_owned()
        };
        Button::new()
            .style(accent_if(active > 0))
            .automation_name("Filter")
            .content(horizontal(
                8.0,
                vec![small_icon(Icon::Filter), middle(text).into()],
            ))
            .flyout_with(Flyout::rich(panel).placement(FlyoutPlacement::BottomEdgeAlignedRight))
    }

    fn popular_section(&self, ctx: &Ctx, kind: &'static str, name: &str, width: f64) -> View {
        let content = match self.popular.get(kind) {
            None => loading("Loading…"),
            Some(Ok(titles)) if !titles.is_empty() => {
                let columns = layout::poster_layout(width + POSTER_GAP).columns;
                let rows = if self.filters.active() > 0 { 5 } else { 2 };
                let shown = layout::full_row_count(titles.len(), columns, rows);
                poster_grid(ctx, &titles[..shown], width, None, None)
            }
            Some(Ok(_)) => dim("No titles available for this selection."),
            Some(Err(error)) => split_row(
                dim(error.clone()),
                button(ctx, Icon::Refresh, "Try again", Message::LoadPopular),
            ),
        };
        let explore = Button::new()
            .automation_name(format!("Explore {}", name.to_lowercase()))
            .on_click(ctx.message(Message::OpenExplore(kind)))
            .content(horizontal(
                8.0,
                vec![small_icon(Icon::Compass), middle("Explore").into()],
            ));
        let heading = TextBlock::new()
            .text(name)
            .font_size(20.0)
            .font_weight(FontWeight::SEMI_BOLD);
        let heading = Border::new()
            .margin(Thickness::new(0.0, 8.0, 0.0, 0.0))
            .content(split_row(heading.into(), explore));
        stack(vec![heading, content])
    }

    // ----------------------------------------------------------- Explore

    /// All popular titles of one kind; more are loaded while scrolling.
    fn explore_page(&self, ctx: &Ctx, kind: &'static str) -> View {
        let name = POPULAR
            .iter()
            .find(|(id, _)| *id == kind)
            .map_or(kind, |(_, name)| *name);
        let mut rows = vec![
            split_row(
                Border::new()
                    .horizontal_alignment(HorizontalAlignment::Left)
                    .content(back_button(ctx)),
                self.filter_button(ctx, false),
            ),
            page_header(name, ""),
        ];
        let list = self.explore_lists.get(kind);
        let titles = list.map_or(&[][..], |list| &list.titles);
        if !titles.is_empty() {
            rows.push(poster_grid(
                ctx,
                titles,
                self.content_width(),
                self.visible_part(),
                None,
            ));
        }
        if let Some(error) = list.and_then(|list| list.error.as_ref()) {
            rows.push(split_row(
                dim(error.clone()),
                button(ctx, Icon::Refresh, "Try again", Message::ExploreMore),
            ));
        } else if list.is_some_and(|list| list.more) {
            rows.push(loading("Loading…"));
        } else if titles.is_empty() {
            rows.push(empty_state(
                "Nothing here",
                "No titles available for this selection.",
                Some(button(
                    ctx,
                    Icon::Cancel,
                    "Reset filters",
                    Message::ResetFilters,
                )),
            ));
        }
        stack(rows)
    }

    // ------------------------------------------------------ Title details

    fn title_page(&self, ctx: &Ctx, title: &Title) -> View {
        let mut facts = vec![title.kind.clone()];
        facts.extend(title.year.map(|year| year.to_string()));
        facts.extend(
            self.status_of(title)
                .map(|status| list_status(status).to_owned()),
        );
        let mut details: Vec<View> = vec![
            TextBlock::new()
                .text(title.title.clone())
                .font_size(24.0)
                .font_weight(FontWeight::SEMI_BOLD)
                .text_wrapping(TextWrapping::Wrap)
                .into(),
            dim(facts.join(" · ")),
        ];
        if let Some(text) = &title.description {
            let text = catalog::plain_text(text);
            details.push(
                TextBlock::new()
                    .text(text.clone())
                    .text_wrapping(TextWrapping::Wrap)
                    .max_lines(5)
                    .text_trimming(TextTrimming::CharacterEllipsis)
                    .tooltip_with(Tooltip::rich(
                        TextBlock::new()
                            .text(text)
                            .max_width(560.0)
                            .text_wrapping(TextWrapping::Wrap),
                    )),
            );
        }
        if let Some(dub) = self.dubs.of(title) {
            details.push(
                Border::new()
                    .margin(Thickness::new(0.0, 6.0, 0.0, 0.0))
                    .content(horizontal(
                        8.0,
                        vec![
                            strong("English dub").into(),
                            middle_dim(dub.long())
                                .tooltip("From MAL-Dubs and Anime Dub Status")
                                .into(),
                        ],
                    ))
                    .into(),
            );
            if let Some(percent) = dub.percent() {
                details.push(
                    Border::new()
                        .width(260.0)
                        .horizontal_alignment(HorizontalAlignment::Left)
                        .content(dub_bar(percent))
                        .into(),
                );
            }
        }
        let hero = Grid::new()
            .columns([GridLength::Pixel(120.0), GridLength::STAR])
            .column_spacing(20.0)
            .children((
                Border::new()
                    .grid_column(0)
                    .vertical_alignment(VerticalAlignment::Top)
                    .content(poster_image(title, 120.0, 175.0)),
                Border::new()
                    .grid_column(1)
                    .content(stack_spaced(6.0, details)),
            ));
        let site = button(
            ctx,
            Icon::External,
            match title.kind.as_str() {
                "Anime" => "Open on AniList",
                "Game" => "Open on Steam",
                _ => "Open on TheMovieDB",
            },
            Message::OpenTitlePage(title.clone()),
        );
        let rows = [
            split_row(
                Border::new()
                    .horizontal_alignment(HorizontalAlignment::Left)
                    .content(back_button(ctx)),
                if title.kind == "Anime"
                    || (matches!(title.kind.as_str(), "Series" | "Movie")
                        && !self.refract_key.trim().is_empty())
                {
                    horizontal(8.0, vec![self.list_choice(ctx, title), site])
                } else {
                    site
                },
            ),
            card(hero),
        ];
        let torrents = stack(vec![
            split_row(
                section("Torrents"),
                middle_dim(self.status.clone()).max_lines(1).into(),
            ),
            self.torrent_toolbar(ctx),
            self.torrent_table(ctx),
        ]);
        // Seasons arrive later; the search field below must stay the same one.
        let mut rows = rows
            .into_iter()
            .zip(["bar", "details"])
            .map(|(row, key)| KeyedView::new(key, row))
            .collect::<Vec<_>>();
        if let Some(seasons) = self.seasons_section(ctx, title) {
            rows.push(KeyedView::new("seasons", seasons));
        }
        rows.push(KeyedView::new("torrents", torrents));
        StackPanel::new().spacing(10.0).keyed_children(rows)
    }

    /// The other seasons of the open anime, with this one marked.
    fn seasons_section(&self, ctx: &Ctx, title: &Title) -> Option<View> {
        if title.kind != "Anime" {
            return None;
        }
        let (_, seasons) = self.seasons.get(&title.id)?;
        if seasons.len() < 2 {
            return None;
        }
        let width = self.content_width();
        // Two rows of a long series before all of it is asked for, or the
        // season before and after in a narrow window.
        let most = (column_count(width, 4) * 2).max(3);
        let long = seasons.len() > most;
        let shown = if long && !self.all_seasons {
            // The part around the open season.
            let open = seasons
                .iter()
                .position(|season| season.title.id == title.id)
                .unwrap_or_default();
            let start = open.saturating_sub(most / 2).min(seasons.len() - most);
            start..start + most
        } else {
            0..seasons.len()
        };
        let cards = seasons[shown]
            .iter()
            .map(|season| self.season_card(ctx, season, season.title.id == title.id))
            .collect();
        let heading = section("Seasons");
        let heading = if long {
            split_row(
                heading,
                Button::new()
                    .on_click(ctx.message(Message::ShowAllSeasons(!self.all_seasons)))
                    .content(middle(if self.all_seasons {
                        "Show fewer".to_owned()
                    } else {
                        format!("Show all {}", seasons.len())
                    }))
                    .into(),
            )
        } else {
            heading
        };
        Some(stack(vec![heading, columns(width, 4, cards)]))
    }

    fn season_card(&self, ctx: &Ctx, season: &Season, open: bool) -> View {
        let title = &season.title;
        let state = self
            .status_of(title)
            .map(|status| list_status(status).to_owned())
            .into_iter()
            .chain(self.dubs.of(title).map(|dub| dub.short()))
            .collect::<Vec<_>>()
            .join(" · ");
        let line = |text: String| -> View {
            middle_dim(text)
                .font_size(12.0)
                .max_lines(1)
                .text_trimming(TextTrimming::CharacterEllipsis)
                .into()
        };
        let text = stack_spaced(
            2.0,
            vec![
                TextBlock::new()
                    .text(title.title.clone())
                    .max_lines(2)
                    .text_wrapping(TextWrapping::Wrap)
                    .text_trimming(TextTrimming::CharacterEllipsis)
                    .into(),
                line(season.facts()),
                line(state),
            ],
        );
        let content = Grid::new()
            .height(82.0)
            .columns([GridLength::Pixel(56.0), GridLength::STAR])
            .column_spacing(12.0)
            .children((
                cell(0, poster_image(title, 56.0, 82.0)),
                Border::new()
                    .grid_column(1)
                    .vertical_alignment(VerticalAlignment::Center)
                    .content(text),
            ));
        if open {
            return bare_row_card(
                true,
                Border::new()
                    .margin(Thickness::uniform(9.0))
                    .content(content),
            );
        }
        Button::new()
            .automation_name(title.title.clone())
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .horizontal_content_alignment(HorizontalAlignment::Stretch)
            .on_click(ctx.message(Message::SelectMedia(title.clone())))
            .content(padded(9.0, content))
            .tooltip(title.title.clone())
    }

    /// List to add an anime to AniList or to change its status.
    fn list_choice(&self, ctx: &Ctx, title: &Title) -> View {
        let current = self.status_of(title);
        let icon = current
            .and_then(|status| {
                LIBRARY_TABS
                    .iter()
                    .chain(&REFRACT_TABS)
                    .find(|(id, _, _)| *id == status)
            })
            .map_or(Icon::Add, |(_, icon, _)| *icon);
        // Anime are kept on AniList, series and movies on Refract.
        let statuses: &'static [&'static str] = if title.kind == "Anime" {
            &ltf_mediabox::anilist::STATUSES
        } else {
            ltf_mediabox::refract::statuses(&title.kind)
        };
        let anime = title.kind == "Anime";
        let service = if anime { "AniList" } else { "Refract" };
        let status_icon = |status: &str| {
            LIBRARY_TABS
                .iter()
                .chain(&REFRACT_TABS)
                .find(|(id, _, _)| *id == status)
                .map_or(Icon::List, |(_, icon, _)| *icon)
        };
        // Each status with its icon, and a way out of the list once in it.
        let mut entries = statuses
            .iter()
            .map(|id| (list_status(id).to_owned(), status_icon(id).path_data()))
            .collect::<Vec<_>>();
        if current.is_some() {
            entries.push((format!("Remove from {service}"), Icon::Delete.path_data()));
        }
        let list = format!(
            "{}{}",
            if anime {
                "anilist"
            } else {
                title.kind.as_str()
            },
            if current.is_some() { "_listed" } else { "" }
        )
        .to_lowercase();
        // Read by the patched framework, see vendor/windows-reactor.
        windows_reactor::set_icon_list(&list, entries);
        let selected = statuses
            .iter()
            .position(|id| Some(*id) == current)
            .map_or(-1, |index| index as i32);
        let target = title.clone();
        let choice = Grid::new().children((
            ComboBox::new()
                .automation_id(format!("icons-{list}-{selected}"))
                .automation_name(format!("{service} status"))
                .width(170.0)
                .on_selection_changed(ctx.callback(move |index: Option<usize>| match index {
                    Some(index) if index < statuses.len() => {
                        Message::SetListStatus(target.clone(), statuses[index])
                    }
                    Some(_) => Message::AskRemove(target.clone()),
                    None => Message::Nothing,
                })),
            // The combo box hides its own text, see vendor/windows-reactor.
            Border::new()
                .automation_id("overlay")
                .margin(Thickness::new(12.0, 0.0, 0.0, 0.0))
                .horizontal_alignment(HorizontalAlignment::Left)
                .vertical_alignment(VerticalAlignment::Center)
                .content(horizontal(
                    8.0,
                    vec![
                        small_icon(icon),
                        middle(current.map_or("Add to", list_status)).into(),
                    ],
                )),
        ));
        let note = self
            .list_note
            .as_ref()
            .filter(|(id, _)| *id == title.id)
            .map_or_else(String::new, |(_, note)| note.clone());
        horizontal(
            12.0,
            vec![
                middle_dim(note.clone())
                    .max_width((self.content_width() - 460.0).max(0.0))
                    .tooltip(note),
                // A new list after a change that was not made, because the old
                // one would keep showing it.
                // and a new one for each status, whose entries differ.
                StackPanel::new().keyed_children([KeyedView::new(
                    format!("{}-{}", self.list_reverts, current.unwrap_or_default()),
                    choice,
                )]),
            ],
        )
    }

    fn torrent_toolbar(&self, ctx: &Ctx) -> View {
        let width = self.content_width();
        // Below this width the language buttons need a line of their own.
        let narrow = width < 768.0;
        let others = if narrow { 278.0 } else { 528.0 };
        let search = search_field(
            "Search torrents",
            &self.torrent_text,
            ctx.callback(Message::TorrentText),
            Some((width - others).clamp(140.0, 320.0)),
        );
        let open = self.preferences.torrent_filters_open;
        let filter = Button::new()
            .style(accent_if(open))
            .automation_name("Filter")
            .width(40.0)
            .height(32.0)
            .on_click(ctx.message(Message::ShowTorrentFilters(!open)))
            .content(padded(0.0, small_icon(Icon::Filter)))
            .tooltip(if open { "Hide filters" } else { "Show filters" });
        let multi = self.torrent_multi_select;
        let select = command(
            ctx,
            if multi { Icon::Cancel } else { Icon::Select },
            if multi {
                "Exit multi select"
            } else {
                "Multi select"
            },
            None,
            multi || !self.torrents.is_empty(),
            Message::TorrentMultiSelect(!multi),
        );
        let searching = self.torrent_progress.is_some();
        let refresh = Button::new()
            .is_enabled(!searching && !self.torrent_query.is_empty())
            .automation_name("Refresh torrents")
            .width(40.0)
            .height(32.0)
            .on_click(ctx.message(Message::RefreshTorrents))
            .content(padded(0.0, small_icon(Icon::Refresh)))
            .tooltip("Refresh");
        let select = horizontal(8.0, vec![select, refresh]);
        let chips = open.then(|| {
            let shown = self.filter_buttons_shown;
            Border::new()
                // Without it at first, or becoming transparent would be animated.
                .opacity(if shown { 1.0 } else { 0.0 })
                .opacity_transition(shown.then_some(FADE))
                .exit_transition(ExitTransition::fade(FADE))
                .content(horizontal(
                    6.0,
                    torrents::TAGS
                        .iter()
                        // Only while Torbox is asked about the results.
                        .filter(|(tag, _, _)| *tag != torrents::Tag::Cached || self.shows_cached())
                        .map(|(tag, name, description)| {
                            let tag = *tag;
                            chip(
                                name,
                                description,
                                self.preferences.torrent_tags.contains(tag),
                                ctx.callback(move |_| Message::ToggleTag(tag)),
                            )
                        })
                        .collect(),
                ))
        });
        let mut left = vec![search, filter];
        if narrow {
            let mut lines = vec![split_row(horizontal(8.0, left), select)];
            lines.extend(chips);
            stack(lines)
        } else {
            left.extend(chips);
            split_row(horizontal(8.0, left), select)
        }
    }

    /// Name of a torrent with a mark that tells whether Torbox already has it.
    fn torrent_name(&self, torrent: &Torrent) -> View {
        if !self.shows_cached() {
            return middle(&torrent.name).tooltip(&torrent.name).into();
        }
        let (color, text) = match self.is_cached(&torrent.magnet) {
            Some(true) => (Some(GREEN), "Cached on Torbox"),
            Some(false) => (Some(RED), "Not cached on Torbox"),
            None => (None, ""),
        };
        let mark = match color {
            Some(color) => Border::new()
                .width(8.0)
                .height(8.0)
                .corner_radius(4.0)
                .background(color)
                .vertical_alignment(VerticalAlignment::Center)
                .automation_name(text)
                .content(View::empty())
                .tooltip(text),
            // Keeps the names in line until the answer arrives.
            None => Border::new().width(8.0).content(View::empty()),
        };
        Grid::new()
            .columns([GridLength::Pixel(8.0), GridLength::STAR])
            .column_spacing(CACHED_MARK - 8.0)
            .children((
                cell(0, mark),
                cell(1, middle(&torrent.name).tooltip(&torrent.name)),
            ))
            .into()
    }

    fn torrent_table(&self, ctx: &Ctx) -> View {
        let searching = self.torrent_progress.is_some();
        let visible = self.visible_torrents();
        if visible.is_empty() {
            let text = self.torrent_text.trim();
            // The typed words may exist under a name the title search missed.
            let retry = (!text.is_empty()).then(|| {
                button(
                    ctx,
                    Icon::Search,
                    &format!("Search providers for “{text}”"),
                    Message::SearchTorrents(text.to_owned()),
                )
            });
            return if searching && self.torrents.is_empty() {
                table_card(
                    Border::new()
                        .padding(Thickness::uniform(20.0))
                        .content(loading("Searching providers…")),
                )
            } else if !self.torrents.is_empty() {
                empty_state(
                    "No matches",
                    &format!(
                        "None of the {} results matches the filters.",
                        self.torrents.len()
                    ),
                    Some(retry.unwrap_or_else(|| {
                        button(
                            ctx,
                            Icon::Cancel,
                            "Clear filters",
                            Message::ClearTorrentFilter,
                        )
                    })),
                )
            } else {
                empty_state(
                    "No results",
                    "No provider returned a torrent. Type another name above to search for it, or check the enabled providers.",
                    Some(retry.unwrap_or_else(|| {
                        button(
                            ctx,
                            Icon::Settings,
                            "Open provider settings",
                            Message::OpenSettings("Search"),
                        )
                    })),
                )
            };
        }
        let columns = || {
            [
                GridLength::STAR,
                GridLength::Pixel(layout::text_width(64.0)),
                GridLength::Pixel(layout::text_width(76.0)),
                GridLength::Pixel(ICON_BUTTON * 3.0 - ROW_GAP / 2.0),
            ]
        };
        let sort_header = |column: SortColumn, name: &str, alignment: HorizontalAlignment| {
            let (icon, opacity) = match self.preferences.torrent_sort {
                Some((active, true)) if active == column => (Icon::SortDown, 1.0),
                Some((active, false)) if active == column => (Icon::SortUp, 1.0),
                _ => (Icon::SortNone, 0.5),
            };
            Button::new()
                .style(ButtonStyle::Subtle)
                // Keeps the text, not the button, in line with the column.
                .margin(Thickness::xy(-5.0, 0.0))
                .horizontal_alignment(alignment)
                .automation_name(format!("Sort by {name}"))
                .on_click(ctx.message(Message::SortTorrents(column)))
                .content(padded(
                    4.0,
                    horizontal(
                        3.0,
                        vec![
                            strong(name.to_uppercase())
                                .font_size(12.0)
                                .opacity(0.8)
                                .vertical_alignment(VerticalAlignment::Center)
                                .into(),
                            Border::new()
                                .opacity(opacity)
                                .content(sized_icon(icon, 14.0)),
                        ],
                    ),
                ))
        };
        let header = table_row(
            false,
            Grid::new()
                .columns(columns())
                .column_spacing(ROW_GAP)
                .children((
                    cell(
                        0,
                        Border::new()
                            // In line with the names behind the marks.
                            .margin(Thickness::new(
                                if self.shows_cached() {
                                    CACHED_MARK
                                } else {
                                    0.0
                                },
                                0.0,
                                0.0,
                                0.0,
                            ))
                            .content(sort_header(
                                SortColumn::Name,
                                "Name",
                                HorizontalAlignment::Left,
                            )),
                    ),
                    cell(
                        1,
                        sort_header(SortColumn::Size, "Size", HorizontalAlignment::Right),
                    ),
                    cell(
                        2,
                        sort_header(SortColumn::Source, "Source", HorizontalAlignment::Center),
                    ),
                    cell(
                        3,
                        strong("ACTIONS")
                            .font_size(12.0)
                            .opacity(0.8)
                            .vertical_alignment(VerticalAlignment::Center),
                    ),
                )),
        );
        let mut rows = Vec::new();
        let accent = configured_accent(&self.preferences);
        let multi = self.torrent_multi_select;
        for torrent in visible.iter().copied().take(self.torrent_limit) {
            let hash = torrents::magnet_info_hash(&torrent.magnet).unwrap_or_default();
            let selected = self.torrent_selection.contains(&hash);
            let sources = std::iter::once(&torrent.source)
                .chain(&torrent.alternate_sources)
                .collect::<Vec<_>>();
            let names = sources
                .iter()
                .map(|source| source.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            // SeaDex comes first when it lists the release.
            let seadex = self.seadex_release(torrent).map(|(entry, release)| {
                let mut about = vec![if release.best {
                    "SeaDex best release".to_owned()
                } else {
                    "SeaDex alternative release".to_owned()
                }];
                let mut group = release.group.clone();
                if release.dual_audio {
                    group.push_str(if group.is_empty() {
                        "Dual audio"
                    } else {
                        " · Dual audio"
                    });
                }
                if !group.is_empty() {
                    about.push(group);
                }
                if !entry.notes.is_empty() {
                    about.push(entry.notes.clone());
                }
                about.push("Click to open it on SeaDex".to_owned());
                Button::new()
                    .style(ButtonStyle::Subtle)
                    .is_enabled(!multi)
                    .automation_name(about[0].clone())
                    .width(26.0)
                    .height(26.0)
                    .min_width(0.0)
                    .min_height(0.0)
                    .on_click(ctx.message(Message::OpenSourcePage(entry.page())))
                    .content(padded(0.0, source_icon("SeaDex")))
                    .tooltip_with(Tooltip::rich(
                        TextBlock::new()
                            .text(about.join("\n"))
                            .max_width(420.0)
                            .text_wrapping(TextWrapping::Wrap),
                    ))
                    .into()
            });
            // A logo opens the page of the release on its source.
            let icons = seadex
                .into_iter()
                .chain(
                    sources
                        .iter()
                        .take(if self.seadex_release(torrent).is_some() {
                            2
                        } else {
                            3
                        })
                        .map(|source| {
                            match torrent.links.iter().find(|(known, _)| known == *source) {
                                Some((_, url)) => Button::new()
                                    .style(ButtonStyle::Subtle)
                                    .is_enabled(!multi)
                                    .automation_name(format!("Open on {source}"))
                                    .width(26.0)
                                    .height(26.0)
                                    .min_width(0.0)
                                    .min_height(0.0)
                                    .on_click(ctx.message(Message::OpenSourcePage(url.clone())))
                                    .content(padded(0.0, source_icon(source)))
                                    .tooltip(format!("Open on {source}")),
                                None => Border::new()
                                    .width(26.0)
                                    .content(source_icon(source))
                                    .tooltip(format!("{source} has no page for it")),
                            }
                        })
                        .map(View::from),
                )
                .collect();
            let content = Grid::new()
                .columns(columns())
                .column_spacing(ROW_GAP)
                .children((
                    cell(0, self.torrent_name(torrent)),
                    cell(1, torrent_size(torrent)),
                    cell(
                        2,
                        Border::new()
                            .horizontal_alignment(HorizontalAlignment::Center)
                            .automation_name(format!("Found on {names}"))
                            .content(horizontal(2.0, icons)),
                    ),
                ));
            let actions = horizontal(
                0.0,
                vec![
                    icon_button(
                        ctx,
                        Icon::Download,
                        "Add to Torbox",
                        !multi,
                        Message::AddTorrent(torrent.clone()),
                    ),
                    icon_button(
                        ctx,
                        Icon::Copy,
                        "Copy magnet link",
                        !multi,
                        Message::CopyMagnet(torrent.clone()),
                    ),
                    icon_button(
                        ctx,
                        Icon::Magnet,
                        "Open magnet with default client",
                        !multi,
                        Message::OpenMagnet(torrent.clone()),
                    ),
                ],
            );
            rows.push(table_line(
                ctx,
                &torrent.name,
                Message::ClickTorrent(hash),
                selected.then_some(accent),
                content,
                actions,
            ));
        }
        let total = self.torrents.len();
        let remaining = visible.len().saturating_sub(self.torrent_limit);
        let mut summary = if self.torrent_filter().is_active() {
            format!("{} of {total} results", visible.len())
        } else {
            format!("{total} result{}", if total == 1 { "" } else { "s" })
        };
        if searching {
            summary.push_str(" · Searching…");
        }
        rows.push(table_row(
            true,
            split_row(
                Border::new().height(32.0).content(middle_dim(summary)),
                if remaining > 0 {
                    button(
                        ctx,
                        Icon::Collapse,
                        &format!("Show more ({remaining})"),
                        Message::ShowMoreTorrents,
                    )
                } else {
                    View::empty()
                },
            ),
        ));
        // The header stays still; only the rows fade when the filters change.
        let rows = Border::new()
            .opacity(if self.table_faded { 0.0 } else { 1.0 })
            .opacity_transition(FADE)
            .content(stack_spaced(0.0, rows));
        table_card(stack_spaced(0.0, vec![header, rows]))
    }

    // ---------------------------------------------------------------- My

    fn library_connected(&self) -> bool {
        !self.anilist_token.trim().is_empty()
            || !self.preferences.anilist_username.trim().is_empty()
    }

    /// Part of the page that stays in place while the rest scrolls, so the tabs
    /// can always be reached with a dragged anime.
    pub(super) fn fixed_header(&self, ctx: &Ctx) -> Option<View> {
        if matches!(self.page, "Shows" | "Movies") {
            return self.refract_header(ctx);
        }
        if self.page != "My" || self.selected.is_some() || !self.library_connected() {
            return None;
        }
        let tabs = LIBRARY_TABS.map(|(id, icon, text)| {
            let count = self
                .my_titles
                .iter()
                .filter(|title| id == ALL_TITLES || title.list_status.as_deref() == Some(id))
                .count();
            let name = if id == ALL_TITLES {
                "All"
            } else {
                list_status(id)
            };
            let label = format!("{name} ({count})");
            Tab {
                id,
                name: label.clone(),
                icon,
                // Space and parentheses, then the digits.
                text: text + 13.0 + 7.6 * count.to_string().len() as f64,
                label,
            }
        });
        let bar = tab_bar(
            ctx,
            &tabs,
            self.library_filter,
            // The refresh button and its distance.
            self.content_width() - BAR_HEIGHT - BAR_GAP,
            Message::LibraryFilter,
            Some(TabDrop {
                text: "Move to",
                hover: self.drag_tab,
                accepts: |id| id != ALL_TITLES,
            }),
            self.is_dark,
            false,
        );
        Some(stack(vec![
            page_header("My AniList", &self.status),
            bar_row(
                bar,
                bar_button(
                    ctx,
                    Icon::Refresh,
                    "Refresh AniList",
                    !self.loading_library,
                    Message::LoadLibrary,
                ),
            ),
        ]))
    }

    /// Status shown on the page of series or of movies.
    fn refract_filter(&self) -> &'static str {
        if self.page == "Movies" {
            self.movie_filter
        } else {
            self.show_filter
        }
    }

    fn refract_heading(&self) -> &'static str {
        if self.page == "Movies" {
            "My Movies"
        } else {
            "My Shows"
        }
    }

    fn refract_header(&self, ctx: &Ctx) -> Option<View> {
        if self.selected.is_some() || self.refract_key.trim().is_empty() {
            return None;
        }
        let kind = ltf_mediabox::refract::kind(self.page);
        let statuses = ltf_mediabox::refract::statuses(kind);
        let tabs = REFRACT_TABS
            .into_iter()
            .filter(|(id, _, _)| *id == ALL_TITLES || statuses.contains(id))
            .map(|(id, icon, text)| {
                let count = self
                    .refract_titles
                    .iter()
                    .filter(|title| title.kind == kind)
                    .filter(|title| id == ALL_TITLES || title.list_status.as_deref() == Some(id))
                    .count();
                let name = if id == ALL_TITLES {
                    "All"
                } else {
                    list_status(id)
                };
                let label = format!("{name} ({count})");
                Tab {
                    id,
                    name: label.clone(),
                    icon,
                    text: text + 13.0 + 7.6 * count.to_string().len() as f64,
                    label,
                }
            })
            .collect::<Vec<_>>();
        let bar = tab_bar(
            ctx,
            &tabs,
            self.refract_filter(),
            self.content_width() - BAR_HEIGHT - BAR_GAP,
            Message::RefractFilter,
            Some(TabDrop {
                text: "Move to",
                hover: self.drag_tab,
                accepts: |id| id != ALL_TITLES,
            }),
            self.is_dark,
            false,
        );
        Some(stack(vec![
            page_header(self.refract_heading(), &self.status),
            bar_row(
                bar,
                bar_button(
                    ctx,
                    Icon::Refresh,
                    "Refresh Refract",
                    !self.loading_refract,
                    Message::LoadRefract,
                ),
            ),
        ]))
    }

    fn refract_page(&self, ctx: &Ctx) -> View {
        if self.refract_key.trim().is_empty() {
            return stack(vec![
                page_header(self.refract_heading(), &self.status),
                empty_state(
                    "Connect Refract",
                    if self.page == "Movies" {
                        "Add a Refract API key to see your movies by status and to change them."
                    } else {
                        "Add a Refract API key to see your series by status and to change them."
                    },
                    Some(button(
                        ctx,
                        Icon::Settings,
                        "Open integrations",
                        Message::OpenSettings("Integrations"),
                    )),
                ),
            ]);
        }
        let (kind, filter) = (
            ltf_mediabox::refract::kind(self.page),
            self.refract_filter(),
        );
        let titles = self
            .refract_titles
            .iter()
            .filter(|title| title.kind == kind)
            .filter(|title| filter == ALL_TITLES || title.list_status.as_deref() == Some(filter))
            .cloned()
            .collect::<Vec<_>>();
        if !titles.is_empty() {
            poster_grid(
                ctx,
                &titles,
                self.content_width(),
                self.visible_part(),
                None,
            )
        } else if self.loading_refract {
            loading("Loading Refract…")
        } else {
            empty_state(
                "Nothing here",
                if kind == "Movie" {
                    "No movie in this list."
                } else {
                    "No series in this list."
                },
                None,
            )
        }
    }

    fn library_page(&self, ctx: &Ctx) -> View {
        if !self.library_connected() {
            return stack(vec![
                page_header("My AniList", &self.status),
                empty_state(
                    "Connect AniList",
                    "Link your account, or enter a public username, to see the anime you still have to watch.",
                    Some(button(
                        ctx,
                        Icon::Settings,
                        "Open AniList settings",
                        Message::OpenSettings("Integrations"),
                    )),
                ),
            ]);
        }
        let titles = self
            .my_titles
            .iter()
            .filter(|title| {
                self.library_filter == ALL_TITLES
                    || title.list_status.as_deref() == Some(self.library_filter)
            })
            .cloned()
            .collect::<Vec<_>>();
        if !titles.is_empty() {
            poster_grid(
                ctx,
                &titles,
                self.content_width(),
                self.visible_part(),
                Some(&self.dubs),
            )
        } else if self.loading_library {
            loading("Loading AniList…")
        } else {
            empty_state("Nothing here", "No anime in this list.", None)
        }
    }

    // ------------------------------------------------------------ Torbox

    fn cloud_page(&self, ctx: &Ctx) -> View {
        let mut rows = vec![page_header("Torbox", &self.status)];
        if self.torbox_key.trim().is_empty() {
            rows.push(empty_state(
                "Connect Torbox",
                "Add your Torbox API key to browse, download, and delete your cloud files.",
                Some(button(
                    ctx,
                    Icon::Settings,
                    "Open Torbox settings",
                    Message::OpenSettings("Integrations"),
                )),
            ));
            return stack(rows);
        }
        let compact = layout::compact_cloud_layout(self.content_width());
        let syncing = self.cloud_refresh.is_active();
        let manual = syncing && self.cloud_refresh_manual;
        let actions = horizontal(
            8.0,
            vec![
                command(
                    ctx,
                    Icon::Refresh,
                    if manual { "Syncing…" } else { "Refresh" },
                    None,
                    !manual && !self.multi_select,
                    Message::LoadCloud,
                ),
                command(
                    ctx,
                    if self.multi_select {
                        Icon::Cancel
                    } else {
                        Icon::Select
                    },
                    if self.multi_select {
                        "Exit multi select"
                    } else {
                        "Multi select"
                    },
                    None,
                    true,
                    Message::MultiSelect(!self.multi_select),
                ),
                command(
                    ctx,
                    Icon::Add,
                    if self.adding {
                        "Adding…"
                    } else {
                        "Add download"
                    },
                    Some(ButtonStyle::Accent),
                    !self.adding,
                    Message::ShowAddDownload,
                ),
            ],
        );
        let search = |width| {
            search_field(
                "Search files",
                &self.cloud_query,
                ctx.callback(Message::CloudQuery),
                width,
            )
        };
        rows.push(if compact {
            stack(vec![search(None), actions])
        } else {
            split_row(search(Some(320.0)), actions)
        });
        let shown = visible_cloud(&self.cloud, &self.cloud_query);
        let columns = CloudColumns::fit(&shown, |item| self.cloud_status(item));
        let items = shown
            .into_iter()
            .map(|item| self.cloud_row(ctx, item, columns, compact))
            .collect::<Vec<_>>();
        if !items.is_empty() {
            rows.push(stack_spaced(6.0, items));
        } else if syncing && self.cloud.is_empty() {
            rows.push(loading("Loading your Torbox files…"));
        } else if self.cloud.is_empty() {
            rows.push(empty_state(
                "No files in Torbox",
                "Add a magnet, a torrent file, or a link, or pick a torrent from Discover.",
                None,
            ));
        } else {
            rows.push(empty_state(
                "No matches",
                "No cloud item matches your search.",
                None,
            ));
        }
        stack(rows)
    }

    /// Actions for the selected items. They sit below the scrolling page, so
    /// entering multi select does not move the list.
    pub(super) fn selection_bar(&self, ctx: &Ctx) -> Option<View> {
        let torrents = self.selected.is_some();
        let active = if torrents {
            self.torrent_multi_select
        } else {
            self.multi_select && self.page == "Torbox"
        };
        if !active {
            return None;
        }
        let count = if torrents {
            self.torrent_selection.len()
        } else {
            self.cloud_selection.len()
        };
        let counted = |name: &str| {
            if count > 0 {
                format!("{name} ({count})")
            } else {
                name.to_owned()
            }
        };
        let action = |icon, name: &str, accent, message| {
            command(
                ctx,
                icon,
                &counted(name),
                accent_if(accent),
                count > 0,
                message,
            )
        };
        let (all, none, actions) = if torrents {
            (
                Message::SelectAllTorrents,
                Message::DeselectAllTorrents,
                vec![
                    action(
                        Icon::Copy,
                        "Copy magnet links",
                        false,
                        Message::CopySelectedTorrents,
                    ),
                    action(
                        Icon::Download,
                        "Add to Torbox",
                        true,
                        Message::AddSelectedTorrents,
                    ),
                ],
            )
        } else {
            (
                Message::SelectAllCloud,
                Message::DeselectAllCloud,
                vec![
                    action(
                        Icon::Download,
                        "Download selected",
                        true,
                        Message::DownloadSelectedCloud,
                    ),
                    action(
                        Icon::Delete,
                        "Delete selected",
                        false,
                        Message::DeleteSelectedCloud,
                    ),
                ],
            )
        };
        let select = horizontal(
            8.0,
            vec![
                button(ctx, Icon::Select, "Select all", all).tooltip("Ctrl+A"),
                button(ctx, Icon::Cancel, "Deselect all", none),
            ],
        );
        let actions = horizontal(8.0, actions);
        let compact = layout::compact_cloud_layout(self.content_width());
        Some(
            Border::new()
                .padding(Thickness::new(
                    layout::CONTENT_PADDING,
                    8.0,
                    layout::CONTENT_PADDING,
                    16.0,
                ))
                .content(if compact {
                    stack(vec![select, actions])
                } else {
                    split_row(select, actions)
                }),
        )
    }

    /// State of an item: what the app does with it, or else its state on
    /// Torbox.
    fn cloud_status(&self, item: &CloudItem) -> CloudStatus {
        use ltf_mediabox::transfer::State;
        let mut states = Vec::new();
        let (mut bytes, mut total) = (0u64, 0u64);
        for download in self.downloads_of(item) {
            let progress = download.control.progress();
            if progress.state == State::Cancelled {
                continue;
            }
            states.push(progress.state);
            bytes += progress.bytes;
            total += progress.total.unwrap_or(download.record.file.size);
        }
        let any = |state: State| states.contains(&state);
        let (icon, name, tone, width) = if states.is_empty() {
            return torbox_status(item);
        } else if any(State::Running) {
            let percent = (bytes * 100).checked_div(total).unwrap_or(0);
            (
                Icon::Download,
                format!("Downloading {percent}%"),
                Tone::Attention,
                142.0,
            )
        } else if any(State::Queued) {
            (
                Icon::Waiting,
                "In download queue".into(),
                Tone::Neutral,
                138.0,
            )
        } else if any(State::Paused) {
            (Icon::Pause, "Download paused".into(), Tone::Neutral, 128.0)
        } else if any(State::Failed) {
            (
                Icon::Cancel,
                "Download failed".into(),
                Tone::Critical,
                124.0,
            )
        } else {
            (Icon::Ready, "Downloaded".into(), Tone::Success, 96.0)
        };
        CloudStatus {
            icon,
            name,
            tone,
            width: layout::text_width(width),
        }
    }

    fn cloud_row(&self, ctx: &Ctx, item: &CloudItem, columns: CloudColumns, compact: bool) -> View {
        let target = CloudTarget {
            key: item.key(),
            account_revision: self.cloud_account_revision,
        };
        let selected = self.multi_select && self.cloud_selection.contains(item);
        let expanded = self.expanded_cloud.contains(&target.key);
        let size = cloud_size(item);
        let files = file_count(item.files.len());
        let status = self.cloud_status(item);
        let marker: View = if self.multi_select {
            // Clicks go to the row, which also handles Shift ranges.
            CheckBox::new()
                .automation_id("overlay")
                .automation_name(format!("Select {}", item.name))
                .min_width(0.0)
                .min_height(0.0)
                .width(24.0)
                .height(24.0)
                .is_checked(selected)
                .on_is_checked_changed(ctx.callback({
                    let target = target.clone();
                    move |checked| Message::CheckCloud(target.clone(), checked)
                }))
                .content(View::empty())
        } else {
            expand_arrow(expanded, !item.files.is_empty())
        };
        let name = strong(&item.name)
            .max_lines(1)
            .text_trimming(TextTrimming::CharacterEllipsis)
            .tooltip(item.name.clone());
        // Muted while several items are selected; the bar below applies then.
        let actions = horizontal(
            0.0,
            vec![
                icon_button(
                    ctx,
                    Icon::Download,
                    "Download pack",
                    !self.multi_select && item.ready && !item.files.is_empty(),
                    Message::DownloadPack(target.clone()),
                ),
                icon_button(
                    ctx,
                    Icon::Delete,
                    "Delete from Torbox",
                    !self.multi_select,
                    Message::DeleteCloud(target.clone()),
                ),
            ],
        );
        let header = if compact {
            Grid::new()
                .columns([
                    GridLength::Auto,
                    GridLength::STAR,
                    GridLength::Pixel(CLOUD_ACTIONS),
                ])
                .column_spacing(4.0)
                .children((
                    cell(0, marker),
                    cell(
                        1,
                        stack_spaced(
                            0.0,
                            vec![
                                name,
                                middle_dim(format!("{} · {files} · {size}", status.name))
                                    .font_size(12.0)
                                    .into(),
                            ],
                        ),
                    ),
                ))
        } else {
            Grid::new()
                .columns([
                    GridLength::Auto,
                    GridLength::STAR,
                    GridLength::Auto,
                    GridLength::Pixel(columns.status),
                    GridLength::Pixel(columns.size),
                    // The first button brings half of the gap with it.
                    GridLength::Pixel(CLOUD_ACTIONS - ROW_GAP / 2.0 - ROW_BORDER),
                ])
                .column_spacing(ROW_GAP)
                .children((
                    cell(0, marker),
                    cell(
                        1,
                        // Keeps the arrow closer to the name than the wide gap.
                        Border::new()
                            .margin(Thickness::new(-12.0, 0.0, 0.0, 0.0))
                            .content(name),
                    ),
                    cell(
                        2,
                        middle_dim(files).horizontal_alignment(HorizontalAlignment::Right),
                    ),
                    cell(
                        3,
                        status_label(status.icon, &status.name, status.tone, self.is_dark),
                    ),
                    cell(
                        4,
                        middle_dim(size).horizontal_alignment(HorizontalAlignment::Right),
                    ),
                ))
        };
        let header = click_row(
            ctx,
            &item.name,
            Message::SelectCloud(target.clone()),
            header,
            actions,
        );
        let mut content = vec![header];
        if expanded {
            let files = item
                .files
                .iter()
                .map(|file| {
                    let short_name = file.name.rsplit(['/', '\\']).next().unwrap_or(&file.name);
                    Grid::new()
                        .columns([
                            GridLength::STAR,
                            GridLength::Auto,
                            // As in the row above, the button adds the rest.
                            GridLength::Pixel(ROW_GAP / 2.0),
                            GridLength::Pixel(ICON_BUTTON),
                        ])
                        .children((
                            cell(0, middle_dim(short_name).tooltip(file.name.clone())),
                            cell(
                                1,
                                middle_dim(torrents::format_size(file.size))
                                    .horizontal_alignment(HorizontalAlignment::Right),
                            ),
                            cell(
                                3,
                                icon_button_sized(
                                    ctx,
                                    Icon::Download,
                                    "Download this file",
                                    !self.multi_select && item.ready,
                                    26.0,
                                    Message::DownloadFile(target.clone(), file.id),
                                ),
                            ),
                        ))
                })
                .collect();
            content.push(
                Border::new()
                    .margin(Thickness::new(42.0, 0.0, ROW_PADDING[0] + ICON_BUTTON, 6.0))
                    .content(stack_spaced(0.0, files)),
            );
        }
        bare_row_card(selected, stack_spaced(0.0, content))
    }

    // --------------------------------------------------------- Downloads

    fn downloads_page(&self, ctx: &Ctx) -> View {
        let has = |states: &[State]| {
            self.downloads
                .iter()
                .any(|download| states.contains(&download.control.state()))
        };
        let running = has(&[State::Running, State::Queued]);
        let paused = has(&[State::Paused]);
        let resume = !running && paused;
        let header = page_header("Downloads", &self.status);
        if self.downloads.is_empty() {
            return stack(vec![
                header,
                blank_page(
                    Icon::Download,
                    configured_accent(&self.preferences),
                    "Nothing to download",
                    "Files you choose in Torbox appear here, with their speed and progress.",
                    // The rest of the window below the title.
                    (self.window_height - 190.0).max(260.0),
                    vec![
                        command(
                            ctx,
                            Icon::Cloud,
                            "Go to Torbox",
                            Some(ButtonStyle::Accent),
                            true,
                            Message::NavSelection(Some("Torbox".into())),
                        ),
                        button(ctx, Icon::Folder, "Open folder", Message::OpenFolder),
                    ],
                ),
            ]);
        }
        let controls = horizontal(
            8.0,
            vec![
                button(ctx, Icon::Folder, "Open folder", Message::OpenFolder),
                command(
                    ctx,
                    Icon::ClearDone,
                    "Clear completed",
                    None,
                    has(&[State::Completed, State::Cancelled]),
                    Message::ClearCompleted,
                ),
                command(
                    ctx,
                    if resume { Icon::Play } else { Icon::Pause },
                    if resume { "Resume all" } else { "Pause all" },
                    None,
                    running || paused,
                    if resume {
                        Message::ResumeAll
                    } else {
                        Message::PauseAll
                    },
                ),
            ],
        );
        let compact = layout::compact_cloud_layout(self.content_width());
        let search = |width| {
            search_field(
                "Search downloads",
                &self.download_query,
                ctx.callback(Message::DownloadQuery),
                width,
            )
        };
        let mut rows = vec![
            header,
            if compact {
                stack(vec![search(None), controls])
            } else {
                split_row(search(Some(320.0)), controls)
            },
        ];
        // Unfinished downloads by priority, then the finished ones.
        let groups = grouped_downloads(&self.downloads);
        let done = |group: &[&Download]| group.iter().all(|download| download.is_finished());
        let (finished, open): (Vec<_>, Vec<_>) = groups.into_iter().partition(|group| done(group));
        let packs = open
            .iter()
            .chain(&finished)
            .any(|group| group[0].record.pack.is_some());
        let mut items = Vec::new();
        let entries = open
            .into_iter()
            .enumerate()
            .map(|(index, group)| (Some(index + 1), group))
            .chain(finished.into_iter().rev().map(|group| (None, group)));
        for (number, group) in entries {
            let pack = group[0].record.pack.as_ref();
            let matches = pack
                .map(|pack| &pack.name)
                .into_iter()
                .chain(group.iter().map(|download| &download.name))
                .any(|name| torbox::matches_cloud_filter(name, &self.download_query));
            if !matches {
                continue;
            }
            let id = group[0].group();
            let drag = number.map(|_| format!("{DRAGGED_DOWNLOAD}{id}"));
            let over = number.is_some() && self.drag_download.as_ref() == Some(&id);
            let row = match pack {
                Some(pack) => self.pack_row(ctx, pack, &group, compact, (number, over, drag)),
                None => {
                    let mut leading = vec![self.priority(number)];
                    if packs && !compact {
                        // In line with the names of packs, which have an arrow.
                        leading.push(Border::new().width(24.0).content(View::empty()));
                    }
                    let mut row = Border::new();
                    if let Some(drag) = drag {
                        // Makes the row draggable, see vendor/windows-reactor.
                        row = row.automation_id(format!("drag-{drag}"));
                    }
                    row.content(row_card(
                        over,
                        self.file_row(ctx, group[0], compact, Some(horizontal(4.0, leading))),
                    ))
                }
            };
            let mut target = Border::new();
            if let Some(number) = number {
                let action = DragDropAction::new(DragDropOperation::Move)
                    .caption(format!("Move to position {number}"));
                let (enter, leave, drop) = (id.clone(), id.clone(), id.clone());
                target = target
                    .drop_policy(DragDropPolicy::new().text(action))
                    .on_drag_enter(ctx.callback(move |_: DragKind| {
                        Message::DragOverDownload(enter.clone(), true)
                    }))
                    .on_drag_leave(ctx.message(Message::DragOverDownload(leave, false)))
                    .on_drop(ctx.callback(move |data| Message::DropOnDownload(drop.clone(), data)));
            }
            // A finished download is no longer draggable, which needs a new row.
            items.push(KeyedView::new(
                format!("{id}/{}", number.is_some()),
                target.content(row),
            ));
        }
        rows.push(if items.is_empty() {
            empty_state("No matches", "No download matches your search.", None)
        } else {
            StackPanel::new().spacing(6.0).keyed_children(items)
        });
        stack(rows)
    }

    /// Place in the queue, or a mark for a finished download.
    fn priority(&self, number: Option<usize>) -> View {
        let content = match number {
            Some(number) => middle_dim(number.to_string())
                .horizontal_alignment(HorizontalAlignment::Center)
                .tooltip("Priority. Drag the row to change it."),
            None => Border::new()
                .horizontal_alignment(HorizontalAlignment::Center)
                .content(status_label(Icon::Ready, "", Tone::Success, self.is_dark)),
        };
        Border::new()
            .width(24.0)
            .vertical_alignment(VerticalAlignment::Center)
            .content(content)
    }

    fn account_notice(&self, ctx: &Ctx, downloads: &[&Download]) -> Option<View> {
        let waiting = downloads
            .iter()
            .filter(|download| matches!(download.control.state(), State::Paused | State::Failed))
            .collect::<Vec<_>>();
        let current = self.torbox_fingerprint.as_deref();
        let controls = |status| {
            waiting
                .iter()
                .filter(|download| queue::account_status(&download.record, current) == status)
                .map(|download| download.control.clone())
                .collect::<Vec<_>>()
        };
        let warning = waiting
            .iter()
            .find_map(|download| queue::account_error(&download.record, current))?;
        let unbound = controls(queue::AccountStatus::Unbound);
        let different = controls(queue::AccountStatus::Different);
        let action = if !unbound.is_empty() {
            button(
                ctx,
                Icon::Ready,
                "Confirm current account",
                Message::BindAccounts(unbound),
            )
        } else if !different.is_empty() {
            button(
                ctx,
                Icon::Info,
                "Review account change",
                Message::RequestRebindAccounts(different),
            )
        } else {
            button(
                ctx,
                Icon::Settings,
                "Open Torbox settings",
                Message::OpenSettings("Integrations"),
            )
        };
        Some(split_row(dim(warning), action))
    }

    fn transfer_grid(
        &self,
        compact: bool,
        leading: Option<View>,
        name: View,
        progress: View,
        actions: View,
    ) -> View {
        let leading = leading.unwrap_or_else(View::empty);
        if compact {
            Grid::new()
                .columns([GridLength::Auto, GridLength::STAR, GridLength::Auto])
                .column_spacing(8.0)
                .children((
                    cell(0, leading),
                    cell(1, stack_spaced(6.0, vec![name, progress])),
                    cell(2, actions),
                ))
        } else {
            Grid::new()
                .columns([
                    GridLength::Auto,
                    GridLength::STAR,
                    GridLength::Pixel(290.0),
                    GridLength::Pixel(TRANSFER_ACTIONS),
                ])
                .column_spacing(12.0)
                .children((
                    cell(0, leading),
                    cell(1, name),
                    cell(2, progress),
                    cell(
                        3,
                        Border::new()
                            .horizontal_alignment(HorizontalAlignment::Right)
                            .content(actions),
                    ),
                ))
        }
    }

    /// Row of one file. A file outside of a pack has leading content.
    fn file_row(
        &self,
        ctx: &Ctx,
        download: &Download,
        compact: bool,
        leading: Option<View>,
    ) -> View {
        let single = leading.is_some();
        let progress = download.control.progress();
        let control = || download.control.clone();
        let allowed =
            queue::account_error(&download.record, self.torbox_fingerprint.as_deref()).is_none();
        let name = stack_spaced(
            1.0,
            vec![
                if single {
                    strong(&download.name)
                } else {
                    TextBlock::new().text(&download.name)
                }
                .max_lines(1)
                .text_trimming(TextTrimming::CharacterEllipsis)
                .tooltip(download.path.display().to_string()),
                middle_dim(match &progress.error {
                    Some(error) if progress.state == State::Failed => error.clone(),
                    _ => format!(
                        "{} of {}",
                        if progress.bytes == 0 {
                            "0 B".to_owned()
                        } else {
                            torrents::format_size(progress.bytes)
                        },
                        torrents::format_size(progress.total.unwrap_or(download.record.file.size))
                    ),
                })
                .font_size(12.0)
                .into(),
            ],
        );
        let bar = transfer_bar(
            transfer::describe(&progress),
            progress.percent(),
            progress.state,
        );
        let mut actions = Vec::new();
        match progress.state {
            State::Queued | State::Running => actions.push(icon_button(
                ctx,
                Icon::Pause,
                "Pause",
                true,
                Message::Pause(control()),
            )),
            State::Paused => actions.push(icon_button(
                ctx,
                Icon::Play,
                "Resume",
                allowed,
                Message::Resume(control()),
            )),
            State::Failed => actions.push(icon_button(
                ctx,
                Icon::Refresh,
                "Retry",
                allowed,
                Message::Retry(control()),
            )),
            State::Completed => actions.push(icon_button(
                ctx,
                Icon::Folder,
                "Open containing folder",
                true,
                Message::OpenDownloadFolder(control()),
            )),
            State::Cancelled => {}
        }
        if !matches!(progress.state, State::Completed | State::Cancelled) {
            actions.push(icon_button(
                ctx,
                Icon::Cancel,
                if progress.state == State::Failed {
                    "Remove"
                } else {
                    "Cancel"
                },
                true,
                Message::Cancel(control()),
            ));
        }
        let row = self.transfer_grid(compact, leading, name, bar, horizontal(0.0, actions));
        match self.account_notice(ctx, &[download]).filter(|_| single) {
            Some(notice) => stack_spaced(6.0, vec![row, notice]),
            None => row,
        }
    }

    fn pack_row(
        &self,
        ctx: &Ctx,
        pack: &queue::PackGroup,
        group: &[&Download],
        compact: bool,
        // Priority, whether something is dragged over it, and what it carries.
        (number, over, drag): (Option<usize>, bool, Option<String>),
    ) -> View {
        let snapshots = group
            .iter()
            .map(|download| download.control.progress())
            .collect::<Vec<_>>();
        let totals = queue::aggregate_pack(
            snapshots
                .iter()
                .zip(group.iter())
                .map(|(progress, download)| (progress, download.record.file.size)),
        );
        let controls = || {
            group
                .iter()
                .map(|download| download.control.clone())
                .collect::<Vec<_>>()
        };
        let expanded = self.expanded_packs.contains(&pack.id);
        let allowed = group.iter().all(|download| {
            !matches!(download.control.state(), State::Paused | State::Failed)
                || queue::account_error(&download.record, self.torbox_fingerprint.as_deref())
                    .is_none()
        });
        let mut summary = format!(
            "{} of {} files · {} of {}",
            totals.completed,
            group.len(),
            if totals.bytes == 0 {
                "0 B".to_owned()
            } else {
                torrents::format_size(totals.bytes)
            },
            totals
                .total
                .map(torrents::format_size)
                .unwrap_or_else(|| "unknown".into()),
        );
        if totals.failed > 0 {
            summary.push_str(&format!(" · {} failed", totals.failed));
        }
        let name = stack_spaced(
            1.0,
            vec![
                strong(&pack.name)
                    .max_lines(1)
                    .text_trimming(TextTrimming::CharacterEllipsis)
                    .tooltip(pack.folder.clone()),
                middle_dim(summary).font_size(12.0).into(),
            ],
        );
        let state = totals.state();
        let percent = totals
            .total
            .filter(|total| *total > 0)
            .map(|total| (totals.bytes as f64 / total as f64 * 100.0).min(100.0));
        let detail = snapshots
            .iter()
            .find(|progress| progress.state == State::Running && !progress.detail.is_empty())
            .map(|progress| progress.detail.clone())
            .unwrap_or_default();
        let overall = transfer::Progress {
            state,
            bytes: totals.bytes,
            total: totals.total,
            error: None,
            bytes_per_second: totals.bytes_per_second,
            eta_seconds: totals
                .total
                .filter(|_| totals.bytes_per_second > 0.0)
                .map(|total| total.saturating_sub(totals.bytes) as f64 / totals.bytes_per_second),
            detail: if totals.bytes_per_second > 0.0 {
                String::new()
            } else {
                detail
            },
        };
        let mut actions = Vec::new();
        match state {
            State::Running | State::Queued => actions.push(icon_button(
                ctx,
                Icon::Pause,
                "Pause",
                true,
                Message::PausePack(controls()),
            )),
            State::Paused => actions.push(icon_button(
                ctx,
                Icon::Play,
                "Resume",
                allowed,
                Message::ResumePack(controls()),
            )),
            State::Failed => actions.push(icon_button(
                ctx,
                Icon::Refresh,
                "Retry failed files",
                allowed,
                Message::RetryPack(controls()),
            )),
            State::Completed | State::Cancelled => {}
        }
        if totals.completed > 0 {
            actions.push(icon_button(
                ctx,
                Icon::Folder,
                "Open containing folder",
                true,
                Message::OpenPackFolder(pack.folder.clone()),
            ));
        }
        if !matches!(state, State::Completed | State::Cancelled) {
            actions.push(icon_button(
                ctx,
                Icon::Cancel,
                if state == State::Failed {
                    "Remove"
                } else {
                    "Cancel"
                },
                true,
                Message::CancelPack(controls()),
            ));
        }
        let header = self.transfer_grid(
            compact,
            Some(horizontal(
                4.0,
                vec![self.priority(number), expand_arrow(expanded, true)],
            )),
            name,
            transfer_bar(transfer::describe(&overall), percent, state),
            Border::new().width(TRANSFER_ACTIONS).content(View::empty()),
        );
        let mut content = vec![draggable_row(
            ctx,
            &pack.name,
            Message::TogglePack(pack.id.clone()),
            header,
            horizontal(0.0, actions),
            drag,
        )];
        let mut details = Vec::new();
        details.extend(self.account_notice(ctx, group));
        if expanded {
            for download in group {
                details.push(self.file_row(ctx, download, compact, None));
            }
        }
        if !details.is_empty() {
            content.push(
                Border::new()
                    .margin(Thickness::new(74.0, 0.0, 10.0, 8.0))
                    .content(stack_spaced(4.0, details)),
            );
        }
        bare_row_card(over, stack_spaced(0.0, content))
    }

    // ---------------------------------------------------------- Settings

    fn settings_page(&self, ctx: &Ctx) -> View {
        let tabs = SETTINGS_TABS.map(|(id, icon, text)| Tab {
            id,
            label: id.into(),
            name: format!("{id} settings"),
            icon,
            text,
        });
        let tabs = tab_bar(
            ctx,
            &tabs,
            self.settings_tab,
            self.content_width(),
            Message::SettingsTabSelected,
            None,
            self.is_dark,
            true,
        );
        let body = match self.settings_tab {
            "Search" => self.search_settings(ctx),
            "Customization" => self.customization_settings(ctx),
            "Integrations" => self.integration_settings(ctx),
            "Downloads" => self.download_settings(ctx),
            "Data" => self.data_settings(ctx),
            _ => self.general_settings(ctx),
        };
        let footer = Grid::new()
            .columns([GridLength::STAR, GridLength::Auto])
            .column_spacing(14.0)
            .children((
                Border::new()
                    .grid_column(0)
                    .horizontal_alignment(HorizontalAlignment::Right)
                    .vertical_alignment(VerticalAlignment::Center)
                    .content(dim(self.status.clone())),
                // Everything is saved by itself, typed values shortly after the
                // last key.
                Border::new().grid_column(1).content(View::empty()),
            ));
        stack(vec![
            page_header("Settings", ""),
            tabs,
            KeyedTab::wrap(self.settings_tab, body),
            footer,
        ])
    }

    fn general_settings(&self, ctx: &Ctx) -> View {
        columns(
            self.content_width(),
            2,
            vec![
                setting(
                    "Start with Windows",
                    "Open the app when you sign in.",
                    switch(
                        "Start with Windows",
                        self.start_with_windows,
                        ctx.callback(Message::SetStartWithWindows),
                    ),
                ),
                setting(
                    "Start minimized",
                    "In the tray if Minimize to tray is on.",
                    switch(
                        "Start minimized",
                        self.preferences.start_minimized,
                        ctx.callback(Message::SetStartMinimized),
                    ),
                ),
                setting(
                    "Close to tray",
                    "Keep running when the window is closed.",
                    switch(
                        "Close to tray",
                        self.preferences.close_to_tray,
                        ctx.callback(Message::SetCloseToTray),
                    ),
                ),
                setting(
                    "Minimize to tray",
                    "Hide the window when it is minimized.",
                    switch(
                        "Minimize to tray",
                        self.preferences.minimize_to_tray,
                        ctx.callback(Message::SetMinimizeToTray),
                    ),
                ),
                setting(
                    "Check for updates",
                    "Look for a new version when the app starts.",
                    switch(
                        "Check for updates",
                        self.preferences.check_updates,
                        ctx.callback(Message::SetCheckUpdates),
                    ),
                ),
                setting(
                    "Install updates automatically",
                    "Without asking, once no download is running.",
                    switch(
                        "Install updates automatically",
                        self.preferences.auto_update,
                        ctx.callback(Message::SetAutoUpdate),
                    ),
                ),
                self.update_setting(ctx),
            ],
        )
    }

    fn update_setting(&self, ctx: &Ctx) -> View {
        let note = if self.update_note.is_empty() {
            format!("Version {}", env!("CARGO_PKG_VERSION"))
        } else {
            format!(
                "Version {} · {}",
                env!("CARGO_PKG_VERSION"),
                self.update_note
            )
        };
        let action = match &self.update {
            Some(release) => command(
                ctx,
                Icon::Download,
                &format!("Install {}", release.version),
                Some(ButtonStyle::Accent),
                !self.update_busy,
                Message::InstallUpdate(true),
            ),
            None => command(
                ctx,
                Icon::Refresh,
                "Check now",
                None,
                !self.update_busy,
                Message::CheckUpdates,
            ),
        };
        setting("Updates", &note, action)
    }

    fn search_settings(&self, ctx: &Ctx) -> View {
        let current = self.preferences.search_delay_ms;
        let mut delays = SEARCH_DELAYS.to_vec();
        if !delays.contains(&current) {
            delays.push(current);
            delays.sort_unstable();
        }
        let selected = delays.iter().position(|value| *value == current);
        let names = delays
            .iter()
            .map(|value| format!("{value} ms"))
            .collect::<Vec<_>>();
        let cached = setting(
            "Torbox availability",
            "Mark torrents that Torbox already has.",
            switch(
                "Torbox availability",
                self.preferences.check_cached,
                ctx.callback(Message::SetCheckCached),
            ),
        );
        let delay = setting(
            "Search delay",
            "Pause after typing before the search starts.",
            ComboBox::new()
                .automation_name("Search delay")
                .width(CONTROL_WIDTH)
                .items_source(names)
                .selected_index(selected)
                .on_selection_changed(ctx.callback(move |index: Option<usize>| {
                    Message::SetSearchDelay(
                        index
                            .and_then(|index| delays.get(index).copied())
                            .unwrap_or(current),
                    )
                })),
        );
        let cards = settings::PROVIDERS
            .into_iter()
            .map(|(id, name, default_url)| {
                let url = self
                    .preferences
                    .providers
                    .get(id)
                    .and_then(|provider| provider.base_url.clone())
                    .unwrap_or_default();
                let (color, health) = if !self.preferences.provider_enabled(id) {
                    (GRAY, "Off".to_owned())
                } else if self.providers_checking {
                    (AMBER, "Checking…".to_owned())
                } else {
                    match self.provider_health.get(id) {
                        Some(state) => match (&state.error, state.millis) {
                            (Some(error), _) => (RED, error.clone()),
                            (None, Some(millis)) => (GREEN, format!("Online · {millis} ms")),
                            (None, None) => (GREEN, "Worked in the last search".to_owned()),
                        },
                        None => (GRAY, "Not checked yet".to_owned()),
                    }
                };
                let title = horizontal(
                    10.0,
                    vec![
                        source_icon(name),
                        strong(name)
                            .vertical_alignment(VerticalAlignment::Center)
                            .into(),
                        Border::new()
                            .width(8.0)
                            .height(8.0)
                            .corner_radius(4.0)
                            .background(color)
                            .vertical_alignment(VerticalAlignment::Center)
                            .automation_name(format!("{name} status: {health}"))
                            .content(View::empty())
                            .tooltip(health.clone()),
                    ],
                );
                let title = stack_spaced(
                    2.0,
                    vec![
                        title,
                        middle_dim(health.clone())
                            .font_size(12.0)
                            .tooltip(health)
                            .into(),
                    ],
                );
                card(stack_spaced(
                    8.0,
                    vec![
                        split_row(
                            title,
                            switch(
                                &format!("Enable {name}"),
                                self.preferences.provider_enabled(id),
                                ctx.callback(move |value| Message::ProviderEnabled(id, value)),
                            ),
                        ),
                        TextBox::new()
                            .automation_name(format!("{name} base URL"))
                            .placeholder_text(default_url)
                            .text(url)
                            .on_text_changed(
                                ctx.callback(move |value| Message::ProviderUrl(id, value)),
                            )
                            .into(),
                    ],
                ))
            })
            .collect();
        let excluded = setting(
            "Excluded words",
            "Hide results whose name has one of these words. Separate them with commas or semicolons.",
            TextBox::new()
                .automation_name("Excluded words")
                .width(CONTROL_WIDTH * 2.0)
                .placeholder_text("CAM, TS, screener")
                .text(&self.preferences.excluded_words)
                .on_text_changed(ctx.callback(Message::ExcludedWords)),
        );
        stack(vec![
            columns(self.content_width(), 2, vec![delay, cached]),
            excluded,
            split_row(
                section("Providers"),
                command(
                    ctx,
                    Icon::Refresh,
                    if self.providers_checking {
                        "Checking…"
                    } else {
                        "Check now"
                    },
                    None,
                    !self.providers_checking,
                    Message::CheckProviders,
                ),
            ),
            columns(self.content_width(), 3, cards),
        ])
    }

    fn customization_settings(&self, ctx: &Ctx) -> View {
        let modes = [
            ("light", "Light", Icon::Light, 30.0),
            ("system", "System", Icon::System, 46.0),
            ("dark", "Dark", Icon::Dark, 29.0),
        ]
        .map(|(id, label, icon, text)| Tab {
            id,
            label: label.into(),
            name: format!("{label} mode"),
            icon,
            text,
        });
        // As wide as its names need in the chosen font.
        let bar = 104.0 + layout::text_width(105.0) + 32.0;
        let appearance = Border::new().width(bar).content(tab_bar(
            ctx,
            &modes,
            &self.preferences.theme,
            bar,
            Message::SetTheme,
            None,
            self.is_dark,
            false,
        ));
        let fonts = &ltf_mediabox::fonts::FONTS;
        let selected = fonts
            .iter()
            .position(|font| font.id == self.preferences.font)
            .unwrap_or_default();
        // Filled by the framework, so every name is shown in its own font. The
        // box hides its own text, see vendor/windows-reactor; the app's font is
        // the chosen one.
        let font = Grid::new().width(CONTROL_WIDTH).children((
            ComboBox::new()
                .automation_id(format!("fonts-{selected}"))
                .automation_name("Font")
                .width(CONTROL_WIDTH)
                .on_selection_changed(ctx.callback(move |index: Option<usize>| {
                    index
                        .and_then(|index| fonts.get(index))
                        .map_or(Message::Nothing, |font| Message::SetFont(font.id))
                })),
            Border::new()
                .automation_id("overlay")
                .margin(Thickness::new(12.0, 0.0, 36.0, 0.0))
                .horizontal_alignment(HorizontalAlignment::Left)
                .vertical_alignment(VerticalAlignment::Center)
                .content(middle(fonts.get(selected).map_or("", |font| font.name))),
        ));
        let library = self.preferences.icon_pack.as_str();
        let both = icons::has_both_types(library);
        stack(vec![
            columns(
                self.content_width(),
                2,
                vec![
                    setting("Appearance", "", appearance),
                    setting("Font", "", font),
                    setting(
                        "Icon library",
                        "",
                        choice(
                            ctx,
                            "Icon library",
                            &icons::LIBRARIES,
                            library,
                            true,
                            Message::SetIconLibrary,
                        ),
                    ),
                    setting(
                        "Icon type",
                        "",
                        choice(
                            ctx,
                            "Icon type",
                            &icons::TYPES,
                            if both {
                                &self.preferences.icon_type
                            } else {
                                "outline"
                            },
                            both,
                            Message::SetIconType,
                        ),
                    ),
                ],
            ),
            self.accent_colors(ctx),
            self.tray_icons(ctx),
        ])
    }

    /// Card with a name and one button per choice, spread over the width.
    fn swatches(
        &self,
        ctx: &Ctx,
        title: &str,
        // Name, whether it is chosen, what it does, and its look.
        choices: Vec<(String, bool, Message, View)>,
    ) -> View {
        const NARROWEST: f64 = 44.0;
        // The same for all cards, so their buttons are in line.
        let most = settings::ACCENT_PRESETS.len() + 1;
        let name_width = layout::text_width(62.0);
        let width = self.content_width() - 42.0 - name_width - 24.0;
        let per_row = if width >= NARROWEST * most as f64 {
            most
        } else {
            most.div_ceil(2)
        };
        let rows = choices.len().div_ceil(per_row);
        let swatches = choices
            .into_iter()
            .enumerate()
            .map(|(index, (name, active, message, fill))| {
                // The ring lies on top, so the picture keeps its size.
                let ring = Border::new()
                    .automation_id("overlay")
                    .corner_radius(6.0)
                    .border_brush(ThemeBrush::PrimaryText)
                    .border_thickness(if active { 2.0 } else { 0.0 })
                    .content(View::empty());
                let button = Button::new()
                    .style(ButtonStyle::Subtle)
                    .automation_name(if active {
                        format!("{name}, selected")
                    } else {
                        name.clone()
                    })
                    .min_width(0.0)
                    .height(SWATCH)
                    .horizontal_alignment(HorizontalAlignment::Stretch)
                    .horizontal_content_alignment(HorizontalAlignment::Stretch)
                    .on_click(ctx.message(message))
                    .content(
                        Border::new()
                            // Covers the padding and border of the button.
                            .margin(Thickness::new(-12.0, -6.0, -12.0, -7.0))
                            .height(SWATCH)
                            .content(Grid::new().children((fill, ring))),
                    )
                    .tooltip(name);
                KeyedView::new(
                    index as u64,
                    Border::new()
                        .grid_column((index % per_row) as i32)
                        .grid_row((index / per_row) as i32)
                        .content(button),
                )
            })
            .collect::<Vec<_>>();
        let swatches = Grid::new()
            .columns(vec![GridLength::STAR; per_row])
            .rows(vec![GridLength::Auto; rows])
            .column_spacing(8.0)
            .row_spacing(8.0)
            .keyed_children(swatches);
        card(
            Grid::new()
                .columns([GridLength::Pixel(name_width), GridLength::STAR])
                .column_spacing(24.0)
                .children((
                    cell(0, middle(title)),
                    Border::new().grid_column(1).content(swatches),
                )),
        )
    }

    /// All accent colors and the custom one.
    fn accent_colors(&self, ctx: &Ctx) -> View {
        let current = configured_accent(&self.preferences);
        let mut custom = true;
        let mut choices = Vec::new();
        for (name, value) in settings::ACCENT_PRESETS {
            let (r, g, b) = AppSettings::parse_accent(value).unwrap_or_default();
            let color = Color::rgb(r, g, b);
            let active = color == current;
            custom &= !active;
            choices.push((
                name.to_owned(),
                active,
                Message::SetAccent(color),
                Border::new()
                    .corner_radius(6.0)
                    .background(color)
                    .content(View::empty()),
            ));
        }
        choices.push((
            "Custom color".into(),
            custom,
            Message::OpenColorPicker,
            Border::new().corner_radius(6.0).content(
                Image::new()
                    .source_data(EncodedImage::from_static(include_bytes!(
                        "../../assets/images/rainbow.png"
                    )))
                    .height(SWATCH)
                    .stretch(Stretch::Fill),
            ),
        ));
        self.swatches(ctx, "Accent", choices)
    }

    fn tray_icons(&self, ctx: &Ctx) -> View {
        let current = ltf_mediabox::tray_icons::find(&self.preferences.tray_icon).id;
        let choices = ltf_mediabox::tray_icons::TRAY_ICONS
            .iter()
            .map(|icon| {
                let picture = Image::new()
                    .source_data(EncodedImage::from_static(if self.is_dark {
                        icon.light
                    } else {
                        icon.dark
                    }))
                    .width(20.0)
                    .height(20.0)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .vertical_alignment(VerticalAlignment::Center);
                (
                    format!("{} tray icon", icon.name),
                    icon.id == current,
                    Message::SetTrayIcon(icon.id),
                    Border::new()
                        .corner_radius(6.0)
                        .background(ThemeBrush::CardBackground)
                        .content(picture),
                )
            })
            .collect();
        self.swatches(ctx, "Tray icon", choices)
    }

    /// One service: logo, name, result of the last test, and its fields.
    fn integration(
        &self,
        ctx: &Ctx,
        id: &'static str,
        logo: &'static [u8],
        fields: Vec<View>,
    ) -> View {
        let test = self
            .integration_tests
            .get(id)
            // A result only counts for the values it was made with.
            .filter(|test| test.tested == self.integration_values(id));
        let running = test.is_some_and(|test| test.result.is_none());
        let result = match test.and_then(|test| test.result.as_ref()) {
            Some(Ok(text)) => status_label(Icon::Ready, text, Tone::Success, self.is_dark),
            Some(Err(text)) => status_label(Icon::Cancel, text, Tone::Critical, self.is_dark),
            None if running => middle_dim("Testing…").into(),
            None => View::empty(),
        };
        let name = horizontal(
            10.0,
            vec![
                Image::new()
                    .source_data(EncodedImage::from_static(logo))
                    .width(24.0)
                    .height(24.0)
                    .vertical_alignment(VerticalAlignment::Center)
                    .into(),
                strong(id)
                    .vertical_alignment(VerticalAlignment::Center)
                    .into(),
                Border::new()
                    .margin(Thickness::new(6.0, 0.0, 0.0, 0.0))
                    .vertical_alignment(VerticalAlignment::Center)
                    .content(result),
            ],
        );
        let actions = vec![
            button(ctx, Icon::Info, "Instructions", Message::ShowHelp(Some(id))),
            Button::new()
                .automation_name(format!("Test {id}"))
                .on_click(ctx.message(Message::TestIntegration(id)))
                .content(horizontal(
                    8.0,
                    vec![small_icon(Icon::Test), middle("Test").into()],
                )),
        ];
        let mut rows = vec![split_row(name, horizontal(8.0, actions))];
        rows.extend(fields);
        card(stack(rows))
    }

    fn integration_settings(&self, ctx: &Ctx) -> View {
        let key = |name: &str, value: &str, changed: Callback<String>| {
            named(
                "API key",
                PasswordBox::new()
                    .automation_name(format!("{name} API key"))
                    .password(value)
                    .on_password_changed(changed),
            )
        };
        stack(vec![
            self.integration(
                ctx,
                "AniList",
                include_bytes!("../../assets/logos/anilist.png"),
                vec![columns(
                    self.content_width() - 42.0,
                    3,
                    vec![
                        named(
                            "Username",
                            TextBox::new()
                                .automation_name("AniList username")
                                .text(&self.preferences.anilist_username)
                                .on_text_changed(ctx.callback(Message::InputAnilistUsername)),
                        ),
                        named(
                            "Client ID",
                            TextBox::new()
                                .automation_name("AniList client ID")
                                .text(&self.anilist_client_id)
                                .on_text_changed(ctx.callback(Message::InputClientId)),
                        ),
                        named(
                            "Token",
                            PasswordBox::new()
                                .automation_name("AniList access token")
                                .password(&self.anilist_token)
                                .on_password_changed(ctx.callback(Message::InputAnilist)),
                        ),
                    ],
                )],
            ),
            self.integration(
                ctx,
                "Refract",
                include_bytes!("../../assets/logos/refract.png"),
                vec![
                    key(
                        "Refract",
                        &self.refract_key,
                        ctx.callback(Message::InputRefract),
                    ),
                    dim("Used for the Shows and Movies pages. Anime stay on AniList."),
                ],
            ),
            self.integration(
                ctx,
                "TheMovieDB",
                include_bytes!("../../assets/logos/tmdb.png"),
                vec![key(
                    "TheMovieDB",
                    &self.tmdb_key,
                    ctx.callback(Message::InputTmdb),
                )],
            ),
            self.integration(
                ctx,
                "Torbox",
                include_bytes!("../../assets/logos/torbox.png"),
                vec![key(
                    "Torbox",
                    &self.torbox_key,
                    ctx.callback(Message::InputKey),
                )],
            ),
        ])
    }

    fn download_settings(&self, ctx: &Ctx) -> View {
        let folder = field(
            "Destination folder",
            "",
            Grid::new()
                .columns([GridLength::STAR, GridLength::Auto])
                .column_spacing(8.0)
                .children((
                    TextBox::new()
                        .grid_column(0)
                        .automation_name("Destination folder")
                        .text(&self.folder)
                        .on_text_changed(ctx.callback(Message::InputFolder)),
                    Border::new().grid_column(1).content(button(
                        ctx,
                        Icon::Folder,
                        "Browse...",
                        Message::BrowseFolder,
                    )),
                )),
        );
        let cards = columns(
            self.content_width(),
            2,
            vec![
                setting(
                    "Concurrent downloads",
                    "Files at the same time (1 to 20).",
                    stepper(
                        ctx,
                        "concurrent downloads",
                        &self.concurrency,
                        ctx.callback(Message::InputConcurrency),
                        Message::StepConcurrency(-1),
                        Message::StepConcurrency(1),
                    ),
                ),
                setting(
                    "Torbox auto-sync",
                    "Seconds between refreshes (5 to 3600).",
                    stepper(
                        ctx,
                        "sync interval",
                        &self.sync_interval_input,
                        ctx.callback(Message::SyncInterval),
                        Message::StepSyncInterval(-1),
                        Message::StepSyncInterval(1),
                    ),
                ),
                setting(
                    "Resume on launch",
                    "Continue paused downloads when the app starts.",
                    switch(
                        "Resume on launch",
                        self.preferences.resume_on_launch,
                        ctx.callback(Message::SetResumeOnLaunch),
                    ),
                ),
                setting(
                    "Torbox deletion",
                    "When you delete a cloud item.",
                    choice(
                        ctx,
                        "Torbox deletion",
                        &[("ask", "Ask confirmation"), ("direct", "Delete directly")],
                        &self.preferences.delete_behavior,
                        true,
                        Message::DeleteBehavior,
                    ),
                ),
                setting(
                    "Magnet links",
                    "Open browser links with this app.",
                    Button::new()
                        .width(CONTROL_WIDTH)
                        .on_click(ctx.message(Message::RegisterMagnet))
                        .content(horizontal(
                            8.0,
                            vec![small_icon(Icon::Magnet), middle("Set as default").into()],
                        )),
                ),
            ],
        );
        stack(vec![folder, cards])
    }

    fn data_settings(&self, ctx: &Ctx) -> View {
        stack(vec![
            setting(
                "App data folder",
                "Preferences, encrypted keys, the download queue, and cached lists.",
                button(ctx, Icon::Folder, "Open folder", Message::OpenDataFolder),
            ),
            setting(
                "Cached data",
                "Removes search results and saved cloud lists. Your downloads are kept.",
                button(ctx, Icon::Delete, "Clear cache", Message::ClearCache),
            ),
            setting(
                "Export user data",
                "Settings, keys and tokens, and cached lists, in a file locked with a password.",
                button(ctx, Icon::Save, "Export", Message::ExportData),
            ),
            setting(
                "Import user data",
                "Replaces the current data with an exported file. The app restarts.",
                button(ctx, Icon::File, "Import", Message::ImportData),
            ),
            setting(
                "Reset settings",
                "Restores every preference to its default. API keys are kept.",
                button(ctx, Icon::Refresh, "Reset", Message::ResetPreferences),
            ),
        ])
    }

    // ----------------------------------------------------------- Dialogs

    fn export_dialog(&self, ctx: &Ctx) -> View {
        let password = &self.data_password;
        let confirm = &self.data_password_confirm;
        let different = !confirm.is_empty() && password != confirm;
        dialog(Dialog {
            open: self.export_dialog,
            title: "Export user data",
            width: 420.0,
            content: stack_spaced(
                12.0,
                vec![
                    label(
                        "The file includes your API keys and tokens, encrypted with this password. Without it, the file cannot be opened.",
                    ),
                    named(
                        "Password",
                        PasswordBox::new()
                            .automation_name("Export password")
                            .password(password)
                            .on_password_changed(ctx.callback(Message::DataPassword)),
                    ),
                    named(
                        "Confirm password",
                        PasswordBox::new()
                            .automation_name("Confirm export password")
                            .password(confirm)
                            .on_password_changed(ctx.callback(Message::DataPasswordConfirm)),
                    ),
                    if different {
                        middle_dim("The passwords do not match").into()
                    } else {
                        View::empty()
                    },
                ],
            ),
            primary: Some((
                Icon::Save,
                "Export",
                !password.is_empty() && password == confirm,
            )),
            close: "Cancel",
            closed: ctx.callback(Message::ExportDialogClosed),
        })
    }

    fn import_dialog(&self, ctx: &Ctx) -> View {
        let name = self
            .import_file
            .as_ref()
            .and_then(|file| file.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        dialog(Dialog {
            open: self.import_file.is_some(),
            title: "Import user data?",
            width: 420.0,
            content: stack_spaced(
                12.0,
                vec![
                    label(format!(
                        "Settings, keys, and tokens are replaced with those in “{name}”. The app restarts, and downloads in progress are paused."
                    )),
                    named(
                        "Password",
                        PasswordBox::new()
                            .automation_name("Import password")
                            .password(&self.data_password)
                            .on_password_changed(ctx.callback(Message::DataPassword)),
                    ),
                ],
            ),
            primary: Some((Icon::File, "Import", !self.data_password.is_empty())),
            close: "Cancel",
            closed: ctx.callback(Message::ImportDialogClosed),
        })
    }

    pub(super) fn dialogs(&self, ctx: &Ctx) -> Vec<View> {
        let delete_name = self
            .confirm_delete
            .as_ref()
            .and_then(|key| torbox::find_item(&self.cloud, key))
            .map(|item| item.name.clone())
            .unwrap_or_else(|| "this item".into());
        let selected = self.cloud_selection.len();
        vec![
            dialog(Dialog {
                open: self.confirm_delete.is_some(),
                title: "Confirm deletion",
                width: 400.0,
                content: label(format!(
                    "Delete “{delete_name}” from Torbox?\n\nThis operation cannot be undone."
                )),
                primary: Some((Icon::Delete, "Delete", true)),
                close: "Cancel",
                closed: ctx.callback(Message::DeleteDialogClosed),
            }),
            dialog(Dialog {
                open: self.confirm_delete_selected,
                title: "Delete selected",
                width: 400.0,
                content: label(format!(
                    "Delete {selected} item{} from Torbox?\n\nThis operation cannot be undone.",
                    if selected == 1 { "" } else { "s" }
                )),
                primary: Some((Icon::Delete, "Delete", true)),
                close: "Cancel",
                closed: ctx.callback(Message::DeleteSelectedDialogClosed),
            }),
            self.add_dialog(ctx),
            dialog(Dialog {
                open: self.confirm_remove.is_some(),
                title: "Remove from the list?",
                width: 420.0,
                content: label(match &self.confirm_remove {
                    Some(title) if title.kind == "Anime" => format!(
                        "Remove “{}” from AniList?\n\nIts progress and score on AniList are deleted too. This cannot be undone.",
                        title.title
                    ),
                    Some(title) => format!(
                        "Remove “{}” from Refract?\n\nIts watched episodes, rating, and review on Refract are deleted too. This cannot be undone.",
                        title.title
                    ),
                    None => String::new(),
                }),
                primary: Some((Icon::Delete, "Remove", true)),
                close: "Cancel",
                closed: ctx.callback(Message::RemoveDialogClosed),
            }),
            dialog(Dialog {
                open: self.confirm_reset_preferences,
                title: "Reset settings?",
                width: 400.0,
                content: label(
                    "All preferences will be restored to their defaults. This cannot be undone.",
                ),
                primary: Some((Icon::Refresh, "Reset", true)),
                close: "Cancel",
                closed: ctx.callback(Message::ResetDialogClosed),
            }),
            self.export_dialog(ctx),
            self.import_dialog(ctx),
            dialog(Dialog {
                open: !self.pending_rebind.is_empty(),
                title: "Use the current Torbox account?",
                width: 420.0,
                content: label(
                    "These downloads were created with a different Torbox key. Continue only if the current key belongs to the same account; otherwise a different file could be downloaded.",
                ),
                primary: Some((Icon::Ready, "Same account", true)),
                close: "Cancel",
                closed: ctx.callback(Message::RebindDialogClosed),
            }),
            self.anilist_help(ctx),
            self.tmdb_help(ctx),
            self.torbox_help(ctx),
            self.refract_help(ctx),
            View::component::<ColorPicker>(PickerInput {
                color: self.color_pick,
                closed: ctx.callback(Message::ColorPicked),
            }),
        ]
    }

    /// Dialog to add a magnet, torrent files, or a link to Torbox.
    fn add_dialog(&self, ctx: &Ctx) -> View {
        let form = &self.add;
        let mut fields = vec![self.torrent_drop(ctx)];
        // Chosen files are what is added, so the field steps aside.
        if form.files.is_empty() {
            fields.push(
                TextBox::new()
                    .automation_name("Magnets or links")
                    .placeholder_text("Magnets or links, one per line")
                    .accepts_return(true)
                    .text_wrapping(TextWrapping::Wrap)
                    .min_height(96.0)
                    .max_height(200.0)
                    .text(&form.link)
                    .on_text_changed(ctx.callback(Message::AddLink))
                    .into(),
            );
            fields.extend(self.link_note());
            fields.push(
                PasswordBox::new()
                    .automation_name("Link password")
                    .placeholder_text("Password (optional)")
                    // Magnets have no password.
                    .is_enabled(form.link.trim().is_empty() || form.has_web_link())
                    .password(&form.password)
                    .on_password_changed(ctx.callback(Message::AddPassword))
                    .into(),
            );
        }
        dialog(Dialog {
            open: form.open,
            title: "Add to Torbox",
            width: 480.0,
            content: stack_spaced(12.0, fields),
            primary: Some((Icon::Add, "Add", form.is_ready())),
            close: "Cancel",
            closed: ctx.callback(Message::AddClosed),
        })
    }

    /// What is wrong with the typed lines, or what Torbox can do with a
    /// single web link; nothing while all is fine.
    fn link_note(&self) -> Option<View> {
        let form = &self.add;
        let entries = form.entries();
        if let Some((line, reason)) = form.first_problem() {
            return Some(dim(if entries.len() == 1 {
                let mut reason = reason.to_owned();
                reason[..1].make_ascii_uppercase();
                reason
            } else {
                format!("Line {line}: {reason}")
            }));
        }
        // Sites that Torbox cannot use right now, for every web link.
        let down = entries
            .iter()
            .filter(|entry| !torbox::is_magnet_entry(entry))
            .filter_map(|entry| torbox::find_site(&self.sites, entry))
            .filter(|site| !site.available)
            .map(|site| site.name.clone())
            .collect::<std::collections::BTreeSet<_>>();
        if !down.is_empty() {
            let names = down.into_iter().collect::<Vec<_>>().join(", ");
            return Some(status_label(
                Icon::Cancel,
                &format!("{names}: not available on Torbox at the moment"),
                Tone::Critical,
                self.is_dark,
            ));
        }
        let [link] = entries.as_slice() else {
            return None;
        };
        if torbox::is_magnet_entry(link) {
            return None;
        }
        Some(match torbox::find_site(&self.sites, link) {
            Some(site) => status_label(
                Icon::Ready,
                &format!("{} is supported", site.name),
                Tone::Success,
                self.is_dark,
            ),
            None => dim("Not a listed site. Torbox treats it as a direct link to a file."),
        })
    }

    /// Field that takes dropped torrent files, with the files chosen so far.
    fn torrent_drop(&self, ctx: &Ctx) -> View {
        let form = &self.add;
        let action = DragDropAction::new(DragDropOperation::Copy).caption("Add torrent files");
        let zone = Border::new()
            .height(104.0)
            .corner_radius(8.0)
            .background(ThemeBrush::CardBackground)
            .border_brush(if form.drag {
                ThemeBrush::Accent
            } else {
                ThemeBrush::CardStroke
            })
            .border_thickness(if form.drag { 2.0 } else { 1.0 })
            .drop_policy(DragDropPolicy::new().storage_items(action))
            .on_drag_enter(ctx.callback(|_: DragKind| Message::AddDrag(true)))
            .on_drag_leave(ctx.message(Message::AddDrag(false)))
            .on_drop(ctx.callback(Message::AddDropped))
            .content(
                StackPanel::new()
                    .vertical_alignment(VerticalAlignment::Center)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .spacing(10.0)
                    .children((
                        middle_dim("Drop .torrent files here, or")
                            .horizontal_alignment(HorizontalAlignment::Center),
                        button(ctx, Icon::Folder, "Choose files", Message::PickTorrentFiles),
                    )),
            );
        let mut content = vec![zone];
        if !form.error.is_empty() {
            content.push(status_label(
                Icon::Cancel,
                &form.error,
                Tone::Critical,
                self.is_dark,
            ));
        }
        if !form.files.is_empty() {
            let files = form
                .files
                .iter()
                .map(|path| {
                    let name = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    Grid::new()
                        .columns([GridLength::Auto, GridLength::STAR, GridLength::Auto])
                        .column_spacing(8.0)
                        .children((
                            cell(0, small_icon(Icon::File)),
                            cell(1, middle(name.clone())),
                            cell(
                                2,
                                // Tooltips added to an open dialog end the app.
                                Button::new()
                                    .style(ButtonStyle::Subtle)
                                    .automation_name(format!("Remove {name}"))
                                    .width(ICON_BUTTON)
                                    .min_width(0.0)
                                    .min_height(0.0)
                                    .height(28.0)
                                    .on_click(ctx.message(Message::RemoveTorrentFile(path.clone())))
                                    .content(padded(0.0, small_icon(Icon::Cancel))),
                            ),
                        ))
                })
                .collect();
            content.push(
                ScrollViewer::new()
                    .max_height(112.0)
                    .content(stack_spaced(0.0, files)),
            );
        }
        stack(content)
    }

    /// Dialog with the steps to connect a service.
    fn help(&self, ctx: &Ctx, id: &'static str, title: &'static str, mut steps: Vec<View>) -> View {
        let open = self.help == Some(id);
        if open && !self.status.is_empty() {
            steps.push(dim(self.status.clone()));
        }
        dialog(Dialog {
            open,
            title,
            width: 460.0,
            content: stack(steps),
            primary: None,
            close: "Close",
            closed: ctx.callback(|_| Message::ShowHelp(None)),
        })
    }

    fn tmdb_help(&self, ctx: &Ctx) -> View {
        let steps = vec![
            label("An API key is free and needed for series and movies."),
            label("1. Create an account or sign in, then open the API page of your account."),
            button(
                ctx,
                Icon::External,
                "Open TheMovieDB API page",
                Message::OpenSite("https://www.themoviedb.org/settings/api"),
            ),
            label("2. Request a key for personal use and fill in the form."),
            label(
                "3. Copy the value named API Key, not the longer API Read Access Token, into the API key field and select Save.",
            ),
        ];
        self.help(ctx, "TheMovieDB", "Connect TheMovieDB", steps)
    }

    fn refract_help(&self, ctx: &Ctx) -> View {
        let steps = vec![
            label("A personal key lets the app read and change your Refract library."),
            label(
                "1. In the Refract app, open Integrations, then Access and connected apps, and create a key.",
            ),
            label(
                "2. Give it the profile and library permissions, reading and writing. An expiry is optional.",
            ),
            label("3. Paste the key, shown only once, into the API key field and select Save."),
            button(
                ctx,
                Icon::External,
                "Open Refract",
                Message::OpenSite("https://getrefract.app"),
            ),
        ];
        self.help(ctx, "Refract", "Connect Refract", steps)
    }

    fn torbox_help(&self, ctx: &Ctx) -> View {
        let steps = vec![
            label("An API key is needed to add torrents to your account and to download from it."),
            label("1. Sign in to Torbox and open the settings of your account."),
            button(
                ctx,
                Icon::External,
                "Open Torbox settings page",
                Message::OpenSite("https://torbox.app/settings"),
            ),
            label("2. Find the API key there and copy it."),
            label("3. Paste it into the API key field and select Save."),
        ];
        self.help(ctx, "Torbox", "Connect Torbox", steps)
    }

    fn anilist_help(&self, ctx: &Ctx) -> View {
        let steps = vec![
            label(
                "A username is enough to see a public list. For a private list, and to change the status of an anime:",
            ),
            label(
                "1. Create an application in the AniList developer settings, with the redirect URL below.",
            ),
            horizontal(
                8.0,
                vec![
                    button(
                        ctx,
                        Icon::External,
                        "Open AniList developer settings",
                        Message::OpenSite("https://anilist.co/settings/developer"),
                    ),
                    button(
                        ctx,
                        Icon::Copy,
                        "Copy redirect URL",
                        Message::CopyAniListRedirect,
                    ),
                ],
            ),
            label(
                "2. Enter the client ID of that application in Settings, then approve access in the browser.",
            ),
            button(
                ctx,
                Icon::External,
                "Connect AniList",
                Message::OpenAniListAuth,
            ),
            label("3. Paste the token shown there into the Token field and select Save."),
        ];
        self.help(ctx, "AniList", "Connect AniList", steps)
    }
}

/// Remounts the settings body when the tab changes, so a field never shows
/// the value of another tab's field.
struct KeyedTab;
impl KeyedTab {
    fn wrap(tab: &'static str, body: View) -> View {
        StackPanel::new().keyed_children([KeyedView::new(tab, body)])
    }
}

fn transfer_bar(text: String, percent: Option<f64>, state: State) -> View {
    stack_spaced(
        6.0,
        vec![
            middle_dim(text).font_size(12.0).into(),
            ProgressBar::new()
                .minimum(0.0)
                .maximum(100.0)
                .value(if state == State::Completed {
                    100.0
                } else {
                    percent.unwrap_or(0.0)
                })
                .is_indeterminate(percent.is_none() && state == State::Running)
                .show_paused(state == State::Paused)
                .show_error(state == State::Failed)
                .into(),
        ],
    )
}

/// Size of a torrent; one only estimated from a single file of a pack says so.
fn torrent_size(torrent: &Torrent) -> View {
    match torrent.estimate {
        Some((file, episodes)) => middle_dim(format!("≈ {}", torrents::format_size(torrent.size)))
            .horizontal_alignment(HorizontalAlignment::Right)
            .tooltip(format!(
                "Estimate: {} × {episodes} episodes",
                torrents::format_size(file)
            )),
        None => middle_dim(torrents::format_size(torrent.size))
            .horizontal_alignment(HorizontalAlignment::Right)
            .into(),
    }
}
