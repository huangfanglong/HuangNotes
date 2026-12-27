//! The place of an element among the others. The list says it; besides, every element
//! has an `index` that sorts in the same way, so that two devices can be brought
//! together. How such an index is made is ported from the package
//! fractional-indexing (CC0), and which ones need a new one from Excalidraw (MIT).

use std::collections::HashMap;

use crate::element::Name;

const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const ZERO: u8 = b'0';
const LAST: u8 = b'z';

/// An index from elsewhere that isn't one.
#[derive(Debug, PartialEq, Eq)]
pub struct Broken;

type Result<T> = std::result::Result<T, Broken>;

fn value(digit: u8) -> Result<usize> {
    DIGITS.iter().position(|one| *one == digit).ok_or(Broken)
}

/// Something between two parts after the whole number. Nothing at the end means no limit.
fn midpoint(a: &[u8], b: Option<&[u8]>) -> Result<Vec<u8>> {
    if b.is_some_and(|b| a >= b) || a.last() == Some(&ZERO) || b.is_some_and(|b| b.last() == Some(&ZERO)) {
        return Err(Broken);
    }
    if let Some(b) = b {
        let same = (0..b.len()).take_while(|n| a.get(*n).copied().unwrap_or(ZERO) == b[*n]).count();
        if same > 0 {
            let mut out = b[..same].to_vec();
            out.extend(midpoint(a.get(same..).unwrap_or_default(), Some(&b[same..]))?);
            return Ok(out);
        }
    }
    let low = a.first().map_or(Ok(0), |digit| value(*digit))?;
    let high = match b {
        Some(b) => value(*b.first().ok_or(Broken)?)?,
        None => DIGITS.len(),
    };
    if high > low + 1 {
        return Ok(vec![DIGITS[(low + high).div_ceil(2)]]);
    }
    if let Some(b) = b.filter(|b| b.len() > 1) {
        return Ok(b[..1].to_vec());
    }
    let mut out = vec![DIGITS[low]];
    out.extend(midpoint(a.get(1..).unwrap_or_default(), None)?);
    Ok(out)
}

/// The whole number at the start says with its first letter how long it is.
fn whole_length(head: u8) -> Result<usize> {
    match head {
        b'a'..=b'z' => Ok(usize::from(head - b'a') + 2),
        b'A'..=b'Z' => Ok(usize::from(b'Z' - head) + 2),
        _ => Err(Broken),
    }
}

fn split(key: &[u8]) -> Result<(&[u8], &[u8])> {
    let length = whole_length(*key.first().ok_or(Broken)?)?;
    if length > key.len() || !key.iter().all(|digit| DIGITS.contains(digit)) {
        return Err(Broken);
    }
    Ok(key.split_at(length))
}

fn is_smallest(whole: &[u8]) -> bool {
    whole.len() == 27 && whole[0] == b'A' && whole[1..].iter().all(|digit| *digit == ZERO)
}

fn check(key: &[u8]) -> Result<()> {
    let (_, part) = split(key)?;
    if is_smallest(key) || part.last() == Some(&ZERO) { Err(Broken) } else { Ok(()) }
}

/// The next whole number, or nothing after the largest there is.
fn up(whole: &[u8]) -> Result<Option<Vec<u8>>> {
    let mut digits = whole.to_vec();
    for digit in digits[1..].iter_mut().rev() {
        let next = value(*digit)? + 1;
        if next < DIGITS.len() {
            *digit = DIGITS[next];
            return Ok(Some(digits));
        }
        *digit = ZERO;
    }
    Ok(match whole[0] {
        b'Z' => Some(vec![b'a', ZERO]),
        b'z' => None,
        head => {
            digits[0] = head + 1;
            if head + 1 > b'a' {
                digits.push(ZERO)
            } else {
                digits.truncate(whole.len() - 1)
            }
            Some(digits)
        }
    })
}

fn down(whole: &[u8]) -> Result<Option<Vec<u8>>> {
    let mut digits = whole.to_vec();
    for digit in digits[1..].iter_mut().rev() {
        if let Some(before) = value(*digit)?.checked_sub(1) {
            *digit = DIGITS[before];
            return Ok(Some(digits));
        }
        *digit = LAST;
    }
    Ok(match whole[0] {
        b'a' => Some(vec![b'Z', LAST]),
        b'A' => None,
        head => {
            digits[0] = head - 1;
            if head - 1 < b'Z' {
                digits.push(LAST)
            } else {
                digits.truncate(whole.len() - 1)
            }
            Some(digits)
        }
    })
}

