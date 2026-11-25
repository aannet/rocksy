//! The name rules of the file operations ("Names" and "Extensions" in
//! `docs/specs/tree-operations.md`). The interface implements the same rules
//! (`app/ui/src/names.ts`); both play `app/testdata/name_cases.json`.
//!
//! The rules do not depend on the platform: a vault must stay valid on
//! Windows and in Obsidian whatever machine runs the code.

use crate::error::{ApiError, ErrorCode, Result};

/// Longest full name (stem plus extension), in UTF-16 code units.
pub const MAX_NAME_UNITS: usize = 255;

/// Extension of a new note, dot included.
pub(super) const NOTE_EXTENSION: &str = ".md";

const FORBIDDEN: [char; 9] = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
const LINK_CHARS: [char; 4] = ['#', '^', '[', ']'];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Folder,
}

/// The first rule a name breaks, in the order the rules are checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameReason {
    Empty,
    TooLong,
    Control,
    ForbiddenChar,
    LinkChar,
    LeadingDot,
    EdgeSpace,
    TrailingDot,
    Reserved,
}

impl NameReason {
    /// Identifier shared with the interface and the case file.
    pub fn as_str(self) -> &'static str {
        match self {
            NameReason::Empty => "empty",
            NameReason::TooLong => "too_long",
            NameReason::Control => "control",
            NameReason::ForbiddenChar => "forbidden_char",
            NameReason::LinkChar => "link_char",
            NameReason::LeadingDot => "leading_dot",
            NameReason::EdgeSpace => "edge_space",
            NameReason::TrailingDot => "trailing_dot",
            NameReason::Reserved => "reserved",
        }
    }
}

fn units(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Windows device names, on the part before the first `.`.
fn is_reserved(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or("").trim_end_matches(' ').to_ascii_uppercase();
    if matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") {
        return true;
    }
    let Some(port) = base.strip_prefix("COM").or_else(|| base.strip_prefix("LPT")) else {
        return false;
    };
    let mut chars = port.chars();
    matches!((chars.next(), chars.next()), (Some('0'..='9' | '¹' | '²' | '³'), None))
}

/// The rules applied to `name`; the length is that of `name` plus
/// `extension_units`.
fn check(name: &str, extension_units: usize) -> std::result::Result<(), NameReason> {
    if name.is_empty() {
        Err(NameReason::Empty)
    } else if units(name) + extension_units > MAX_NAME_UNITS {
        Err(NameReason::TooLong)
    } else if name.chars().any(char::is_control) {
        // `char::is_control` is exactly U+0000..U+001F and U+007F..U+009F.
        Err(NameReason::Control)
    } else if name.contains(FORBIDDEN) {
        Err(NameReason::ForbiddenChar)
    } else if name.contains(LINK_CHARS) {
        Err(NameReason::LinkChar)
    } else if name.starts_with('.') {
        Err(NameReason::LeadingDot)
    } else if name.starts_with(char::is_whitespace) || name.ends_with(char::is_whitespace) {
        Err(NameReason::EdgeSpace)
    } else if name.ends_with('.') {
        Err(NameReason::TrailingDot)
    } else if is_reserved(name) {
        Err(NameReason::Reserved)
    } else {
        Ok(())
    }
}

/// Checks what the user typed: the stem of a note (`.md` is counted in the
/// length), or the whole name of a folder. The name is used exactly as given:
/// nothing is trimmed or normalised.
pub fn validate_name(name: &str, kind: EntryKind) -> std::result::Result<(), NameReason> {
    match kind {
        EntryKind::File => check(name, units(NOTE_EXTENSION)),
        EntryKind::Folder => check(name, 0),
    }
}

/// `name` split before its extension, the dot staying with the extension.
/// The dot that opens a name starts no extension.
pub(super) fn split_extension(name: &str) -> (&str, Option<&str>) {
    match name.rfind('.') {
        Some(dot) if dot > 0 => (&name[..dot], Some(&name[dot..])),
        _ => (name, None),
    }
}

/// Checks the full name of an existing file kept or given by a rename, a move
/// or a copy: the stem follows the rules, and so does the whole name (an
/// extension must not bring in a forbidden character or a trailing dot).
pub(super) fn validate_file_name(full: &str) -> std::result::Result<(), NameReason> {
    let (stem, extension) = split_extension(full);
    check(stem, extension.map_or(0, units))?;
    check(full, 0)
}

