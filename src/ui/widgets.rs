//! Small building blocks shared by every page.

use super::{
    MediaBox, Message,
    icons::{self, Icon},
};
use ltf_mediabox::layout;
use windows_reactor::*;

pub type Ctx = ViewContext<MediaBox>;

pub const GREEN: Color = Color::rgb(46, 160, 87);
pub const RED: Color = Color::rgb(224, 72, 72);
pub const GRAY: Color = Color::rgb(140, 146, 156);
pub const AMBER: Color = Color::rgb(230, 165, 40);

/// Opacity of secondary text, matching the Fluent secondary text ramp.
const DIM: f64 = 0.72;

/// WinUI's built-in button padding, which cannot be overridden per control.
const BUTTON_PADDING: [f64; 4] = [11.0, 5.0, 11.0, 6.0];

/// Place button content with an exact, even padding by offsetting the
/// built-in one.
pub fn padded(padding: f64, content: impl Into<View>) -> View {
    padded_xy(padding, padding, content)
}

pub fn padded_xy(horizontal: f64, vertical: f64, content: impl Into<View>) -> View {
    let [left, top, right, bottom] = BUTTON_PADDING;
    Border::new()
        .margin(Thickness::new(
            horizontal - left,
            vertical - top,
            horizontal - right,
            vertical - bottom,
        ))
        .content(content)
}

/// Width of an icon-only button. The symbol inside keeps 10 free on each side,
/// so buttons placed without spacing show symbols `ROW_GAP` apart.
pub const ICON_BUTTON: f64 = 32.0;
/// Visible distance between all elements at the end of a list row.
pub const ROW_GAP: f64 = 20.0;

/// Horizontal and vertical padding of a list row.
pub const ROW_PADDING: [f64; 2] = [10.0, 7.0];

/// A list row that reacts to clicks on its whole surface. `actions` lie on top
/// at the right edge; the content must leave that space free. They are part of
/// the row, so it stays highlighted while the pointer is on them.
pub fn click_row(ctx: &Ctx, name: &str, msg: Message, content: View, actions: View) -> View {
    draggable_row(ctx, name, msg, content, actions, None)
}

/// `click_row` that can be dragged and then carries this text.
pub fn draggable_row(
    ctx: &Ctx,
    name: &str,
    msg: Message,
    content: View,
    actions: View,
    text: Option<String>,
) -> View {
    let [horizontal, vertical] = ROW_PADDING;
    let mut row = Button::new();
    if let Some(text) = text {
        // See vendor/windows-reactor.
        row = row.automation_id(format!("drag-{text}"));
    }
    row.style(ButtonStyle::Subtle)
        .automation_name(name)
        .min_height(46.0)
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .horizontal_content_alignment(HorizontalAlignment::Stretch)
        .on_click(ctx.message(msg))
        .content(padded_xy(
            horizontal,
            vertical,
            with_actions(content, actions),
        ))
}

fn with_actions(content: View, actions: View) -> View {
    Grid::new().children((
        content,
        Border::new()
            .horizontal_alignment(HorizontalAlignment::Right)
            .vertical_alignment(VerticalAlignment::Center)
            // Makes up for the border of the surrounding button.
            .margin(Thickness::new(0.0, 0.0, -1.0, 0.0))
            .content(actions),
    ))
}

/// Arrow that shows whether a row is expanded.
pub fn expand_arrow(expanded: bool, enabled: bool) -> View {
    Border::new()
        .width(24.0)
        .opacity(if enabled { 1.0 } else { 0.3 })
        .content(sized_icon(
            if expanded {
                Icon::Collapse
            } else {
                Icon::Expand
            },
            icons::arrow_size(),
        ))
}

/// Accent style for the active choice, otherwise the standard button look.
pub fn accent_if(active: bool) -> Option<ButtonStyle> {
    active.then_some(ButtonStyle::Accent)
}

pub fn button(ctx: &Ctx, icon: Icon, label: &str, msg: Message) -> View {
    command(ctx, icon, label, None, true, msg)
}

