use chrono::{Local, TimeZone};

const DISPLAY_FORMAT: &str = "%Y/%m/%d %H:%M:%S";

pub fn format_epoch_seconds(value: Option<i64>) -> String {
    let Some(value) = value else {
        return "-".to_string();
    };

    Local
        .timestamp_opt(value, 0)
        .single()
        .map(|datetime| datetime.format(DISPLAY_FORMAT).to_string())
        .unwrap_or_else(|| value.to_string())
}

pub fn format_now() -> String {
    Local::now().format(DISPLAY_FORMAT).to_string()
}