fn between(a: Option<&[u8]>, b: Option<&[u8]>) -> Result<Vec<u8>> {
    a.map_or(Ok(()), check)?;
    b.map_or(Ok(()), check)?;
    let join = |whole: &[u8], part: Vec<u8>| [whole, &part].concat();
    match (a, b) {
        (None, None) => Ok(vec![b'a', ZERO]),
        (None, Some(b)) => {
            let (whole, part) = split(b)?;
            if is_smallest(whole) {
                return Ok(join(whole, midpoint(b"", Some(part))?));
            }
            if whole < b {
                return Ok(whole.to_vec());
            }
            down(whole)?.ok_or(Broken)
        }
        (Some(a), None) => {
            let (whole, part) = split(a)?;
            match up(whole)? {
                Some(next) => Ok(next),
                None => Ok(join(whole, midpoint(part, None)?)),
            }
        }
        (Some(a), Some(b)) => {
            if a >= b {
                return Err(Broken);
            }
            let ((whole, part), (other, end)) = (split(a)?, split(b)?);
            if whole == other {
                return Ok(join(whole, midpoint(part, Some(end))?));
            }
            let next = up(whole)?.ok_or(Broken)?;
            if &next[..] < b { Ok(next) } else { Ok(join(whole, midpoint(part, None)?)) }
        }
    }
}

/// Several in a row between two others.
fn many(a: Option<&[u8]>, b: Option<&[u8]>, count: usize) -> Result<Vec<Vec<u8>>> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let mut key = between(a, b)?;
    let mut all = vec![key.clone()];
    match (a, b) {
        _ if count == 1 => {}
        (_, None) => {
            for _ in 1..count {
                key = between(Some(&key), None)?;
                all.push(key.clone());
            }
        }
        (None, Some(_)) => {
            for _ in 1..count {
                key = between(None, Some(&key))?;
                all.push(key.clone());
            }
            all.reverse();
        }
        (Some(_), Some(_)) => {
            let before = many(a, Some(&key), count / 2)?;
            let after = many(Some(&key), b, count - count / 2 - 1)?;
            all = before.into_iter().chain(all).chain(after).collect();
        }
    }
    Ok(all)
}

fn fits(index: Option<&Name>, before: Option<&Name>, after: Option<&Name>) -> bool {
    index.is_some_and(|index| before.is_none_or(|b| b < index) && after.is_none_or(|a| index < a))
}

/// A run of places that need an index, with those around it that have one.
struct Run {
    before: Option<usize>,
    places: Vec<usize>,
    after: Option<usize>,
}

/// Places whose index doesn't fit, found from the first to the last.
fn unfit(all: &[Option<Name>]) -> Vec<Run> {
    let at = |place: Option<usize>| place.and_then(|place| all.get(place)).and_then(Option::as_ref);
    let lower = |now: Option<usize>, place: usize| -> Option<usize> {
        let candidate = place.checked_sub(1);
        match (at(now), at(candidate)) {
            (None, Some(_)) => candidate,
            (Some(low), Some(next)) if next > low => candidate,
            _ => now,
        }
    };
    let upper = |now: Option<usize>, place: usize| -> Option<usize> {
        let start = now.unwrap_or(all.len());
        let limit = at(now);
        if limit.is_some() && place < start {
            return now;
        }
        (start + 1..all.len())
            .find(|i| all[*i].as_ref().is_some_and(|candidate| limit.is_none_or(|limit| candidate > limit)))
    };
    let mut runs = Vec::new();
    let (mut low, mut high) = (None, (!all.is_empty()).then_some(0));
    let mut place = 0;
    while place < all.len() {
        (low, high) = (lower(low, place), upper(high, place));
        if fits(all[place].as_ref(), at(low), at(high)) {
            place += 1;
            continue;
        }
        let mut places = vec![place];
        loop {
            place += 1;
            if place >= all.len() {
                break;
            }
            let (next_low, next_high) = (lower(low, place), upper(high, place));
            if fits(all[place].as_ref(), at(next_low), at(next_high)) {
                break;
            }
            (low, high) = (next_low, next_high);
            places.push(place);
        }
        runs.push(Run { before: low, places, after: high });
    }
    runs
}

/// Runs of those that were moved. Whatever is beside them counts as right.
fn moved_runs(all: &[Option<Name>], moved: &[bool]) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut place = 0;
    while place < all.len() {
        if !moved[place] {
            place += 1;
            continue;
        }
        let start = place;
        while place < all.len() && moved[place] {
            place += 1;
        }
        let after = (place < all.len()).then_some(place);
        runs.push(Run { before: start.checked_sub(1), places: (start..place).collect(), after });
    }
    runs
}

fn fill(all: &[Option<Name>], runs: Vec<Run>) -> Result<HashMap<usize, Name>> {
    let mut out = HashMap::new();
    for Run { before, places, after } in runs {
        let at = |place: Option<usize>| place.and_then(|place| all[place].as_ref()).map(|index| index.as_bytes());
        let keys = many(at(before), at(after), places.len())?;
        for (place, key) in places.into_iter().zip(keys) {
            out.insert(place, String::from_utf8(key).map_err(|_| Broken)?.into());
        }
    }
    Ok(out)
}

