//! A schedule put together in the project: which elements it lists, a column for each property
//! asked or for what a formula makes of them, equal rows taken together and a total. A view keeps
//! it in its presentation (`schedule`, with `of` = `own`), so it lies on a sheet like any other.

use crate::model::{Schedule, ScheduleRow};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;

/// What [`OwnSchedule`] is told by in a view's presentation.
pub const OWN: &str = "own";
/// The column that counts the elements of a row.
pub const COUNT: &str = "Count";

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OwnSchedule {
    /// The kinds it lists (the layers of the model); none: everything.
    #[serde(default)]
    pub kinds: Vec<String>,
    pub columns: Vec<OwnColumn>,
    /// Elements that read the same in every column that is not counted or worked out are one row.
    #[serde(default)]
    pub group: bool,
    /// Only the elements all of these hold of.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub only: Vec<Only>,
    /// A last row with what is counted and worked out of all.
    #[serde(default)]
    pub total: bool,
}

/// A condition on the elements listed: what property `says` says, by `test`, against `than`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Only {
    pub says: String,
    #[serde(default)]
    pub test: Test,
    #[serde(default)]
    pub than: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Test {
    #[default]
    Is,
    IsNot,
    Holds,
    /// Larger than, as numbers.
    Over,
    Under,
}

impl Test {
    pub const ALL: [Test; 5] = [Test::Is, Test::IsNot, Test::Holds, Test::Over, Test::Under];
}

impl Only {
    /// Whether it holds of an element whose property says `said` (empty: it has none).
    fn holds(&self, said: &str) -> bool {
        let same = || said.trim().eq_ignore_ascii_case(self.than.trim()) || matches!((number(said), number(&self.than)), (Some(a), Some(b)) if (a - b).abs() < 1e-9);
        let by = |larger: bool| matches!((number(said), number(&self.than)), (Some(a), Some(b)) if if larger { a > b } else { a < b });
        match self.test {
            Test::Is => same(),
            Test::IsNot => !same(),
            Test::Holds => said.to_lowercase().contains(&self.than.trim().to_lowercase()),
            Test::Over => by(true),
            Test::Under => by(false),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OwnColumn {
    /// What stands above it; empty: what it says.
    #[serde(default)]
    pub heading: String,
    /// The name of a property, [`COUNT`], or a formula after `=`: `=[Length]*[Height]`.
    pub says: String,
}

impl OwnColumn {
    pub fn new(says: &str) -> Self {
        Self { heading: String::new(), says: says.to_string() }
    }

    pub fn title(&self) -> &str {
        if self.heading.trim().is_empty() { &self.says } else { &self.heading }
    }

    /// Whether its values are added up over the elements of a row.
    fn adds(&self) -> bool {
        self.says == COUNT || self.says.starts_with('=')
    }
}

/// The number a property says: in metres, square metres or cubic metres where it is a length, an
/// area or a volume in a smaller unit. `None`: it is no number.
pub fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    let end = text.char_indices().find(|(i, c)| !(c.is_ascii_digit() || *c == '.' || *c == ',' || *i == 0 && matches!(c, '-' | '+'))).map_or(text.len(), |(i, _)| i);
    let value: f64 = text[..end].replace(',', ".").parse().ok()?;
    let unit = text[end..].trim();
    // (a size of several figures is no number)
    if unit.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(value * match unit {
        "mm" => 1e-3,
        "cm" => 1e-2,
        "mm²" | "mm2" => 1e-6,
        "cm²" | "cm2" => 1e-4,
        "mm³" | "mm3" => 1e-9,
        _ => 1.0,
    })
}

/// What `formula` (without its `=`) comes to, `value` giving the number of a property. `Ok(None)`:
/// a property it asks for says none, or it divides by nothing. The error says where it goes wrong.
pub fn worked_out(formula: &str, value: &dyn Fn(&str) -> Option<f64>) -> Result<Option<f64>, String> {
    let mut reader = Reader { rest: formula.trim(), value, deep: 0 };
    let made = reader.sum()?;
    reader.skip();
    if !reader.rest.is_empty() {
        return Err(reader.rest.to_string());
    }
    Ok(made.filter(|v| v.is_finite()))
}

struct Reader<'a> {
    rest: &'a str,
    value: &'a dyn Fn(&str) -> Option<f64>,
    deep: usize,
}

type Made = Result<Option<f64>, String>;

fn both(a: Option<f64>, b: Option<f64>, f: impl Fn(f64, f64) -> f64) -> Option<f64> {
    Some(f(a?, b?))
}

impl Reader<'_> {
    fn skip(&mut self) {
        self.rest = self.rest.trim_start();
    }

