//! Slugs made from names.

const MAX_LEN: usize = 40;

/// A slug for `name`: lowercase letters, digits and single dashes, starting
/// with a letter, 2 to 40 characters. A name with nothing usable gives
/// `fallback`.
pub(super) fn from_name(name: &str, fallback: &str) -> String {
    let mut slug = String::new();
    for c in name.trim().chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let trimmed = slug.trim_matches('-').trim_start_matches(|c: char| c.is_ascii_digit());
    let cut: String = trimmed.trim_matches('-').chars().take(MAX_LEN).collect();
    let cut = cut.trim_end_matches('-');
    match cut.len() {
        0 => fallback.to_owned(),
        1 => format!("{fallback}-{cut}"),
        _ => cut.to_owned(),
    }
}

/// `base`, then `base-2`, `base-3` and so on, each within the length limit.
pub(super) fn candidates(base: &str) -> impl Iterator<Item = String> + '_ {
    std::iter::once(base.to_owned()).chain((2..).map(move |n| {
        let suffix = format!("-{n}");
        let room = MAX_LEN.saturating_sub(suffix.len());
        let head: String = base.chars().take(room).collect();
        format!("{}{suffix}", head.trim_end_matches('-'))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validate::{FieldErrors, check_slug};

    fn valid(slug: &str) -> bool {
        let mut errors = FieldErrors::default();
        check_slug(&mut errors, "slug", slug);
        errors.is_empty()
    }

    #[test]
    fn names_become_slugs() {
        assert_eq!(from_name("Acme Inc.", "workspace"), "acme-inc");
        assert_eq!(from_name("  --Hello,   World!-- ", "workspace"), "hello-world");
        assert_eq!(from_name("42 Things", "workspace"), "things");
        assert_eq!(from_name("日本語", "workspace"), "workspace");
        assert_eq!(from_name("x", "project"), "project-x");
        assert_eq!(from_name("", "project"), "project");
    }

    #[test]
    fn slugs_are_valid_and_bounded() {
        let long = "a".repeat(100);
        let slug = from_name(&long, "workspace");
        assert_eq!(slug.len(), 40, "cut at 40");
        for name in ["Acme", "a-b", &long, "Q", "Ünï"] {
            assert!(valid(&from_name(name, "workspace")), "{name}");
        }
    }

    #[test]
    fn candidates_add_a_counter_within_the_limit() {
        let got: Vec<_> = candidates("acme").take(3).collect();
        assert_eq!(got, ["acme", "acme-2", "acme-3"]);
        let long = "a".repeat(40);
        let second = candidates(&long).nth(1).unwrap();
        assert_eq!(second.len(), 40, "stays at the limit");
        assert!(second.ends_with("-2"), "{second}");
    }
}