/// The places whose index has to change, so that all sort like the list. What was moved
/// is known sometimes; then the others keep theirs if they can.
pub fn repair(all: &[Option<Name>], moved: Option<&[bool]>) -> HashMap<usize, Name> {
    if let Some(moved) = moved
        && let Ok(changes) = fill(all, moved_runs(all, moved))
    {
        let after = |place: usize| changes.get(&place).or(all[place].as_ref());
        if (0..all.len()).all(|place| {
            let before = place.checked_sub(1).and_then(after);
            fits(after(place), before, if place + 1 < all.len() { after(place + 1) } else { None })
        }) {
            return changes;
        }
    }
    // One that isn't an index at all stands in the way of all others.
    fill(all, unfit(all)).unwrap_or_else(|_| {
        let none = vec![None; all.len()];
        fill(&none, unfit(&none)).unwrap_or_default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(a: Option<&str>, b: Option<&str>) -> String {
        match between(a.map(str::as_bytes), b.map(str::as_bytes)) {
            Ok(key) => String::from_utf8(key).unwrap(),
            Err(Broken) => "broken".into(),
        }
    }

    /// From the tests of the package.
    #[test]
    fn there_is_always_one_between_two() {
        for (a, b, expected) in [
            (None, None, "a0"),
            (None, Some("a0"), "Zz"),
            (None, Some("Zz"), "Zy"),
            (Some("a0"), None, "a1"),
            (Some("a1"), None, "a2"),
            (Some("a0"), Some("a1"), "a0V"),
            (Some("a1"), Some("a2"), "a1V"),
            (Some("a0V"), Some("a1"), "a0l"),
            (Some("Zz"), Some("a0"), "ZzV"),
            (Some("Zz"), Some("a1"), "a0"),
            (None, Some("Y00"), "Xzzz"),
            (Some("bzz"), None, "c000"),
            (Some("a0"), Some("a0V"), "a0G"),
            (Some("a0"), Some("a0G"), "a08"),
            (Some("b125"), Some("b129"), "b127"),
            (Some("a0"), Some("a1V"), "a1"),
            (Some("Zz"), Some("a01"), "a0"),
            (None, Some("a0V"), "a0"),
            (None, Some("b999"), "b99"),
            (None, Some("A00000000000000000000000000"), "broken"),
            (None, Some("A000000000000000000000000001"), "A000000000000000000000000000V"),
            (Some("zzzzzzzzzzzzzzzzzzzzzzzzzzy"), None, "zzzzzzzzzzzzzzzzzzzzzzzzzzz"),
            (Some("zzzzzzzzzzzzzzzzzzzzzzzzzzz"), None, "zzzzzzzzzzzzzzzzzzzzzzzzzzzV"),
            (Some("a00"), None, "broken"),
            (Some("a00"), Some("a1"), "broken"),
            (Some("0"), Some("1"), "broken"),
            (Some("a1"), Some("a0"), "broken"),
        ] {
            assert_eq!(key(a, b), expected, "between {a:?} and {b:?}");
        }
    }

    fn names(all: &[&str]) -> Vec<Option<Name>> {
        all.iter().map(|one| (!one.is_empty()).then(|| (*one).into())).collect()
    }

    fn repaired(all: &[&str], moved: Option<&[bool]>) -> Vec<String> {
        let all = names(all);
        let changes = repair(&all, moved);
        let index = |place: usize| changes.get(&place).or(all[place].as_ref()).map_or("", |name| name).to_owned();
        (0..all.len()).map(index).collect()
    }

    #[test]
    fn only_what_does_not_fit_gets_a_new_index() {
        assert_eq!(repaired(&["a0", "a1", "a2"], None), ["a0", "a1", "a2"]);
        assert_eq!(repaired(&["", "", ""], None), ["a0", "a1", "a2"]);
        assert_eq!(repaired(&["a0", "", "a1"], None), ["a0", "a0V", "a1"]);
        assert_eq!(repaired(&["a1", "a1", "a2"], None).iter().collect::<std::collections::BTreeSet<_>>().len(), 3);
        // The last one came to the front.
        assert_eq!(repaired(&["a2", "a0", "a1"], Some(&[true, false, false])), ["Zz", "a0", "a1"]);
        assert_eq!(repaired(&["a0", "not an index", "a1"], None).len(), 3);
    }

    #[test]
    fn all_sort_like_the_list_afterwards() {
        for list in [
            vec!["a3", "a1", "a2", "a0"],
            vec!["", "a1", "", "", "a0"],
            vec!["a0", "a0", "a0"],
            vec!["!", "a0", "?"],
            vec!["a5", "", "a4", "a6", "a1"],
        ] {
            let all = repaired(&list, None);
            assert!(all.is_sorted_by(|a, b| a < b), "{list:?} became {all:?}");
        }
    }
}