    fn take(&mut self, sign: char) -> bool {
        self.skip();
        match self.rest.strip_prefix(sign) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn wrong<T>(&self) -> Result<T, String> {
        Err(if self.rest.is_empty() { "…".into() } else { self.rest.to_string() })
    }

    fn sum(&mut self) -> Made {
        let mut now = self.product()?;
        loop {
            if self.take('+') {
                now = both(now, self.product()?, |a, b| a + b);
            } else if self.take('-') {
                now = both(now, self.product()?, |a, b| a - b);
            } else {
                return Ok(now);
            }
        }
    }

    fn product(&mut self) -> Made {
        let mut now = self.one()?;
        loop {
            if self.take('*') {
                now = both(now, self.one()?, |a, b| a * b);
            } else if self.take('/') {
                now = both(now, self.one()?, |a, b| a / b);
            } else {
                return Ok(now);
            }
        }
    }

    fn one(&mut self) -> Made {
        self.deep += 1;
        if self.deep > 200 {
            return self.wrong();
        }
        let made = self.one_of();
        self.deep -= 1;
        made
    }

    fn one_of(&mut self) -> Made {
        if self.take('-') {
            return Ok(self.one()?.map(|v| -v));
        }
        if self.take('(') {
            let made = self.sum()?;
            return if self.take(')') { Ok(made) } else { self.wrong() };
        }
        if self.take('[') {
            let Some((name, rest)) = self.rest.split_once(']') else { return self.wrong() };
            self.rest = rest;
            return Ok((self.value)(name.trim()));
        }
        self.skip();
        let end = self.rest.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')).unwrap_or(self.rest.len());
        if end > 0 {
            let (figure, rest) = self.rest.split_at(end);
            let Ok(v) = figure.replace(',', ".").parse::<f64>() else { return self.wrong() };
            self.rest = rest;
            return Ok(Some(v));
        }
        // a function of values with ; between them
        let end = self.rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(self.rest.len());
        let (name, rest) = self.rest.split_at(end);
        if !["round", "ceil", "floor", "abs", "sqrt", "min", "max"].contains(&name.to_lowercase().as_str()) {
            return self.wrong();
        }
        let whole = self.rest;
        self.rest = rest;
        if !self.take('(') {
            return self.wrong();
        }
        let mut of = vec![self.sum()?];
        while self.take(';') {
            of.push(self.sum()?);
        }
        if !self.take(')') {
            return self.wrong();
        }
        let Some(of) = of.into_iter().collect::<Option<Vec<f64>>>() else { return Ok(None) };
        Ok(Some(match (name.to_lowercase().as_str(), &of[..]) {
            ("round", [v]) => v.round(),
            ("round", [v, n]) => {
                let by = 10f64.powi(n.round().clamp(-9.0, 9.0) as i32);
                (v * by).round() / by
            }
            ("ceil", [v]) => v.ceil(),
            ("floor", [v]) => v.floor(),
            ("abs", [v]) => v.abs(),
            ("sqrt", [v]) => v.sqrt(),
            ("min", all) => all.iter().copied().fold(f64::INFINITY, f64::min),
            ("max", all) => all.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            _ => return Err(whole.to_string()),
        }))
    }
}

/// A figure with at most two decimals.
fn figure(v: f64) -> String {
    let v = (v * 100.0).round() / 100.0;
    format!("{}", if v == 0.0 { 0.0 } else { v })
}

/// Which of two cells comes first: numbers by how large they are, before words by their letters.
fn before(a: &str, b: &str) -> Ordering {
    match (number(a), number(b)) {
        (Some(x), Some(y)) => x.total_cmp(&y).then_with(|| a.cmp(b)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)),
    }
}