/// Button with an icon and a label.
pub fn command(
    ctx: &Ctx,
    icon: Icon,
    label: &str,
    style: Option<ButtonStyle>,
    enabled: bool,
    msg: Message,
) -> View {
    Button::new()
        .style(style)
        .is_enabled(enabled)
        .automation_name(label)
        .on_click(ctx.message(msg))
        .content(
            StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(8.0)
                .children((small_icon(icon), middle(label))),
        )
}

/// Icon-only button. The label is used as tooltip and accessible name.
pub fn icon_button(ctx: &Ctx, icon: Icon, label: &str, enabled: bool, msg: Message) -> View {
    icon_button_sized(ctx, icon, label, enabled, 34.0, msg)
}

pub fn icon_button_sized(
    ctx: &Ctx,
    icon: Icon,
    label: &str,
    enabled: bool,
    height: f64,
    msg: Message,
) -> View {
    Button::new()
        .style(ButtonStyle::Subtle)
        .is_enabled(enabled)
        .automation_name(label)
        .width(ICON_BUTTON)
        .min_width(0.0)
        .min_height(0.0)
        .height(height)
        .on_click(ctx.message(msg))
        .content(padded(0.0, small_icon(icon)))
        .tooltip(label)
}

/// Icon-only button for use beside a `tab_bar`, in the same frame, so both have
/// the same height. Unlike a tab it fills the frame, also while hovered.
pub fn bar_button(ctx: &Ctx, icon: Icon, label: &str, enabled: bool, msg: Message) -> View {
    let inner = BAR_HEIGHT - 2.0;
    bar_frame(
        0.0,
        Button::new()
            .style(ButtonStyle::Subtle)
            .is_enabled(enabled)
            .automation_name(label)
            .width(inner)
            .min_width(0.0)
            .height(inner)
            .on_click(ctx.message(msg))
            .content(padded(0.0, small_icon(icon)))
            .tooltip(label),
    )
}

fn bar_frame(inset: f64, content: impl Into<View>) -> View {
    Border::new()
        .background(ThemeBrush::CardBackground)
        .border_brush(ThemeBrush::CardStroke)
        .border_thickness(1.0)
        .corner_radius(7.0)
        .padding(inset)
        .content(content)
}

pub fn small_icon(icon: Icon) -> View {
    sized_icon(icon, 16.0)
}

pub fn sized_icon(icon: Icon, size: f64) -> View {
    icon_box(size, icon.view())
}

fn icon_box(size: f64, icon: View) -> View {
    Viewbox::new()
        .width(size)
        .height(size)
        .vertical_alignment(VerticalAlignment::Center)
        .slots([SlotView::new(ViewboxSlot::Child, icon)])
}

pub fn label(text: impl Into<String>) -> View {
    TextBlock::new()
        .text(text)
        .text_wrapping(TextWrapping::Wrap)
        .into()
}

pub fn dim(text: impl Into<String>) -> View {
    TextBlock::new()
        .text(text)
        .font_size(13.0)
        .opacity(DIM)
        .text_wrapping(TextWrapping::Wrap)
        .into()
}

/// Text box with a search icon at its start.
pub fn search_field(
    placeholder: &str,
    text: &str,
    changed: Callback<String>,
    width: Option<f64>,
) -> View {
    let field = Grid::new().children((
        TextBox::new()
            .automation_id("icon-field")
            .placeholder_text(placeholder)
            .text(text)
            .on_text_changed(changed),
        Border::new()
            .automation_id("overlay")
            .margin(Thickness::new(12.0, 0.0, 0.0, 0.0))
            .opacity(DIM)
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Center)
            .content(small_icon(Icon::Search)),
    ));
    match width {
        Some(width) => Border::new()
            .width(width)
            .horizontal_alignment(HorizontalAlignment::Left)
            .content(field),
        None => field,
    }
}

/// Single line of text, vertically centred in its row.
pub fn middle(text: impl Into<String>) -> TextBlock {
    TextBlock::new()
        .text(text)
        .max_lines(1)
        .text_trimming(TextTrimming::CharacterEllipsis)
        .vertical_alignment(VerticalAlignment::Center)
}

