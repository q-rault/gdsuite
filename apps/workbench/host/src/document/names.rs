//! The name that Godot gives a node when a sibling already has the one asked.

/// `wanted` when it is free. Otherwise its last number goes up until a name is free,
/// as `Node::_generate_serial_child_name` does: `Arbre`, `Arbre2`, `Arbre3`.
pub(super) fn free_name(wanted: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(wanted) {
        return wanted.to_owned();
    }
    let stem = wanted.trim_end_matches(|letter: char| letter.is_ascii_digit());
    let mut number = match &wanted[stem.len()..] {
        "" => "2".to_owned(),
        number => next_number(number),
    };
    loop {
        let name = format!("{stem}{number}");
        if !taken(&name) {
            return name;
        }
        number = next_number(&number);
    }
}

/// `9` → `10`, and `09` → `10`: the zeros stay, and no number is too long.
fn next_number(number: &str) -> String {
    let kept = number.trim_end_matches('9');
    let zeros = "0".repeat(number.len() - kept.len());
    match kept.as_bytes().split_last() {
        None => format!("1{zeros}"),
        Some((last, _)) => format!("{}{}{zeros}", &kept[..kept.len() - 1], char::from(last + 1)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each of these was asked to the real Godot 4.8.
    #[test]
    fn a_name_already_taken_is_numbered_as_in_godot() {
        for (wanted, taken, given) in [
            ("Banc", &["Arbre"][..], "Banc"),
            ("Banc", &["Banc"], "Banc2"),
            ("Arbre", &["Arbre", "Arbre2"], "Arbre3"),
            ("Arbre2", &["Arbre", "Arbre2"], "Arbre3"),
            ("Pin07", &["Pin07"], "Pin08"),
            ("Pin09", &["Pin09", "Pin9"], "Pin10"),
            ("Lot99", &["Lot99"], "Lot100"),
            ("A_2", &["A_2"], "A_3"),
            ("7", &["7"], "8"),
            ("N4294967295", &["N4294967295"], "N4294967296"),
        ] {
            assert_eq!(free_name(wanted, |name| taken.contains(&name)), given, "{wanted}");
        }
    }
}