impl OwnSchedule {
    /// The one a view's `presentation` holds.
    pub fn read(presentation: &Value) -> Option<Self> {
        let schedule = &presentation["schedule"];
        (schedule["of"] == OWN).then(|| Self::deserialize(schedule).ok()).flatten()
    }

    /// As a view's presentation keeps it.
    pub fn value(&self) -> Value {
        let mut all = serde_json::to_value(self).unwrap_or_default();
        all["of"] = OWN.into();
        all
    }

    pub fn lists(&self, kind: &str) -> bool {
        self.kinds.is_empty() || self.kinds.iter().any(|k| k == kind)
    }

    /// The table of `elements`, each with its properties; `total` is what the last row is called.
    pub fn table(&self, name: &str, total: &str, elements: impl Iterator<Item = (u64, Vec<(String, String)>)>) -> Schedule {
        struct Row {
            plain: Vec<String>,
            added: Vec<Option<f64>>,
            of: Vec<u64>,
        }
        let mut rows: Vec<Row> = Vec::new();
        let mut at: std::collections::HashMap<Vec<String>, usize> = Default::default();
        for (id, props) in elements {
            let said = |name: &str| props.iter().find(|(k, _)| k == name).or_else(|| props.iter().find(|(k, _)| k.eq_ignore_ascii_case(name))).map(|(_, v)| v.as_str());
            if !self.only.iter().all(|o| o.holds(said(&o.says).unwrap_or_default())) {
                continue;
            }
            let plain: Vec<String> = self.columns.iter().filter(|c| !c.adds()).map(|c| said(&c.says).unwrap_or_default().to_string()).collect();
            let added: Vec<Option<f64>> = (self.columns.iter().filter(|c| c.adds()))
                .map(|c| c.says.strip_prefix('=').map_or(Some(1.0), |f| worked_out(f, &|name| if name == COUNT { Some(1.0) } else { number(said(name)?) }).ok().flatten()))
                .collect();
            match at.get(&plain).filter(|_| self.group) {
                Some(&k) => {
                    for (sum, v) in rows[k].added.iter_mut().zip(added) {
                        *sum = match (*sum, v) {
                            (Some(a), Some(b)) => Some(a + b),
                            (a, b) => a.or(b),
                        };
                    }
                    rows[k].of.push(id);
                }
                None => {
                    at.insert(plain.clone(), rows.len());
                    rows.push(Row { plain, added, of: vec![id] });
                }
            }
        }
        rows.sort_by(|a, b| a.plain.iter().zip(&b.plain).map(|(x, y)| before(x, y)).find(|o| o.is_ne()).unwrap_or(Ordering::Equal));
        let cells = |plain: &[String], added: &[Option<f64>]| {
            let (mut plain, mut added) = (plain.iter(), added.iter());
            self.columns.iter().map(|c| Some(if c.adds() { added.next().copied().flatten().map(figure).unwrap_or_default() } else { plain.next().cloned().unwrap_or_default() })).collect::<Vec<_>>()
        };
        let mut made: Vec<ScheduleRow> = rows.iter().map(|r| ScheduleRow { cells: cells(&r.plain, &r.added), elements: r.of.clone(), ..Default::default() }).collect();
        if self.total && made.len() > 1 {
            let adds = self.columns.iter().filter(|c| c.adds()).count();
            let sums: Vec<Option<f64>> = (0..adds).map(|k| rows.iter().filter_map(|r| r.added[k]).reduce(|a, b| a + b)).collect();
            let mut words = vec![String::new(); self.columns.len() - adds];
            if let Some(first) = words.first_mut() {
                *first = total.to_string();
            }
            made.push(ScheduleRow { cells: cells(&words, &sums), total: true, ..Default::default() });
        }
        Schedule { name: name.to_string(), title: name.to_string(), columns: self.columns.iter().map(|c| c.title().to_string()).collect(), rows: made, computed: true }
    }

