//! Application features. Each module holds everything one feature owns, such as its
//! data and business rules, for the pages in `app` to use.

pub mod current_user;
pub mod member;
pub mod product;
pub mod project;
pub mod time_entry;
pub mod todo;

/// Prepares a typed number for parsing: trims it, turns the full-width characters of
/// Japanese input into ASCII, and drops thousands separators.
fn normalize_number(input: &str) -> String {
    input
        .trim()
        .chars()
        .map(|c| match c {
            '０'..='９' | '：' | '．' | '，' | '－' => {
                char::from_u32(u32::from(c) - 0xFEE0).unwrap_or(c)
            }
            _ => c,
        })
        .filter(|c| *c != ',')
        .collect()
}