/// Checks the name of an entry inside a folder being copied. The copy creates
/// it again as it is, so only what would not give that very entry is refused: a
/// reserved name, a character Windows forbids, a trailing dot or space (which
/// Windows drops: another entry would be read or created), a name too long. A
/// name that only breaks links (`#^[]`) or starts with a space is carried.
pub(super) fn validate_carried_name(name: &str) -> std::result::Result<(), NameReason> {
    if name.is_empty() {
        Err(NameReason::Empty)
    } else if units(name) > MAX_NAME_UNITS {
        Err(NameReason::TooLong)
    } else if name.chars().any(char::is_control) {
        Err(NameReason::Control)
    } else if name.contains(FORBIDDEN) {
        Err(NameReason::ForbiddenChar)
    } else if name.ends_with(char::is_whitespace) {
        Err(NameReason::EdgeSpace)
    } else if name.ends_with('.') {
        Err(NameReason::TrailingDot)
    } else if is_reserved(name) {
        Err(NameReason::Reserved)
    } else {
        Ok(())
    }
}

pub(super) fn name_error(name: &str, reason: NameReason) -> ApiError {
    ApiError::invalid(format!("invalid name ({}): {}", reason.as_str(), name.escape_debug()))
        .with_code(ErrorCode::InvalidName)
}

/// A rename never changes an extension: the text after the last dot (when that
/// dot is not the first character) must be the same, byte for byte, and a name
/// without one keeps none.
///
/// Errors: `invalid` (`invalid_name`).
pub fn check_extension_kept(old_name: &str, new_name: &str) -> Result<()> {
    if split_extension(old_name).1 == split_extension(new_name).1 {
        Ok(())
    } else {
        Err(ApiError::invalid(format!(
            "the extension cannot change: {} to {}",
            old_name.escape_debug(),
            new_name.escape_debug()
        ))
        .with_code(ErrorCode::InvalidName))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    struct Case {
        name: String,
        kind: String,
        ok: bool,
        reason: Option<String>,
    }

    #[test]
    fn shared_name_cases() {
        let cases: Vec<Case> =
            serde_json::from_str(include_str!("../../../../testdata/name_cases.json")).unwrap();
        assert!(cases.len() >= 60, "case file looks truncated: {}", cases.len());
        for c in cases {
            let kind = match c.kind.as_str() {
                "file" => EntryKind::File,
                "folder" => EntryKind::Folder,
                other => panic!("unknown kind {other}"),
            };
            let got = validate_name(&c.name, kind);
            assert_eq!(got.is_ok(), c.ok, "{:?} ({})", c.name, c.kind);
            assert_eq!(got.err().map(NameReason::as_str), c.reason.as_deref(), "{:?} ({})", c.name, c.kind);
        }
    }

    #[test]
    fn whole_file_names_cannot_hide_behind_the_extension() {
        for name in ["photo.png", "README", "archive.tar.gz", "a.canvas"] {
            assert_eq!(validate_file_name(name), Ok(()), "{name}");
        }
        for (name, reason) in [
            ("a.", NameReason::TrailingDot),
            ("a.md ", NameReason::EdgeSpace),
            ("a .md", NameReason::EdgeSpace),
            ("a..md", NameReason::TrailingDot),
            (".md", NameReason::LeadingDot),
            (".obsidian", NameReason::LeadingDot),
            ("a.m:d", NameReason::ForbiddenChar),
            ("a.m/d", NameReason::ForbiddenChar),
            ("a.m\\d", NameReason::ForbiddenChar),
            ("a.[d]", NameReason::LinkChar),
            ("nul.png", NameReason::Reserved),
            ("", NameReason::Empty),
        ] {
            assert_eq!(validate_file_name(name), Err(reason), "{name:?}");
        }
        // The real extension counts in the length, not `.md`.
        assert_eq!(validate_file_name(&format!("{}.png", "a".repeat(251))), Ok(()));
        assert_eq!(validate_file_name(&format!("{}.png", "a".repeat(252))), Err(NameReason::TooLong));
        assert_eq!(validate_file_name(&"a".repeat(255)), Ok(()));
    }

    #[test]
    fn extensions_are_kept_byte_for_byte() {
        for (old, new) in [("a.md", "b.md"), ("a.tar.gz", "b.gz"), ("README", "NOTICE"), (".x", ".y")] {
            check_extension_kept(old, new).unwrap_or_else(|e| panic!("{old} -> {new}: {e}"));
        }
        for (old, new) in [
            ("a.md", "a.MD"),
            ("a.md", "a.markdown"),
            ("a.md", "a"),
            ("a", "a.md"),
            ("a.md", "a.md."),
            ("a", "a."),
            ("a.md", ".md"),
            ("a.canvas", "a.md"),
        ] {
            let err = check_extension_kept(old, new).expect_err(&format!("{old} -> {new}"));
            assert_eq!(err.code, Some(ErrorCode::InvalidName));
        }
    }
}
