//! The Catalog module's models.

mod category;
mod product;

pub use category::*;
pub use product::*;

/// Capitalizes each word, so factory names read like real ones ("Kopi Gayo").
fn title_case(words: &str) -> String {
    words
        .split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}
