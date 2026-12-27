use crate::catalog::matching::{closest, spellings, unique};

fn courts() -> Vec<String> {
    [
        "Kúria",
        "Budapest Környéki Törvényszék",
        "Budapesti II. és III. Kerületi Bíróság",
        "Győri Törvényszék ",
    ]
    .map(String::from)
    .to_vec()
}

#[test]
fn case_accents_and_spaces_are_ignored() {
    assert_eq!(unique(&courts(), " kuria"), Some("Kúria"));
    assert_eq!(
        unique(&courts(), "gyori   torvenyszek"),
        Some("Győri Törvényszék ")
    );
}

#[test]
fn several_matches_are_not_unique() {
    assert_eq!(unique(&courts(), "Budapest"), None);
    assert_eq!(closest(&courts(), "Budapest", 5).len(), 2);
}

#[test]
fn near_identical_spellings_count_once_among_the_closest() {
    let values = ["Járási Hivatal", "járási hivatal ", "Járási Ügyészség"].map(String::from);
    assert_eq!(spellings(&values, "jarasi hivatal").len(), 2);
    assert_eq!(
        closest(&values, "járási", 5),
        ["Járási Hivatal", "Járási Ügyészség"]
    );
}

#[test]
fn typos_get_close_values() {
    assert_eq!(closest(&courts(), "Kurai", 1), ["Kúria"]);
}