pub fn middle_dim(text: impl Into<String>) -> TextBlock {
    middle(text).font_size(13.0).opacity(DIM)
}

pub fn section(text: impl Into<String>) -> View {
    TextBlock::new()
        .text(text)
        .font_size(20.0)
        .font_weight(FontWeight::SEMI_BOLD)
        .margin(Thickness::new(0.0, 8.0, 0.0, 0.0))
        .into()
}

pub fn strong(text: impl Into<String>) -> TextBlock {
    TextBlock::new()
        .text(text)
        .font_weight(FontWeight::SEMI_BOLD)
}

/// Page title with the page's current activity on the same line. It always
/// has the same shape, so inputs below it keep their focus.
pub fn page_header(title: &str, status: &str) -> View {
    Grid::new()
        .columns([GridLength::Auto, GridLength::STAR])
        .column_spacing(20.0)
        .children((
            TextBlock::new()
                .grid_column(0)
                .text(title)
                .font_size(28.0)
                .font_weight(FontWeight::SEMI_BOLD),
            TextBlock::new()
                .grid_column(1)
                .text(status)
                .font_size(13.0)
                .opacity(DIM)
                .text_wrapping(TextWrapping::Wrap)
                .max_lines(2)
                .text_trimming(TextTrimming::CharacterEllipsis)
                .horizontal_alignment(HorizontalAlignment::Right)
                .vertical_alignment(VerticalAlignment::Center),
        ))
}

pub fn cell(column: i32, content: impl Into<View>) -> View {
    Border::new()
        .grid_column(column)
        .vertical_alignment(VerticalAlignment::Center)
        .content(content)
}

fn surface(padding: Thickness, content: View) -> View {
    Border::new()
        .background(ThemeBrush::CardBackground)
        .border_brush(ThemeBrush::CardStroke)
        .border_thickness(1.0)
        .corner_radius(8.0)
        .padding(padding)
        .content(content)
}

pub fn card(content: View) -> View {
    surface(Thickness::xy(20.0, 16.0), content)
}

/// Compact card used for one row of a list.
pub fn row_card(selected: bool, content: View) -> View {
    let [horizontal, vertical] = ROW_PADDING;
    bare_row_card(
        selected,
        Border::new()
            .margin(Thickness::xy(horizontal, vertical))
            .content(content),
    )
}

/// Row card without padding, for a `click_row` that fills it completely.
pub fn bare_row_card(selected: bool, content: View) -> View {
    let border = if selected {
        ThemeBrush::Accent
    } else {
        ThemeBrush::CardStroke
    };
    Border::new()
        .background(ThemeBrush::CardBackground)
        .border_brush(border)
        .border_thickness(1.0)
        .corner_radius(6.0)
        .content(content)
}

/// Card whose rows reach its edges, for tables.
pub fn table_card(content: View) -> View {
    surface(Thickness::uniform(0.0), content)
}

/// Table line that is highlighted under the pointer and can be clicked on its
/// whole surface.
pub fn table_line(
    ctx: &Ctx,
    name: &str,
    click: Message,
    selected: Option<Color>,
    content: View,
    actions: View,
) -> View {
    // Distance from the card edge to the highlight. The columns still line up
    // with the table header, which has a padding of 16 and 8.
    const INSET: f64 = 4.0;
    let [left, _, right, _] = BUTTON_PADDING;
    let marker = Border::new()
        .automation_id("overlay")
        .width(3.0)
        .height(16.0)
        .corner_radius(2.0)
        .horizontal_alignment(HorizontalAlignment::Left)
        .vertical_alignment(VerticalAlignment::Center)
        .background(selected.unwrap_or(Color::transparent()))
        .content(View::empty());
    Border::new()
        .margin(Thickness::xy(INSET, 1.0))
        .corner_radius(4.0)
        .background(selected.map_or(Color::transparent(), |color| {
            Color::argb(40, color.r, color.g, color.b)
        }))
        .content(
            Grid::new().children((
                Button::new()
                    .style(ButtonStyle::Subtle)
                    .automation_name(name)
                    .height(38.0)
                    .horizontal_alignment(HorizontalAlignment::Stretch)
                    .horizontal_content_alignment(HorizontalAlignment::Stretch)
                    .on_click(ctx.message(click))
                    .content(
                        Border::new()
                            // The button border takes one more on each side.
                            .margin(Thickness::new(
                                16.0 - INSET - left - 1.0,
                                -4.0,
                                8.0 - INSET - right - 1.0,
                                -4.0,
                            ))
                            .content(with_actions(content, actions)),
                    ),
                marker,
            )),
        )
}

