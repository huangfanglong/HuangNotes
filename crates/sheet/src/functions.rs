//! The functions a formula can call, by name.

use std::rc::Rc;

use crate::dates::{add_months, day_of, from_serial, to_serial};
use crate::evaluate::{Joined, Node, Run, Scope, bounded};
use crate::lookup::{average_if, count_if, each_text, index, match_place, sum_if, vlookup, xlookup};
use crate::numbers::{precise, round, scale, trim};
use crate::values::{CellError, ErrorCode, Plain, Value, finite, read_literal, wrong};

#[derive(Clone, Copy)]
pub struct Definition {
    /// How many values it takes.
    pub min: usize,
    pub max: usize,
    pub run: Run,
}

const ANY: usize = 255;

fn define(min: usize, max: usize, run: Run) -> Option<Definition> {
    Some(Definition { min, max, run })
}

/// The name is in capitals.
pub fn find(name: &str) -> Option<Definition> {
    match name {
        "SUM" => define(1, ANY, sum),
        "AVERAGE" => define(1, ANY, average),
        "MIN" => define(1, ANY, |args, scope| extreme(args, scope, f64::min)),
        "MAX" => define(1, ANY, |args, scope| extreme(args, scope, f64::max)),
        "MEDIAN" => define(1, ANY, median),
        "COUNT" => define(1, ANY, count),
        "COUNTA" => define(1, ANY, count_all),
        "COUNTIF" => define(2, 2, count_if),
        "SUMIF" => define(2, 3, sum_if),
        "AVERAGEIF" => define(2, 3, average_if),

        "ROUND" => define(1, 2, |args, scope| rounded(args, scope, round)),
        "ROUNDUP" => define(1, 2, |args, scope| rounded(args, scope, f64::ceil)),
        "ROUNDDOWN" => define(1, 2, |args, scope| rounded(args, scope, f64::floor)),
        "INT" => define(1, 1, |args, scope| Ok(number(args, 0, scope)?.floor().into())),
        "ABS" => define(1, 1, |args, scope| Ok(number(args, 0, scope)?.abs().into())),
        "MOD" => define(2, 2, modulo),
        "SQRT" => define(1, 1, sqrt),
        "POWER" => define(2, 2, power),

        "IF" => define(2, 3, choose),
        "IFS" => define(2, ANY, first_true),
        "IFERROR" => define(1, 2, if_error),
        "AND" => define(1, ANY, |args, scope| Ok(truths(args, scope)?.into_iter().all(|truth| truth).into())),
        "OR" => define(1, ANY, |args, scope| Ok(truths(args, scope)?.into_iter().any(|truth| truth).into())),
        "NOT" => define(1, 1, |args, scope| Ok((!args[0].evaluate(scope)?.to_truth()?).into())),

        "CONCAT" | "CONCATENATE" => define(1, ANY, concat),
        "TEXTJOIN" => define(3, ANY, text_join),
        "LEN" => define(1, 1, |args, scope| Ok((text(args, 0, scope)?.chars().count() as f64).into())),
        "LEFT" => define(1, 2, left),
        "RIGHT" => define(1, 2, right),
        "MID" => define(3, 3, middle),
        "UPPER" => define(1, 1, |args, scope| Ok(text(args, 0, scope)?.to_uppercase().into())),
        "LOWER" => define(1, 1, |args, scope| Ok(text(args, 0, scope)?.to_lowercase().into())),
        "TRIM" => define(1, 1, trimmed),
        "FIND" => define(2, 3, find_text),
        "SUBSTITUTE" => define(3, 4, substitute),

        "VLOOKUP" => define(3, 4, vlookup),
        "XLOOKUP" => define(3, 6, xlookup),
        "INDEX" => define(2, 3, index),
        "MATCH" => define(2, 3, match_place),

        "DATE" => define(3, 3, |args, scope| {
            date(to_serial(whole(args, 0, scope)?, whole(args, 1, scope)?, whole(args, 2, scope)?))
        }),
        "TODAY" => define(0, 0, |_, scope| Ok(Plain::Day(scope.today() as f64))),
        "DAYS" => define(2, 2, |args, scope| Ok(((day(args, 0, scope)? - day(args, 1, scope)?) as f64).into())),
        "YEAR" => define(1, 1, |args, scope| Ok((from_serial(day(args, 0, scope)?).year as f64).into())),
        "MONTH" => define(1, 1, |args, scope| Ok((from_serial(day(args, 0, scope)?).month as f64).into())),
        "DAY" => define(1, 1, |args, scope| Ok((from_serial(day(args, 0, scope)?).day as f64).into())),
        "WEEKDAY" => define(1, 2, weekday),
        "EDATE" => define(2, 2, |args, scope| date(add_months(day(args, 0, scope)?, whole(args, 1, scope)?))),
        _ => None,
    }
}

