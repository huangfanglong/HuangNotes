//! Formulas and what they give, in a small sheet written as rows of typed text.

use super::*;
use crate::address::Position;
use crate::dates::to_serial;
use crate::evaluate::Visit;
use crate::values::read_literal;

struct Small<'a>(&'a [&'a [&'a str]]);

impl Scope for Small<'_> {
    fn rows(&self) -> i32 {
        20
    }

    fn columns(&self) -> i32 {
        10
    }

    fn today(&self) -> i64 {
        to_serial(2026, 12, 24)
    }

    fn value(&self, at: Position) -> Value {
        let text = self.0.get(at.row as usize).and_then(|row| row.get(at.col as usize)).copied().unwrap_or("");
        if text.starts_with('=') { Formula::read(text).value(self) } else { Ok(read_literal(text)) }
    }

    fn each(&self, range: Range, visit: Visit) -> Result<(), CellError> {
        for row in range.top..=range.bottom.min(self.0.len() as i32 - 1) {
            for col in range.left..=range.right.min(9) {
                let value = self.value(Position::new(row, col));
                if value != Ok(Plain::Blank) {
                    visit(&value, Position::new(row, col))?;
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Gives {
    N(f64),
    T(&'static str),
    Truth(bool),
    /// Shown like this.
    Day(&'static str),
    Nothing,
    Error(ErrorCode),
}
use Gives::*;

const REF: Gives = Error(ErrorCode::Reference);
const NAME: Gives = Error(ErrorCode::Name);
const VALUE: Gives = Error(ErrorCode::Value);
const DIVISION: Gives = Error(ErrorCode::Division);
const MISSING: Gives = Error(ErrorCode::Missing);

fn result(formula: &str, rows: &[&[&str]]) -> Value {
    Formula::read(formula).value(&Small(rows))
}

fn check(rows: &[&[&str]], cases: &[(&str, Gives)]) {
    for (formula, expected) in cases {
        let found = result(formula, rows);
        let as_expected = match (&found, expected) {
            (Ok(Plain::Number(n)), N(wanted)) => n == wanted,
            (Ok(Plain::Text(text)), T(wanted)) => &**text == *wanted,
            (Ok(Plain::Truth(truth)), Truth(wanted)) => truth == wanted,
            (Ok(day @ Plain::Day(_)), Day(wanted)) => &*day.to_text() == *wanted,
            (Ok(Plain::Blank), Nothing) => true,
            (Err(error), Error(wanted)) => error.code == *wanted,
            _ => false,
        };
        assert!(as_expected, "{formula} gives {found:?}");
    }
}

#[test]
fn operators() {
    check(
        &[],
        &[
            ("=1+2*3", N(7.0)),
            ("=(1+2)*3", N(9.0)),
            ("=10-4-3", N(3.0)),
            ("=2^3^2", N(64.0)),
            ("=-2^2", N(4.0)),
            ("=0-2^2", N(-4.0)),
            ("=2^-1", N(0.5)),
            ("=--\"3\"", N(3.0)),
            ("=50%*200", N(100.0)),
            ("=5%%", N(0.0005)),
            ("=7/2", N(3.5)),
            ("=\"a\"&1&TRUE", T("a1TRUE")),
            ("=1&2+3", T("15")),
            ("=1+1=2", Truth(true)),
            ("=\"B\"=\"b\"", Truth(true)),
            ("=\"a\"<>\"á\"", Truth(true)),
            ("=2<10", Truth(true)),
            ("=\"2\"<10", Truth(false)),
            ("=3>=3", Truth(true)),
            ("=1.5e3+.5", N(1500.5)),
            ("=1/0", DIVISION),
            ("=\"x\"+1", VALUE),
            ("=\" 12 \"+1", N(13.0)),
        ],
    );
}

#[test]
fn what_a_chinese_input_method_types_is_read() {
    check(&[&["1"], &["2"], &["3"]], &[("＝SUM（A1：A3，10）", N(16.0))]);
    check(&[], &[("=IF(TRUE,“好”&\"“好”\",\"\")", T("好“好”"))]);
}

#[test]
fn parentheses_may_stay_open_at_the_end() {
    check(&[], &[("=SUM(1,(2+3", N(6.0))]);
}

#[test]
fn nothing_that_is_typed_is_too_much() {
    let deep = format!("={}1", "(".repeat(5000));
    let signs = format!("={}1", "(--".repeat(90));
    for formula in ["=1+", "=)", "=SUM(1", "=(1,2)", "=A1 A2", "=1 2", "=\"open", "=@", "=*2", &deep, &signs] {
        let _ = result(formula, &[]);
    }
    let huge = "=SUBSTITUTE(\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"a\",A1)";
    let long = "b".repeat(99_999);
    check(&[&[&long]], &[(huge, VALUE), ("=A1&A1", VALUE), ("=CONCAT(A1:A1,A1)", VALUE)]);
}

#[test]
fn a_sum_can_have_thousands_of_parts() {
    let formula = format!("={}", vec!["1"; 20_000].join("+"));
    assert_eq!(result(&formula, &[]), Ok(20_000.0.into()));
}

#[test]
fn references() {
    check(
        &[&["1", "2", "x"], &["3", "4", ""], &["=A1+B2", "=C9", "=1/0"]],
        &[
            ("=A1", N(1.0)),
            ("=$B$2*2", N(8.0)),
            ("=a3", N(5.0)),
            ("=C2", Nothing),
            ("=C2+1", N(1.0)),
            ("=B3&\".\"", T(".")),
            ("=SUM(A1:B2)", N(10.0)),
            ("=SUM(B2:A1)", N(10.0)),
            ("=SUM(A:A)", N(9.0)),
            ("=SUM(1:2)", N(10.0)),
            ("=SUM(A1:C3)", DIVISION),
            ("=A1:A2", VALUE),
            ("=ZZZ1", REF),
            ("=#REF!+1", REF),
            ("=nothing", NAME),
            ("=NOTHING(1)", NAME),
            ("=SUM", NAME),
            ("=LEFT()", VALUE),
        ],
    );
}

#[test]
fn numbers() {
    check(
        &[&["4"], &["text"], &["TRUE"], &["1"], &[""], &["10"]],
        &[
            ("=SUM(A1:A6)", N(15.0)),
            ("=SUM(A1:A6,\"5\",TRUE)", N(21.0)),
            ("=AVERAGE(A1:A6)", N(5.0)),
            ("=AVERAGE(A2:A2)", DIVISION),
            ("=MIN(A1:A6)", N(1.0)),
            ("=MAX(A1:A6;99)", N(99.0)),
            ("=MAX(A2:A2)", N(0.0)),
            ("=MEDIAN(A1:A6)", N(4.0)),
            ("=MEDIAN(1,2,3,4)", N(2.5)),
            ("=COUNT(A1:A6)", N(3.0)),
            ("=COUNTA(A1:A6)", N(5.0)),
            ("=ROUND(1.005,2)", N(1.01)),
            ("=ROUND(-2.5)", N(-3.0)),
            ("=ROUND(1234,-2)", N(1200.0)),
            ("=ROUNDUP(0.1+0.2,1)", N(0.3)),
            ("=ROUNDUP(-1.1)", N(-2.0)),
            ("=ROUNDDOWN(1.99,1)", N(1.9)),
            ("=INT(-1.5)", N(-2.0)),
            ("=ABS(-3)", N(3.0)),
            ("=MOD(-1,3)", N(2.0)),
            ("=MOD(1,0)", DIVISION),
            ("=SQRT(9)", N(3.0)),
            ("=SQRT(-1)", VALUE),
            ("=POWER(2,10)", N(1024.0)),
            ("=10^400", VALUE),
        ],
    );
}

#[test]
fn conditions() {
    check(
        &[],
        &[
            ("=IF(1<2,\"yes\",\"no\")", T("yes")),
            ("=IF(FALSE,1/0,2)", N(2.0)),
            ("=IF(FALSE,1)", Truth(false)),
            ("=IF(1,,2)", Nothing),
            ("=IFS(FALSE,1,TRUE,2)", N(2.0)),
            ("=IFS(FALSE,1)", MISSING),
            ("=IFERROR(1/0,\"none\")", T("none")),
            ("=IFERROR(5,\"none\")", N(5.0)),
            ("=AND(TRUE,1,0)", Truth(false)),
            ("=OR(FALSE,1)", Truth(true)),
            ("=NOT(FALSE)", Truth(true)),
        ],
    );
}

#[test]
fn text() {
    check(
        &[&["Mai", "Hoàng"], &["黄芳", ""]],
        &[
            ("=CONCAT(A1:B2,\"!\")", T("MaiHoàng黄芳!")),
            ("=TEXTJOIN(\", \",TRUE,A1:B3)", T("Mai, Hoàng, 黄芳")),
            ("=TEXTJOIN(\"-\",FALSE,A1:B2)", T("Mai-Hoàng-黄芳-")),
            ("=LEN(A2)", N(2.0)),
            ("=LEN(\"😀\")", N(1.0)),
            ("=LEFT(B1,2)&RIGHT(B1,2)", T("Hong")),
            ("=LEFT(\"abc\")", T("a")),
            ("=MID(\"chapter\",2,3)", T("hap")),
            ("=MID(\"chapter\",9,3)", T("")),
            ("=UPPER(\"đêm\")", T("ĐÊM")),
            ("=LOWER(\"ĐÊM\")", T("đêm")),
            ("=TRIM(\"  a   b \")", T("a b")),
            ("=FIND(\"a\",\"banana\",3)", N(4.0)),
            ("=FIND(\"A\",\"banana\")", VALUE),
            ("=SUBSTITUTE(\"a-b-c\",\"-\",\"+\")", T("a+b+c")),
            ("=SUBSTITUTE(\"a-b-c\",\"-\",\"+\",2)", T("a-b+c")),
        ],
    );
}

#[test]
fn conditions_on_ranges() {
    check(
        &[
            &["Mai", "1200", "2026-01-05"],
            &["Lan", "800", "2026-02-01"],
            &["mai", "1500", "2026-03-09"],
            &["", "40", ""],
            &["Maiden", "x", "2027-01-01"],
        ],
        &[
            ("=COUNTIF(A1:A5,\"mai\")", N(2.0)),
            ("=COUNTIF(A1:A5,\"mai*\")", N(3.0)),
            ("=COUNTIF(A1:A5,\"?an\")", N(1.0)),
            ("=COUNTIF(A1:A5,\"\")", N(1.0)),
            ("=COUNTIF(A1:A5,\"<>\")", N(4.0)),
            ("=COUNTIF(A1:A5,\"<>mai\")", N(3.0)),
            ("=COUNTIF(B1:B5,\">=1200\")", N(2.0)),
            ("=COUNTIF(B:B,800)", N(1.0)),
            ("=COUNTIF(C1:C5,\">2026-01-31\")", N(3.0)),
            ("=SUMIF(A1:A5,\"mai\",B1:B5)", N(2700.0)),
            ("=SUMIF(A1:A5,\"mai\",B1)", N(2700.0)),
            ("=SUMIF(B1:B5,\"<1000\")", N(840.0)),
            ("=AVERAGEIF(A1:A5,\"mai\",B1:B5)", N(1350.0)),
            ("=AVERAGEIF(A1:A5,\"nobody\",B1:B5)", DIVISION),
        ],
    );
}

#[test]
fn lookups() {
    check(
        &[&["Huế", "0", "low"], &["Đà Nẵng", "100", "middle"], &["Hội An", "130", "high"]],
        &[
            ("=VLOOKUP(\"hội an\",A1:C3,2,FALSE)", N(130.0)),
            ("=VLOOKUP(\"Hội*\",A1:C3,3,0)", T("high")),
            ("=VLOOKUP(\"Saigon\",A1:C3,2,FALSE)", MISSING),
            ("=VLOOKUP(\"Huế\",A1:C3,4,FALSE)", REF),
            ("=VLOOKUP(120,B1:C3,2)", T("middle")),
            ("=XLOOKUP(\"Đà Nẵng\",A1:A3,B1:B3)", N(100.0)),
            ("=XLOOKUP(\"Saigon\",A1:A3,B1:B3,\"far\")", T("far")),
            ("=XLOOKUP(120,B1:B3,A1:A3,,1)", T("Hội An")),
            ("=XLOOKUP(120,B1:B3,A1:A3,,-1)", T("Đà Nẵng")),
            ("=XLOOKUP(\"low\",A1:C1,A3:C3)", T("high")),
            ("=XLOOKUP(1,A1:A3,B1:B2)", VALUE),
            ("=MATCH(100,B1:B3,0)", N(2.0)),
            ("=MATCH(129,B1:B3)", N(2.0)),
            ("=MATCH(-1,B1:B3)", MISSING),
            ("=INDEX(A1:C3,2,3)", T("middle")),
            ("=INDEX(A1:A3,3)", T("Hội An")),
            ("=INDEX(A1:C1,3)", T("low")),
            ("=INDEX(A1:C3,4,1)", REF),
            ("=INDEX(A:A,MATCH(\"low\",C:C,0))", T("Huế")),
        ],
    );
}

#[test]
fn dates() {
    check(
        &[&["2026-12-24", "24 Dec 1923", "Dec 31, 2026", "2026年2月3日", "2026-02-30", "5/6/2026"]],
        &[
            ("=A1+7", Day("2026-12-31")),
            ("=7+A1", Day("2026-12-31")),
            ("=C1-A1", N(7.0)),
            ("=A1-1", Day("2026-12-23")),
            ("=DATE(2026,14,1)", Day("2027-02-01")),
            ("=DATE(1815,6,18)", Day("1815-06-18")),
            ("=TODAY()-DATE(2026,12,1)", N(23.0)),
            ("=DAYS(A1,B1)", N(37621.0)),
            ("=YEAR(B1)&\"-\"&MONTH(B1)&\"-\"&DAY(B1)", T("1923-12-24")),
            ("=DAY(D1)", N(3.0)),
            ("=WEEKDAY(A1)", N(5.0)),
            ("=WEEKDAY(A1,2)", N(4.0)),
            ("=WEEKDAY(A1,3)", N(3.0)),
            ("=WEEKDAY(DATE(1815,6,18))", N(1.0)),
            ("=EDATE(DATE(2026,1,31),1)", Day("2026-02-28")),
            ("=EDATE(A1,-12)", Day("2025-12-24")),
            ("=MAX(A1:C1)", Day("2026-12-31")),
            ("=IF(A1>B1,A1,B1)", Day("2026-12-24")),
            ("=COUNT(A1:F1)", N(4.0)),
            ("=DATE(2026,1,1)=\"2026-01-01\"", Truth(false)),
            ("=YEAR(\"2026-05-01\")", N(2026.0)),
            ("=YEAR(\"May\")", VALUE),
            ("=A1*1", N(46380.0)),
        ],
    );
    // Numbers that no calendar has are an error, not the end of the app.
    check(&[], &[("=DATE(1E300,-1E300,1)", VALUE), ("=EDATE(1,9E99)", VALUE), ("=YEAR(1E300)", VALUE)]);
}

#[test]
fn errors_say_what_is_wrong() {
    let reason = |formula: &str| result(formula, &[]).unwrap_err().reason.into_owned();
    assert_eq!(reason("=1 2"), "An operator such as + is missing between two parts of the formula.");
    assert_eq!(reason("=*2"), "Something is missing before “*”.");
    assert_eq!(reason("=1+"), "The formula stops too early.");
    assert_eq!(reason("=SUM"), "SUM needs parentheses after it.");
    assert_eq!(reason("=MOD(1)"), "MOD was given 1 values, and takes 2.");
    assert_eq!(reason("=IF(1)"), "IF was given 1 values, and takes 2 to 3.");
    assert_eq!(reason("=TODAY(1)"), "TODAY was given 1 values, and takes none.");
    assert_eq!(reason("=SUM()"), "SUM was given 0 values, and takes at least 1.");
    assert_eq!(reason("=1+§x"), "The formula can't be read from “§x” on.");
    assert_eq!(reason("=\"Mai\"+1"), "“Mai” is text where a number is needed.");
}