    /// The first formula that cannot be read: its column and where it goes wrong.
    pub fn wrong(&self) -> Option<(usize, String)> {
        self.columns.iter().enumerate().find_map(|(i, c)| Some((i, worked_out(c.says.strip_prefix('=')?, &|_| Some(1.0)).err()?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_formula_reads_as_it_is_written() {
        let of = |f: &str| worked_out(f, &|name| match name {
            "Length" => number("4.00 m"),
            "Thickness" => number("200 mm"),
            "Zero" => Some(0.0),
            _ => None,
        });
        assert_eq!(of("[Length] * 2,5 + 1"), Ok(Some(11.0)));
        assert_eq!(of("2 * ([Length] - [Thickness]) / -2"), Ok(Some(-3.8)));
        assert_eq!(of("round([Length] / 3; 2)"), Ok(Some(1.33)));
        assert_eq!(of("max([Length]; 7; min(9; 8))"), Ok(Some(8.0)));
        // nothing to say where a property is missing or it divides by nothing
        assert_eq!((of("[Height] * 2"), of("[Length] / [Zero]")), (Ok(None), Ok(None)));
        for wrong in ["", "2 +", "(2", "[Length", "2 2", "foo(1)", "round(1; 2; 3)", "1.2.3"] {
            assert!(of(wrong).is_err(), "{wrong}");
        }
        assert!(of(&"(".repeat(5000)).is_err(), "no matter how deep");
    }

    #[test]
    fn a_number_is_read_with_its_unit() {
        assert_eq!([number("12"), number("1,5 m"), number("250 mm²"), number("-3.5°")], [Some(12.0), Some(1.5), Some(250e-6), Some(-3.5)]);
        assert_eq!([number("0.30 m × 0.20 m"), number("HEA 200"), number("")], [None; 3]);
    }

    #[test]
    fn equal_rows_are_one_and_what_is_worked_out_is_added_up() {
        let mut own = OwnSchedule { kinds: vec![], columns: vec![OwnColumn::new("Type"), OwnColumn { heading: "m²".into(), says: "=[Length]*[Height]".into() }, OwnColumn::new(COUNT)], group: true, total: true, only: vec![] };
        let wall = |id: u64, ty: &str, length: &str| (id, [("Type", ty), ("Length", length), ("Height", "3 m")].map(|(k, v)| (k.to_string(), v.to_string())).to_vec());
        let all = || [wall(1, "Outer 10", "2 m"), wall(2, "Inner", "1 m"), wall(3, "Outer 10", "500 mm")].into_iter();
        let said = |own: &OwnSchedule| own.table("Walls", "Total", all()).rows.into_iter().map(|r| (r.cells.into_iter().map(Option::unwrap).collect::<Vec<_>>().join("|"), r.elements)).collect::<Vec<_>>();
        assert_eq!(said(&own), [("Inner|3|1".to_string(), vec![2]), ("Outer 10|7.5|2".into(), vec![1, 3]), ("Total|10.5|3".into(), vec![])]);
        assert_eq!(own.table("Walls", "Total", all()).columns, ["Type", "m²", "Count"]);
        // only what it is asked for
        let by = |says: &str, test: Test, than: &str| Only { says: says.into(), test, than: than.into() };
        let ids = |only: Vec<Only>| {
            let mut of: Vec<u64> = OwnSchedule { only, ..own.clone() }.table("Walls", "Total", all()).rows.into_iter().flat_map(|r| r.elements).collect();
            of.sort();
            of
        };
        assert_eq!(ids(vec![by("Type", Test::Is, "inner")]), [2]);
        assert_eq!(ids(vec![by("Type", Test::IsNot, "Inner"), by("Length", Test::Over, "1 m")]), [1]);
        assert_eq!(ids(vec![by("Type", Test::Holds, "outer")]), [1, 3]);
        assert_eq!(ids(vec![by("Length", Test::Is, "0,5 m")]), [3]);
        assert_eq!(ids(vec![by("Width", Test::Under, "1 m")]), [0u64; 0], "a property that is not there is not under anything");
        (own.group, own.total) = (false, false);
        assert_eq!(said(&own).len(), 3);
        // it is kept in a view's presentation, and a formula that cannot be read is told
        let kept = serde_json::json!({ "schedule": own.value() });
        assert_eq!(OwnSchedule::read(&kept), Some(own.clone()));
        assert_eq!(own.wrong(), None);
        own.columns[1].says = "=[Length]*".into();
        assert_eq!(own.wrong().map(|w| w.0), Some(1));
        assert_eq!(said(&own)[0].0, "Inner||1");
    }
}
