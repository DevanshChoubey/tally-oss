//! The place of supply as a bill prints it.

use ledgerly_core::StateCode;

/// The names in use besides the one in the State table, by code.
const OTHER_NAMES: [(&str, u8); 6] = [
    ("orissa", 21),
    ("pondicherry", 34),
    ("uttaranchal", 5),
    ("new delhi", 7),
    ("telengana", 36),
    ("jammu & kashmir", 1),
];

fn state_named(name: &str) -> Option<StateCode> {
    let wanted = name.trim().to_lowercase();
    StateCode::all()
        .find(|s| s.name().to_lowercase() == wanted)
        .or_else(|| {
            OTHER_NAMES
                .iter()
                .find(|(n, _)| *n == wanted)
                .and_then(|(_, code)| StateCode::new(*code).ok())
        })
}

/// The State a printed place of supply names: `Karnataka`, `29`, `Karnataka (29)`,
/// `29-Karnataka`. `None` when it names none, or a name and a code that disagree.
pub fn state_of(printed: &str) -> Option<StateCode> {
    let digits: String = printed.chars().filter(char::is_ascii_digit).collect();
    let name = printed
        .chars()
        .filter(|c| !c.is_ascii_digit())
        .collect::<String>();
    let name = name
        .trim_matches(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | '-' | ':' | ',' | '/'))
        .to_lowercase();
    let name = name
        .trim_end_matches("code")
        .trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '(' | '-' | ',' | ':'));
    let by_code = match digits.len() {
        0 => None,
        // 99 is the Centre's jurisdiction, no place of supply.
        1 | 2 => Some(
            StateCode::new(digits.parse().ok()?)
                .ok()
                .filter(|s| s.get() != 99)?,
        ),
        _ => return None,
    };
    match (name.is_empty(), by_code) {
        (true, code) => code,
        (false, None) => state_named(name),
        (false, Some(code)) => state_named(name).filter(|named| *named == code),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_codes_and_both() {
        // Codes from the GST State list in `ledgerly_core::StateCode`: 29 Karnataka, 27
        // Maharashtra, 32 Kerala.
        for text in [
            "Karnataka",
            "29",
            "Karnataka (29)",
            "29-Karnataka",
            "KARNATAKA, Code: 29",
        ] {
            assert_eq!(state_of(text).map(StateCode::get), Some(29), "{text}");
        }
        for text in ["Kerala (29)", "Karnatka", "290", "99", "", "Mysuru"] {
            assert_eq!(state_of(text), None, "{text}");
        }
    }
}
