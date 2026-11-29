use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set_english(value: bool) {
    ENGLISH.store(value, Ordering::Relaxed);
}

pub fn is_english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// Строка интерфейса на текущем языке.
pub fn t(ru: &'static str, en: &'static str) -> &'static str {
    if is_english() {
        en
    } else {
        ru
    }
}

/// Строка с подстановками на текущем языке.
pub fn s(ru: String, en: String) -> String {
    if is_english() {
        en
    } else {
        ru
    }
}
