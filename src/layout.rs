#[derive(Debug, Clone, Copy)]
pub struct PosterLayout {
    pub columns: usize,
    pub cell_width: f64,
}

pub const OPEN_NAVIGATION_WIDTH: f64 = 240.0;
pub const CLOSED_NAVIGATION_WIDTH: f64 = 48.0;
pub const CONTENT_PADDING: f64 = 32.0;

/// Width of text in the chosen font compared with Segoe UI, in thousandths.
static TEXT_SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1000);

pub fn set_text_scale(scale: f64) {
    TEXT_SCALE.store(
        (scale * 1000.0) as u32,
        std::sync::atomic::Ordering::Relaxed,
    );
}

/// Adapt a text width measured in Segoe UI to the chosen font.
pub fn text_width(width: f64) -> f64 {
    let scale = TEXT_SCALE.load(std::sync::atomic::Ordering::Relaxed);
    (width * f64::from(scale) / 1000.0).ceil()
}

pub fn compact_cloud_layout(content_width: f64) -> bool {
    !content_width.is_finite() || content_width < 640.0
}

pub fn content_width(window_width: f64, pane_open: bool) -> f64 {
    let pane = if pane_open {
        OPEN_NAVIGATION_WIDTH
    } else {
        CLOSED_NAVIGATION_WIDTH
    };
    (window_width - pane - CONTENT_PADDING * 2.0).max(112.0)
}

/// Width of a size such as "11.43 GB" in 13 point Segoe UI Variable. Columns
/// made as wide as their widest value keep the same visible gap everywhere.
pub fn size_text_width(text: &str) -> f64 {
    text_width(
        text.chars()
            .map(|character| match character {
                '1' => 5.3,
                '0'..='9' => 7.0,
                '.' => 3.0,
                ' ' => 3.5,
                'M' => 11.5,
                '—' => 13.0,
                _ => 8.5,
            })
            .sum::<f64>(),
    )
}

/// Number of titles that fill `rows` complete rows, so a section never ends
/// with a partly empty row when enough titles are available.
pub fn full_row_count(available: usize, columns: usize, rows: usize) -> usize {
    let columns = columns.max(1);
    if available < columns {
        return available;
    }
    (available / columns).min(rows.max(1)) * columns
}

/// Rows of a long grid that have to exist: the visible ones and enough around
/// them for fast scrolling. `above` is the most that can precede the grid.
pub fn rows_near(
    offset: f64,
    viewport: f64,
    above: f64,
    row_height: f64,
    rows: usize,
) -> std::ops::Range<usize> {
    let margin = viewport + 600.0;
    // The list can have become shorter since it was scrolled.
    let offset = offset.min((rows as f64 * row_height + above - viewport).max(0.0));
    let first = ((offset - above - margin).max(0.0) / row_height).floor() as usize;
    let last = ((offset + viewport + margin) / row_height).ceil() as usize;
    first.min(rows)..last.min(rows)
}

pub fn poster_layout(width: f64) -> PosterLayout {
    let width = if width.is_finite() && width > 0.0 {
        width
    } else {
        176.0
    };
    let columns = ((width / 150.0).floor() as usize).max(1);
    PosterLayout {
        columns,
        cell_width: width / columns as f64,
    }
}
