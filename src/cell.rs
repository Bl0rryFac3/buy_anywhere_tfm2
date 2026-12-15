pub fn style(
    fill: &str,
    text: &str,
    stroke: u32,
    hover_line: &str,
    hover_text: &str,
    size: u32,
) -> String {
    // `size` and `align_x` are restated rather than left to the `.ui`, because a
    // property write replaces the block it names: a `label` carrying only a
    // colour would drop the alignment the layout gives these cells.
    let pair = |image_key: &str, label_key: &str| {
        format!(
            "{image_key}: {{ color: {fill}; back_color: {fill}; stroke: {stroke}; \
             rounding: Uniform {{ rounding: 6; }} \
             hover: {{ color: {hover_line}; back_color: {fill}; }} }} \
             {label_key}: {{ size: {size}; align_x: Center; align_y: Center; fit_width: true; color: {text}; \
             hover: {{ color: {hover_text}; }} }}"
        )
    };
    format!(
        "{} {}",
        pair("image", "label"),
        pair("selected_image", "selected_label")
    )
}
