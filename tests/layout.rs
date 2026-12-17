use ltf_mediabox::layout::{compact_cloud_layout, content_width, poster_layout};

#[test]
fn cloud_cards_switch_to_compact_layout_when_space_is_limited() {
    assert!(compact_cloud_layout(639.0));
    assert!(!compact_cloud_layout(640.0));
    assert!(compact_cloud_layout(f64::NAN));
}

#[test]
fn poster_space_excludes_inline_pane_and_both_content_margins() {
    assert_eq!(content_width(700.0, true), 396.0);
    assert_eq!(content_width(700.0, false), 588.0);
}

#[test]
fn poster_grid_distributes_available_width() {
    let narrow = poster_layout(500.0);
    let wide = poster_layout(1000.0);
    assert!(wide.columns > narrow.columns);
    assert!((wide.columns as f64 * wide.cell_width - 1000.0).abs() < 0.01);
    assert!((narrow.columns as f64 * narrow.cell_width - 500.0).abs() < 0.01);
}

#[test]
fn poster_grid_handles_invalid_width() {
    assert_eq!(poster_layout(f64::NAN).columns, 1);
    assert_eq!(poster_layout(0.0).columns, 1);
}

#[test]
fn popular_sections_only_show_complete_rows() {
    use ltf_mediabox::layout::full_row_count;
    assert_eq!(full_row_count(30, 7, 2), 14);
    assert_eq!(full_row_count(20, 12, 2), 12);
    assert_eq!(full_row_count(3, 7, 2), 3);
    assert_eq!(full_row_count(0, 7, 2), 0);
}

#[test]
fn size_column_width_follows_the_text() {
    use ltf_mediabox::layout::size_text_width;
    // Measured on screen: 47.5, 51, and 53.5.
    assert!((size_text_width("11.43 GB") - 47.5).abs() <= 2.0);
    assert!((size_text_width("69.35 GB") - 51.0).abs() <= 2.0);
    assert!((size_text_width("87.59 MB") - 53.5).abs() <= 2.0);
}

#[test]
fn only_rows_near_the_visible_part_exist() {
    use ltf_mediabox::layout::rows_near;
    // At the top, in the middle, and after the list became shorter.
    assert_eq!(rows_near(0.0, 800.0, 400.0, 240.0, 100), 0..10);
    let middle = rows_near(12_000.0, 800.0, 400.0, 240.0, 100);
    assert!(middle.contains(&48) && middle.contains(&53) && middle.len() < 20);
    let end = rows_near(50_000.0, 800.0, 400.0, 240.0, 10);
    assert!(end.start <= 6 && end.end == 10);
    assert_eq!(rows_near(500.0, 800.0, 400.0, 240.0, 0), 0..0);
}
