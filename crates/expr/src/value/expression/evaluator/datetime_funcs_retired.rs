//! The clock of `strftime()` without a time.

/// `time(NULL)` via `std::time::SystemTime`.
pub(super) fn datetime_now() -> i64 {
    match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    }
}