type Read<T> = Result<T, CellError>;

pub fn number(args: &[Node], at: usize, scope: &dyn Scope) -> Read<f64> {
    args[at].evaluate(scope)?.to_number()
}

/// Without decimals. Numbers beyond any sheet or calendar end where nothing can reach them.
pub fn whole(args: &[Node], at: usize, scope: &dyn Scope) -> Read<i64> {
    Ok(number(args, at, scope)?.clamp(-1e15, 1e15) as i64)
}

/// The same for a value that can be left out.
fn whole_or(args: &[Node], at: usize, scope: &dyn Scope, otherwise: i64) -> Read<i64> {
    if at < args.len() { whole(args, at, scope) } else { Ok(otherwise) }
}

fn text(args: &[Node], at: usize, scope: &dyn Scope) -> Read<Rc<str>> {
    Ok(args[at].evaluate(scope)?.to_text())
}

/// Characters as a reader counts them.
fn characters(args: &[Node], at: usize, scope: &dyn Scope) -> Read<Vec<char>> {
    Ok(text(args, at, scope)?.chars().collect())
}

fn day(args: &[Node], at: usize, scope: &dyn Scope) -> Read<i64> {
    day_of(number(args, at, scope)?).ok_or_else(|| wrong("That isn't a date between the years 1 and 9999."))
}

fn date(serial: i64) -> Value {
    let known = day_of(serial as f64).ok_or_else(|| wrong("The date falls outside the years 1 to 9999."))?;
    Ok(Plain::Day(known as f64))
}

fn no_numbers() -> CellError {
    CellError::known(ErrorCode::Division)
}

/// Goes through the numbers in the arguments. In a range, text and TRUE are passed over;
/// written into the formula itself they have to be numbers. The answer tells whether all
/// of them were dates.
fn numbers(args: &[Node], scope: &dyn Scope, mut visit: impl FnMut(f64)) -> Read<bool> {
    let (mut dates, mut others) = (0, 0);
    let mut take = |value: &Plain, n: f64| {
        *(if matches!(value, Plain::Day(_)) { &mut dates } else { &mut others }) += 1;
        visit(n);
    };
    for arg in args {
        if let Node::Range(range) = arg {
            scope.each(*range, &mut |value, _| {
                let value = value.as_ref().map_err(Clone::clone)?;
                if let Some(n) = value.numeric() {
                    take(value, n);
                }
                Ok(())
            })?;
        } else {
            let value = arg.evaluate(scope)?;
            take(&value, value.to_number()?);
        }
    }
    Ok(dates > 0 && others == 0)
}

fn like(dates: bool, n: f64) -> Value {
    if dates { Ok(Plain::Day(n)) } else { finite(n).map(Plain::from) }
}

fn sum(args: &[Node], scope: &dyn Scope) -> Value {
    let mut total = 0.0;
    numbers(args, scope, |n| total += n)?;
    finite(total).map(Plain::from)
}

fn average(args: &[Node], scope: &dyn Scope) -> Value {
    let (mut total, mut count) = (0.0, 0);
    let dates = numbers(args, scope, |n| {
        total += n;
        count += 1;
    })?;
    if count == 0 { Err(no_numbers()) } else { like(dates, total / f64::from(count)) }
}

fn extreme(args: &[Node], scope: &dyn Scope, pick: fn(f64, f64) -> f64) -> Value {
    let mut best: Option<f64> = None;
    let dates = numbers(args, scope, |n| best = Some(best.map_or(n, |best| pick(best, n))))?;
    like(dates, best.unwrap_or(0.0))
}