/// One choice of a `tab_bar`.
pub struct Tab {
    pub id: &'static str,
    pub label: String,
    /// Name read by screen readers.
    pub name: String,
    pub icon: Icon,
    /// Width of the label in the standard font size.
    pub text: f64,
}

/// Display name of an AniList status.
pub fn list_status(status: &str) -> &str {
    match status {
        "PLANNING" => "Planning",
        "CURRENT" => "Watching",
        "PAUSED" => "Paused",
        "REPEATING" => "Rewatching",
        "COMPLETED" => "Completed",
        "DROPPED" => "Dropped",
        // The same names as on AniList.
        "planned" => "Planning",
        "in_progress" => "Watching",
        "up_to_date" => "Up to date",
        "completed" => "Completed",
        "on_hold" => "Paused",
        "dropped" => "Dropped",
        other => other,
    }
}

/// Lets the tabs take something that is dragged onto them.
pub struct TabDrop {
    pub text: &'static str,
    /// Tab under the dragged item.
    pub hover: Option<&'static str>,
    pub accepts: fn(&'static str) -> bool,
}

/// Space between the frame of a `tab_bar` and its tabs.
const BAR_INSET: f64 = 3.0;
/// Height of the tabs.
const BAR_CONTENT: f64 = 32.0;
/// Height of a `tab_bar` with its frame.
pub const BAR_HEIGHT: f64 = BAR_CONTENT + (BAR_INSET + 1.0) * 2.0;

/// Joined bar with one tab per choice, as wide as the page. The tabs share the
/// width by the length of their names. Without enough room for symbol and name
/// only the name is shown, then only the symbol.
pub fn tab_bar(
    ctx: &Ctx,
    tabs: &[Tab],
    selected: &str,
    width: f64,
    message: fn(&'static str) -> Message,
    drop: Option<TabDrop>,
    dark: bool,
    // Equally wide tabs instead of ones that follow the length of their names.
    equal: bool,
) -> View {
    const SYMBOL: f64 = 16.0;
    const GAP: f64 = 7.0;
    // Least free space at each side of a tab's content, with the button border.
    const SIDE: f64 = 8.0;
    let text = |tab: &Tab| layout::text_width(tab.text);
    let count = tabs.len() as f64;
    let names = if equal {
        tabs.iter().map(text).fold(0.0, f64::max) * count
    } else {
        tabs.iter().map(text).sum::<f64>()
    };
    let room = width - (BAR_INSET + 1.0) * 2.0 - count * SIDE * 2.0;
    let with_names = room >= names;
    let with_symbols = !with_names || room >= names + count * (SYMBOL + GAP);
    let columns = tabs.iter().map(|tab| {
        GridLength::Star(if with_names && !equal {
            text(tab) + SYMBOL + GAP + SIDE * 2.0
        } else {
            1.0
        })
    });
    let cells = tabs.iter().enumerate().map(|(index, tab)| {
        let id = tab.id;
        let active = id == selected;
        let mut parts = Vec::new();
        if with_symbols {
            // A new symbol for each state: an existing one keeps its color when
            // style and theme change together.
            parts.push(
                StackPanel::new()
                    .vertical_alignment(VerticalAlignment::Center)
                    .keyed_children([KeyedView::new(
                        u64::from(active) * 2 + u64::from(dark),
                        small_icon(tab.icon),
                    )]),
            );
        }
        if with_names {
            parts.push(middle(tab.label.clone()).into());
        }
        let button = Button::new()
            .style(if active {
                ButtonStyle::Accent
            } else {
                ButtonStyle::Subtle
            })
            .automation_name(format!(
                "{}{}",
                tab.name,
                if active { ", selected" } else { "" }
            ))
            .min_width(0.0)
            .height(BAR_CONTENT)
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .horizontal_content_alignment(HorizontalAlignment::Stretch)
            .on_click(ctx.message(message(id)))
            .content(padded(
                0.0,
                Border::new()
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .content(horizontal(GAP, parts)),
            ));
        let mut cell = Border::new().grid_column(index as i32).corner_radius(4.0);
        if let Some(drop) = drop.as_ref().filter(|drop| (drop.accepts)(id)) {
            let action = DragDropAction::new(DragDropOperation::Move).caption(format!(
                "{} {}",
                drop.text,
                list_status(id)
            ));
            cell = cell
                .background(if drop.hover == Some(id) {
                    Brush::Theme(ThemeBrush::Accent)
                } else {
                    Brush::Solid(Color::transparent())
                })
                .drop_policy(DragDropPolicy::new().text(action))
                .on_drag_enter(ctx.callback(move |_: DragKind| Message::DragOverTab(id, true)))
                .on_drag_leave(ctx.message(Message::DragOverTab(id, false)))
                .on_drop(ctx.callback(move |data| Message::DropOnTab(id, data)));
        }
        KeyedView::new(
            id,
            if with_names {
                cell.content(button)
            } else {
                cell.content(button.tooltip(tab.label.clone()))
            },
        )
    });
    bar_frame(
        BAR_INSET,
        Grid::new().columns(columns).keyed_children(cells),
    )
}

/// Small on/off button for a filter.
pub fn chip(name: &str, description: &str, active: bool, changed: Callback<bool>) -> View {
    ToggleButton::new()
        .automation_name(format!("Filter {name}"))
        .min_width(0.0)
        // Same height as the command buttons beside it.
        .height(32.0)
        .is_checked(active)
        .on_is_checked_changed(changed)
        .content(
            TextBlock::new()
                .text(name)
                .font_size(12.0)
                .font_weight(FontWeight::SEMI_BOLD),
        )
        .tooltip(description)
}

pub fn table_row(last: bool, content: View) -> View {
    Border::new()
        .border_brush(ThemeBrush::CardStroke)
        .border_thickness(Thickness::new(0.0, 0.0, 0.0, if last { 0.0 } else { 1.0 }))
        .padding(Thickness::new(16.0, 3.0, 8.0, 3.0))
        .content(content)
}

/// Meaning of a status, shown in the colors Windows uses for it.
#[derive(Clone, Copy)]
pub enum Tone {
    Success,
    Attention,
    Critical,
    Neutral,
}

impl Tone {
    /// Fluent system fill color for the theme on screen.
    fn color(self, dark: bool) -> Color {
        match (self, dark) {
            (Self::Success, true) => Color::rgb(108, 203, 95),
            (Self::Success, false) => Color::rgb(15, 123, 15),
            (Self::Attention, true) => Color::rgb(96, 205, 255),
            (Self::Attention, false) => Color::rgb(0, 95, 183),
            (Self::Critical, true) => Color::rgb(255, 153, 164),
            (Self::Critical, false) => Color::rgb(196, 43, 28),
            (Self::Neutral, true) => Color::rgb(160, 160, 160),
            (Self::Neutral, false) => Color::rgb(110, 110, 110),
        }
    }
}

/// Status as in Windows itself: a small colored symbol and plain text.
pub fn status_label(icon: Icon, text: &str, tone: Tone, dark: bool) -> View {
    horizontal(
        6.0,
        vec![
            icon_box(14.0, icon.colored(tone.color(dark))),
            middle_dim(text).into(),
        ],
    )
}

pub fn stack_spaced(spacing: f64, items: Vec<View>) -> View {
    StackPanel::new().spacing(spacing).keyed_children(
        items
            .into_iter()
            .enumerate()
            .map(|(index, item)| KeyedView::new(index as u64, item)),
    )
}

pub fn stack(items: Vec<View>) -> View {
    stack_spaced(10.0, items)
}

pub fn horizontal(spacing: f64, items: Vec<View>) -> View {
    StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(spacing)
        .keyed_children(
            items
                .into_iter()
                .enumerate()
                .map(|(index, item)| KeyedView::new(index as u64, item)),
        )
}

/// Distance between a `tab_bar` and the button beside it. Their borders blend in
/// with the page, so this looks like the 8 between other buttons.
pub const BAR_GAP: f64 = 6.0;

/// A `tab_bar` that fills the row and a `bar_button` at its right edge.
pub fn bar_row(bar: View, button: View) -> View {
    Grid::new()
        .columns([GridLength::STAR, GridLength::Auto])
        .column_spacing(BAR_GAP)
        .children((cell(0, bar), cell(1, button)))
}

/// Leading content that fills the row and actions kept at its right edge.
pub fn split_row(left: View, right: View) -> View {
    Grid::new()
        .columns([GridLength::STAR, GridLength::Auto])
        .column_spacing(12.0)
        .children((cell(0, left), cell(1, right)))
}

/// Number of cards side by side in `columns`.
pub fn column_count(width: f64, most: usize) -> usize {
    const NARROWEST: f64 = 290.0;
    ((width / NARROWEST) as usize).clamp(1, most)
}

/// Cards side by side in up to `most` columns, as many as there is room for.
pub fn columns(width: f64, most: usize, items: Vec<View>) -> View {
    let count = column_count(width, most);
    if count == 1 {
        return stack(items);
    }
    let mut rows = Vec::new();
    let mut items = items.into_iter().peekable();
    while items.peek().is_some() {
        let cells = items.by_ref().take(count).enumerate().map(|(index, item)| {
            KeyedView::new(
                index as u64,
                Border::new().grid_column(index as i32).content(item),
            )
        });
        rows.push(
            Grid::new()
                .columns(vec![GridLength::STAR; count])
                .column_spacing(10.0)
                .keyed_children(cells.collect::<Vec<_>>()),
        );
    }
    stack(rows)
}

/// Common width of the controls at the right side of settings cards.
pub const CONTROL_WIDTH: f64 = 190.0;

/// List to choose one of several named values.
pub fn choice(
    ctx: &Ctx,
    name: &str,
    options: &[(&'static str, &'static str)],
    selected: &str,
    enabled: bool,
    message: fn(&'static str) -> Message,
) -> View {
    let ids = options.iter().map(|(id, _)| *id).collect::<Vec<_>>();
    ComboBox::new()
        .automation_name(name)
        .width(CONTROL_WIDTH)
        .is_enabled(enabled)
        .items_source(options.iter().map(|(_, name)| *name).collect::<Vec<_>>())
        .selected_index(ids.iter().position(|id| *id == selected))
        .on_selection_changed(ctx.callback(move |index: Option<usize>| {
            index
                .and_then(|index| ids.get(index).copied())
                .map_or(Message::Nothing, message)
        }))
        .into()
}

/// Card with a name and a control. All have the height of the tallest control.
pub fn setting_row(name: View, control: View) -> View {
    card(
        Border::new()
            .min_height(BAR_HEIGHT)
            .content(split_row(name, control)),
    )
}

/// Windows settings style row: description on the left, control on the right.
pub fn setting(title: &str, description: &str, control: impl Into<View>) -> View {
    let mut text: Vec<View> = vec![TextBlock::new().text(title).into()];
    if !description.is_empty() {
        text.push(dim(description));
    }
    setting_row(stack_spaced(2.0, text), control.into())
}

/// Settings card with a full width field below its title.
pub fn field(title: &str, description: &str, control: impl Into<View>) -> View {
    let mut items: Vec<View> = vec![TextBlock::new().text(title).into()];
    if !description.is_empty() {
        items.push(dim(description));
    }
    items.push(control.into());
    card(stack_spaced(6.0, items))
}

pub fn switch(name: &str, value: bool, callback: Callback<bool>) -> View {
    ToggleSwitch::new()
        .automation_name(name)
        .min_width(0.0)
        .is_on(value)
        .on_toggled(callback)
        .into()
}

/// Number in one joined box between a minus and a plus button.
pub fn stepper(
    ctx: &Ctx,
    name: &str,
    value: &str,
    changed: Callback<String>,
    decrease: Message,
    increase: Message,
) -> View {
    let step = |column: i32, icon: Icon, label: String, message: Message| {
        Border::new().grid_column(column).content(
            Button::new()
                .style(ButtonStyle::Subtle)
                .automation_name(label)
                .width(40.0)
                .min_width(0.0)
                .height(30.0)
                .on_click(ctx.message(message))
                .content(padded(0.0, small_icon(icon))),
        )
    };
    Border::new()
        .width(CONTROL_WIDTH)
        .background(ThemeBrush::CardBackground)
        .border_brush(ThemeBrush::CardStroke)
        .border_thickness(1.0)
        .corner_radius(4.0)
        .content(
            Grid::new()
                .columns([GridLength::Auto, GridLength::STAR, GridLength::Auto])
                .children((
                    step(0, Icon::Minus, format!("Decrease {name}"), decrease),
                    Border::new()
                        .grid_column(1)
                        .vertical_alignment(VerticalAlignment::Center)
                        .content(
                            TextBox::new()
                                // Without a box of its own, see vendor/windows-reactor.
                                .automation_id("plain-")
                                // Wrapping fields have no button to clear them.
                                .text_wrapping(TextWrapping::Wrap)
                                .automation_name(name)
                                .min_width(0.0)
                                .min_height(0.0)
                                .vertical_alignment(VerticalAlignment::Center)
                                .background(Color::transparent())
                                .border_thickness(0.0)
                                .text(value)
                                .on_text_changed(changed),
                        ),
                    step(2, Icon::Add, format!("Increase {name}"), increase),
                )),
        )
}

/// Input with its name above it.
pub fn named(name: &str, control: impl Into<View>) -> View {
    stack_spaced(4.0, vec![middle_dim(name).into(), control.into()])
}

pub fn empty_state(title: &str, description: &str, action: Option<View>) -> View {
    let mut items: Vec<View> = vec![
        strong(title)
            .font_size(16.0)
            .horizontal_alignment(HorizontalAlignment::Center)
            .into(),
        TextBlock::new()
            .text(description)
            .opacity(DIM)
            .text_wrapping(TextWrapping::Wrap)
            .horizontal_alignment(HorizontalAlignment::Center)
            .into(),
    ];
    if let Some(action) = action {
        items.push(
            Border::new()
                .horizontal_alignment(HorizontalAlignment::Center)
                .margin(Thickness::new(0.0, 6.0, 0.0, 0.0))
                .content(action),
        );
    }
    surface(Thickness::xy(20.0, 32.0), stack_spaced(6.0, items))
}

/// Friendly page without content: a large symbol, two texts, and what to do.
pub fn blank_page(
    icon: Icon,
    accent: Color,
    title: &str,
    description: &str,
    height: f64,
    actions: Vec<View>,
) -> View {
    let symbol = Border::new()
        .width(96.0)
        .height(96.0)
        .corner_radius(48.0)
        .background(Color::argb(34, accent.r, accent.g, accent.b))
        .horizontal_alignment(HorizontalAlignment::Center)
        .content(
            Border::new()
                .horizontal_alignment(HorizontalAlignment::Center)
                .vertical_alignment(VerticalAlignment::Center)
                .content(icon_box(40.0, icon.colored(accent))),
        );
    let centred = |content: View| -> View {
        Border::new()
            .horizontal_alignment(HorizontalAlignment::Center)
            .content(content)
    };
    Border::new().min_height(height).content(
        StackPanel::new()
            .vertical_alignment(VerticalAlignment::Center)
            .spacing(8.0)
            .children((
                symbol,
                centred(
                    strong(title)
                        .font_size(20.0)
                        .margin(Thickness::new(0.0, 12.0, 0.0, 0.0))
                        .into(),
                ),
                centred(
                    TextBlock::new()
                        .text(description)
                        .opacity(DIM)
                        .text_wrapping(TextWrapping::Wrap)
                        .into(),
                ),
                Border::new()
                    .margin(Thickness::new(0.0, 12.0, 0.0, 0.0))
                    .content(centred(horizontal(8.0, actions))),
            )),
    )
}

pub fn loading(text: &str) -> View {
    horizontal(
        12.0,
        vec![
            ProgressRing::new()
                .width(20.0)
                .height(20.0)
                .is_indeterminate(true)
                .is_active(true)
                .into(),
            middle_dim(text).into(),
        ],
    )
}

/// Provider logo. Merged results list every provider in the tooltip.
pub fn source_icon(source: &str) -> View {
    let bytes: Option<&'static [u8]> = match source {
        "AnimeTosho" => Some(include_bytes!("../../assets/sources/animetosho.png")),
        "BitSearch" => Some(include_bytes!("../../assets/sources/bitsearch.png")),
        "BTDigg" => Some(include_bytes!("../../assets/sources/btdigg.png")),
        "EZTV" => Some(include_bytes!("../../assets/sources/eztv.png")),
        "FitGirl" => Some(include_bytes!("../../assets/sources/fitgirl.png")),
        "Il Corsaro Viola" => Some(include_bytes!("../../assets/sources/icv.png")),
        "Knaben" => Some(include_bytes!("../../assets/sources/knaben.png")),
        "LimeTorrents" => Some(include_bytes!("../../assets/sources/limetorrents.png")),
        "Nyaa" => Some(include_bytes!("../../assets/sources/nyaa.png")),
        "SeaDex" => Some(include_bytes!("../../assets/sources/seadex.png")),
        "SubsPlease" => Some(include_bytes!("../../assets/sources/subsplease.png")),
        "TorrentDownloads" => Some(include_bytes!("../../assets/sources/torrentdownloads.png")),
        "TorrentGalaxy" => Some(include_bytes!("../../assets/sources/torrentgalaxy.png")),
        "Torrentio" => Some(include_bytes!("../../assets/sources/torrentio.png")),
        "TPB" => Some(include_bytes!("../../assets/sources/tpb.png")),
        "YTS" => Some(include_bytes!("../../assets/sources/yts.png")),
        _ => None,
    };
    match bytes {
        Some(bytes) => Image::new()
            .source_data(EncodedImage::from_static(bytes))
            .width(16.0)
            .height(16.0)
            .vertical_alignment(VerticalAlignment::Center)
            .into(),
        None => small_icon(Icon::Globe),
    }
}

/// Dialog whose buttons carry icons, which the built-in ones cannot. The
/// framework also closes it by a click outside of it. `closed`
/// must accept a second call, as the dialog reports every way it was closed.
pub struct Dialog {
    pub open: bool,
    pub title: &'static str,
    pub width: f64,
    pub content: View,
    /// Icon, label, and whether it can be used.
    pub primary: Option<(Icon, &'static str, bool)>,
    pub close: &'static str,
    pub closed: Callback<ContentDialogResult>,
}

pub fn dialog(dialog: Dialog) -> View {
    let closed = dialog.closed;
    let action = |column: i32, icon: Icon, label: &str, primary: bool, enabled: bool| {
        Border::new().grid_column(column).content(
            Button::new()
                .style(accent_if(primary))
                .is_enabled(enabled)
                .automation_name(label)
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .on_click({
                    let closed = closed.clone();
                    Callback::new(move |()| {
                        let _ = closed.call(if primary {
                            ContentDialogResult::Primary
                        } else {
                            ContentDialogResult::None
                        });
                    })
                })
                .content(horizontal(
                    8.0,
                    vec![small_icon(icon), middle(label).into()],
                )),
        )
    };
    let primary = dialog
        .primary
        .map_or_else(View::empty, |(icon, label, enabled)| {
            action(0, icon, label, true, enabled)
        });
    let buttons = Grid::new()
        .columns([GridLength::STAR, GridLength::STAR])
        .column_spacing(8.0)
        .children((primary, action(1, Icon::Cancel, dialog.close, false, true)));
    ContentDialog::new()
        .is_open(dialog.open)
        .title(dialog.title)
        .on_closed(closed.clone())
        .content(
            Border::new()
                .width(dialog.width)
                .content(stack_spaced(24.0, vec![dialog.content, buttons])),
        )
}
