use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub fn truncate_display(value: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }

    let width = UnicodeWidthStr::width(value);
    if width <= max_width {
        return value.to_string();
    }

    if max_width == 1 {
        return "…".to_string();
    }

    let mut output = String::new();
    let mut current_width = 0;
    let ellipsis_width = UnicodeWidthChar::width('…').unwrap_or(1);
    let limit = max_width.saturating_sub(ellipsis_width);

    for ch in value.chars() {
        let ch_width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if current_width + ch_width > limit {
            break;
        }
        output.push(ch);
        current_width += ch_width;
    }

    output.push('…');
    output
}

pub fn pad_display_end(value: &str, width: usize) -> String {
    let truncated = truncate_display(value, width);
    let current_width = UnicodeWidthStr::width(truncated.as_str());
    format!(
        "{truncated}{}",
        " ".repeat(width.saturating_sub(current_width))
    )
}

pub fn pad_display_start(value: &str, width: usize) -> String {
    let truncated = truncate_display(value, width);
    let current_width = UnicodeWidthStr::width(truncated.as_str());
    format!(
        "{}{truncated}",
        " ".repeat(width.saturating_sub(current_width))
    )
}