fn median(args: &[Node], scope: &dyn Scope) -> Value {
    let mut all = Vec::new();
    let dates = numbers(args, scope, |n| all.push(n))?;
    all.sort_by(f64::total_cmp);
    let middle = all.len() / 2;
    match all.len() {
        0 => Err(wrong("There are no numbers to take the median of.")),
        count if count % 2 == 1 => like(dates, all[middle]),
        _ => like(dates, f64::midpoint(all[middle - 1], all[middle])),
    }
}

fn count(args: &[Node], scope: &dyn Scope) -> Value {
    let mut n = 0;
    for arg in args {
        if let Node::Range(range) = arg {
            scope.each(*range, &mut |value, _| {
                n += u32::from(value.as_ref().is_ok_and(|value| value.numeric().is_some()));
                Ok(())
            })?;
        } else if let Ok(value) = arg.evaluate(scope) {
            let counts = match &value {
                Plain::Text(text) => read_literal(text).numeric().is_some(),
                Plain::Truth(_) => true,
                _ => value.numeric().is_some(),
            };
            n += u32::from(counts);
        }
    }
    Ok(f64::from(n).into())
}

fn count_all(args: &[Node], scope: &dyn Scope) -> Value {
    let mut n = 0;
    for arg in args {
        if let Node::Range(range) = arg {
            scope.each(*range, &mut |_, _| {
                n += 1;
                Ok(())
            })?;
        } else {
            n += 1;
        }
    }
    Ok(f64::from(n).into())
}

fn rounded(args: &[Node], scope: &dyn Scope, how: fn(f64) -> f64) -> Value {
    let n = number(args, 0, scope)?;
    let places = whole_or(args, 1, scope, 0)?.clamp(-20, 20) as i32;
    // 15 digits, so that 0.1 + 0.2 isn't rounded up to 0.4.
    let shifted = precise(scale(n.abs(), places), 15);
    finite(scale(how(shifted), -places).copysign(n)).map(Plain::from)
}

fn power(args: &[Node], scope: &dyn Scope) -> Value {
    let (base, exponent) = (number(args, 0, scope)?, number(args, 1, scope)?);
    if base == 0.0 && exponent < 0.0 {
        return Err(no_numbers());
    }
    finite(base.powf(exponent)).map(Plain::from)
}

fn modulo(args: &[Node], scope: &dyn Scope) -> Value {
    let (n, divisor) = (number(args, 0, scope)?, number(args, 1, scope)?);
    if divisor == 0.0 {
        return Err(no_numbers());
    }
    finite(n - divisor * (n / divisor).floor()).map(Plain::from)
}

fn sqrt(args: &[Node], scope: &dyn Scope) -> Value {
    let n = number(args, 0, scope)?;
    if n < 0.0 { Err(wrong("A negative number has no square root.")) } else { Ok(n.sqrt().into()) }
}

fn choose(args: &[Node], scope: &dyn Scope) -> Value {
    if args[0].evaluate(scope)?.to_truth()? {
        return args[1].evaluate(scope);
    }
    args.get(2).map_or(Ok(false.into()), |otherwise| otherwise.evaluate(scope))
}

fn first_true(args: &[Node], scope: &dyn Scope) -> Value {
    if !args.len().is_multiple_of(2) {
        return Err(wrong("IFS takes pairs of a condition and a result."));
    }
    for [condition, result] in args.as_chunks().0 {
        if condition.evaluate(scope)?.to_truth()? {
            return result.evaluate(scope);
        }
    }
    Err(CellError::known(ErrorCode::Missing))
}

fn if_error(args: &[Node], scope: &dyn Scope) -> Value {
    args[0].evaluate(scope).or_else(|_| args.get(1).map_or(Ok("".into()), |otherwise| otherwise.evaluate(scope)))
}

fn truths(args: &[Node], scope: &dyn Scope) -> Read<Vec<bool>> {
    let mut out = Vec::new();
    for arg in args {
        if let Node::Range(range) = arg {
            scope.each(*range, &mut |value, _| {
                let value = value.as_ref().map_err(Clone::clone)?;
                if !matches!(value, Plain::Text(_)) {
                    out.push(value.to_truth()?);
                }
                Ok(())
            })?;
        } else {
            out.push(arg.evaluate(scope)?.to_truth()?);
        }
    }
    if out.is_empty() { Err(wrong("There is nothing here that is TRUE or FALSE.")) } else { Ok(out) }
}

