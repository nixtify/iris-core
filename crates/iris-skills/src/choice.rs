//! How a language model picks one of several things that fit a name: every choice it is offered carries a short `id`, and
//! the id alone says which one is meant. Names do not: two reminders can have the same one, and a timer need not have any.
//!
//! An id is the beginning of a code worked out from the thing's own key (an entry's id, a notification's key). It is
//! worked out anew for every call, so nothing is remembered between calls, and it names the same thing as long as that
//! thing has its key; a conversation gets a new one with every message. It is not the beginning of the key itself: the
//! keys of entries begin with the time they were made at, so an old id would soon fit a newer entry, and the key of a
//! notification can hold a phone number.

/// The shortest id that is given out or taken.
const SHORTEST: usize = 4;
/// Characters of a whole code: a letter and eleven letters or digits, which is what 64 bits fill.
const LENGTH: usize = 12;

/// The short id of the thing with `key` among those with `keys`: as long as it takes to tell it from the others.
pub(crate) fn id<'a>(key: &str, keys: impl Iterator<Item = &'a str>) -> String {
    let own = code(key);
    let shared = |other: &str| own.bytes().zip(code(other).bytes()).take_while(|(a, b)| a == b).count();
    let longest = keys.filter(|k| *k != key).map(shared).max().unwrap_or(0);
    own[..(longest + 1).clamp(SHORTEST, LENGTH)].to_string()
}

/// Those of `items` that `id` names. More than one only when something new came whose code begins the same way.
pub(crate) fn named<'a, T>(items: &'a [T], key: impl Fn(&T) -> &str, id: &str) -> Vec<&'a T> {
    let id = id.to_ascii_lowercase();
    if id.len() < SHORTEST {
        return Vec::new();
    }
    items.iter().filter(|item| code(key(item)).starts_with(&id)).collect()
}

/// FNV-1a with a finishing mix, written as letters and digits. It begins with a letter, so it never reads as a number.
/// It must stay the same: the recorded evals hold ids.
fn code(key: &str) -> String {
    let mut hash = key.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, byte| (h ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
    for factor in [0xff51_afd7_ed55_8ccd, 0xc4ce_b9fe_1a85_ec53] {
        hash = (hash ^ (hash >> 33)).wrapping_mul(factor);
    }
    hash ^= hash >> 33;
    const SIGNS: &[u8; 36] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    (0..LENGTH)
        .map(|place| {
            let signs = if place == 0 { 26 } else { 36 };
            let sign = SIGNS[(hash % signs) as usize];
            hash /= signs;
            char::from(sign)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_short_and_names_one_thing_only() {
        // entries made one after the other: their keys differ in the last characters only
        let keys: Vec<String> = (0..1000).map(|i| format!("19a96e2f{:03x}-{i:x}", i / 3)).collect();
        let ids: Vec<String> = keys.iter().map(|k| id(k, keys.iter().map(String::as_str))).collect();
        for (key, id) in keys.iter().zip(&ids) {
            assert!(id.len() >= SHORTEST && id.starts_with(|c: char| c.is_ascii_lowercase()) && id.chars().all(|c| c.is_ascii_alphanumeric()), "{id}");
            assert_eq!(named(&keys, |k| k, id), [key], "{id}");
        }
        assert!(ids.iter().filter(|id| id.len() == SHORTEST).count() > 980, "longer only where two codes begin the same way");
        assert!(ids.iter().any(|id| id.len() > SHORTEST), "1000 codes of four characters without a clash prove nothing");
    }

    #[test]
    fn an_id_that_is_gone_or_too_short_names_nothing() {
        let keys = ["19a96e2f000-1", "19a96e2f000-2"];
        let first = id(keys[0], keys.into_iter());
        assert_eq!(named(&keys, |k| k, &first.to_uppercase()), [&keys[0]]);
        assert!(named(&keys[1..], |k| k, &first).is_empty());
        assert!(named(&keys, |k| k, &first[..3]).is_empty());
        assert!(named(&keys, |k| k, "").is_empty());
    }

    #[test]
    fn the_code_of_a_key_never_changes() {
        assert_eq!(code("19a96e2f000-1"), "kox629p9xcyj");
    }
}
