pub mod access_tokens;
pub mod accounts;
pub mod auth;
pub mod budgets;
pub mod categories;
pub mod data;
pub mod features;
pub mod forecast;
pub mod ignore_rules;
pub mod import;
pub mod import_profiles;
pub mod monthly_operations;
pub mod operations;
pub mod summary;
pub mod transfer_rules;
pub mod users;

use crate::{
    domain::budget::LabelPattern,
    error::{AppError, AppResult},
};

/// `value` trimmed, `BadRequest` naming `field` unless 1 to `max_len` characters remain.
fn trimmed_text(value: &str, field: &str, max_len: usize) -> AppResult<String> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > max_len {
        return Err(AppError::BadRequest(format!(
            "{field} must be 1 to {max_len} characters"
        )));
    }
    Ok(value.to_string())
}

/// A rule's label pattern with its value trimmed, `BadRequest` unless 1 to `max_len`
/// characters remain.
fn trimmed_label_pattern(pattern: LabelPattern, max_len: usize) -> AppResult<LabelPattern> {
    let trim = |value: String| trimmed_text(&value, "pattern value", max_len);
    Ok(match pattern {
        LabelPattern::StartsWith(v) => LabelPattern::StartsWith(trim(v)?),
        LabelPattern::EndsWith(v) => LabelPattern::EndsWith(trim(v)?),
        LabelPattern::Contains(v) => LabelPattern::Contains(trim(v)?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_the_surrounding_whitespace() {
        let result = trimmed_text("  Groceries \t", "name", 50);

        assert_eq!(result.unwrap(), "Groceries");
    }

    #[test]
    fn accepts_exactly_the_maximum_length_in_characters() {
        let value = "é".repeat(5);

        let result = trimmed_text(&value, "name", 5);

        assert_eq!(result.unwrap(), value);
    }

    #[test]
    fn rejects_a_blank_value_naming_the_field() {
        let result = trimmed_text("   ", "name", 50);

        assert!(
            matches!(result, Err(AppError::BadRequest(msg)) if msg == "name must be 1 to 50 characters")
        );
    }

    #[test]
    fn rejects_a_value_longer_than_the_maximum_once_trimmed() {
        let result = trimmed_text(&format!(" {} ", "x".repeat(6)), "pattern value", 5);

        assert!(
            matches!(result, Err(AppError::BadRequest(msg)) if msg == "pattern value must be 1 to 5 characters")
        );
    }

    #[test]
    fn trims_the_value_of_a_label_pattern() {
        let result = trimmed_label_pattern(LabelPattern::Contains(" CB ".to_string()), 10);

        assert_eq!(result.unwrap(), LabelPattern::Contains("CB".to_string()));
    }
}