fn concat(args: &[Node], scope: &dyn Scope) -> Value {
    let mut joined = Joined::with("");
    each_text(args, scope, false, &mut |part| joined.add(part))?;
    joined.done()
}

fn text_join(args: &[Node], scope: &dyn Scope) -> Value {
    let skip = args[1].evaluate(scope)?.to_truth()?;
    let between = text(args, 0, scope);
    let mut joined = Joined::with(between.as_deref().unwrap_or_default());
    each_text(&args[2..], scope, !skip, &mut |part| if skip && part.is_empty() { Ok(()) } else { joined.add(part) })?;
    let all = joined.done();
    between?;
    all
}

/// How many characters are asked for, or one.
fn length(args: &[Node], at: usize, scope: &dyn Scope) -> Read<usize> {
    usize::try_from(whole_or(args, at, scope, 1)?).map_err(|_| wrong("A number of characters can't be negative."))
}

/// A place among characters, which people count from 1.
fn place(args: &[Node], at: usize, scope: &dyn Scope) -> Read<usize> {
    match whole_or(args, at, scope, 1)? {
        ..1 => Err(wrong("Characters count from 1.")),
        place => Ok(place as usize - 1),
    }
}

fn left(args: &[Node], scope: &dyn Scope) -> Value {
    let all = characters(args, 0, scope)?;
    Ok(all.iter().take(length(args, 1, scope)?).collect::<String>().into())
}

fn right(args: &[Node], scope: &dyn Scope) -> Value {
    let all = characters(args, 0, scope)?;
    let start = all.len().saturating_sub(length(args, 1, scope)?);
    Ok(all[start..].iter().collect::<String>().into())
}

fn middle(args: &[Node], scope: &dyn Scope) -> Value {
    let start = place(args, 1, scope)?;
    let all = characters(args, 0, scope)?;
    Ok(all.iter().skip(start).take(length(args, 2, scope)?).collect::<String>().into())
}

fn trimmed(args: &[Node], scope: &dyn Scope) -> Value {
    let all = text(args, 0, scope)?;
    let mut out = String::new();
    for c in trim(&all).chars() {
        if c != ' ' || !out.ends_with(' ') {
            out.push(c);
        }
    }
    Ok(out.into())
}

fn find_text(args: &[Node], scope: &dyn Scope) -> Value {
    let (wanted, inside) = (text(args, 0, scope)?, text(args, 1, scope)?);
    let start = place(args, 2, scope)?;
    let before = inside.char_indices().map(|(at, _)| at).chain([inside.len()]).nth(start);
    let found = before.and_then(|before| Some(before + inside[before..].find(&*wanted)?));
    let at = found.ok_or_else(|| wrong("The text doesn't contain what FIND looks for."))?;
    Ok((inside[..at].chars().count() as f64 + 1.0).into())
}

fn substitute(args: &[Node], scope: &dyn Scope) -> Value {
    let (all, old, next) = (text(args, 0, scope)?, text(args, 1, scope)?, text(args, 2, scope)?);
    if old.is_empty() {
        return Ok(Plain::Text(all));
    }
    if args.len() < 4 {
        let mut joined = Joined::with(&next);
        all.split(&*old).try_for_each(|part| joined.add(part))?;
        return joined.done();
    }
    let which = whole(args, 3, scope)?;
    if which < 1 {
        return Err(wrong("Occurrences count from 1."));
    }
    let found = all.match_indices(&*old).nth(which as usize - 1);
    let Some((at, _)) = found else { return Ok(Plain::Text(all)) };
    bounded([&all[..at], &next, &all[at + old.len()..]].concat())
}

fn weekday(args: &[Node], scope: &dyn Scope) -> Value {
    let kind = whole_or(args, 1, scope, 1)?;
    // Day 0 was a Saturday. `first` is the day that counts as 1, Sunday being 0.
    let first = match kind {
        1 => 0,
        2 | 3 => 1,
        11..=17 => (kind - 10) % 7,
        _ => return Err(wrong("WEEKDAY knows the types 1, 2, 3 and 11 to 17.")),
    };
    let place = (day(args, 0, scope)? - 1 - first).rem_euclid(7);
    Ok(((place + i64::from(kind != 3)) as f64).into())
}
