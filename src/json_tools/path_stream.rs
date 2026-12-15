// SPDX-License-Identifier: MIT OR Apache-2.0
//! Evaluates JSONPaths while parsing, so that the whole document is never held at once.
//!
//! The whole document is still parsed and validated. Anything this module does not handle,
//! including any error, is left to the full parse, which stays the reference behaviour.

use jsonpath_rust::parser::model::JpQuery;
use jsonpath_rust::parser::parse_json_path;
use jsonpath_rust::query::JsonPathEvalContext;
use serde::de::{DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};
use std::cell::RefCell;
use std::collections::hash_map::Entry;
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::fs::File;
use std::io::BufReader;

/// Matched values, each with the position of the union selector that matched it (0 otherwise).
/// A stable sort on that position gives the order of the full parse.
type Matches = Vec<(usize, Value)>;

#[derive(Debug, PartialEq)]
enum Step {
    Key(String),
    Index(usize),
    Wildcard,
}

/// The first step that needs more than "descend into this child".
#[derive(Debug, PartialEq)]
enum Tail {
    /// `[?...]`: the query to run on each child, wrapped in a container of its own.
    Filter(JpQuery),
    /// `[-n]`
    FromEnd(usize),
    /// `[start:end:step]`
    Slice(Option<i64>, Option<i64>, i64),
    /// `[a,b]`: names and non-negative indexes.
    Union(Vec<Step>),
    /// `..name`, with the query that finds the matches inside a matched value.
    Descendant(String, JpQuery),
}

struct Path {
    prefix: Vec<Step>,
    tail: Option<Tail>,
    /// What follows a `tail` other than a filter, as a query on the value it selects.
    rest: Option<JpQuery>,
    /// What the library keeps between runs of those queries.
    context: RefCell<JsonPathEvalContext>,
}

impl Path {
    fn new(prefix: Vec<Step>, tail: Option<Tail>, rest: Option<JpQuery>) -> Self {
        let context = RefCell::default();
        Self {
            prefix,
            tail,
            rest,
            context,
        }
    }
}

/// Returns the values `query` matches in the file, or `None` when the caller must parse the
/// whole document: the path cannot be evaluated piece by piece, or reading or parsing failed.
pub(crate) fn query_file(file_path: &str, query: &str) -> Option<Vec<Value>> {
    let path = parse_path(query)?;
    let file = File::open(file_path).ok()?;
    let mut de = serde_json::Deserializer::from_reader(BufReader::new(file));
    let mut out = Matches::new();
    Walk {
        path: &path,
        steps: &path.prefix,
        out: &mut out,
    }
    .deserialize(&mut de)
    .ok()?;
    de.end().ok()?;
    out.sort_by_key(|(selector, _)| *selector);
    Some(out.into_iter().map(|(_, value)| value).collect())
}

/// Accepts `$`, then any number of `.name`, `['name']`, `["name"]`, `[N]`, `.*` and `[*]`
/// (`name` is ASCII letters, digits and `_` and does not start with a digit), then optionally
/// one filter, negative index, slice, union or `..name` followed by steps that act on each
/// selected value on its own (no `$`, no `,`).
fn parse_path(query: &str) -> Option<Path> {
    let mut rest = query.strip_prefix('$')?;
    // The library is the judge of what is valid; anything it rejects is reported by it.
    parse_json_path(query).ok()?;
    let mut prefix = Vec::new();
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("..") {
            let (name, after) = match after.strip_prefix('[') {
                Some(bracket) => {
                    let (inner, after) = split_bracket(bracket)?;
                    match parse_bracket(inner)? {
                        Step::Key(name) => (name, after),
                        _ => return None,
                    }
                }
                None => {
                    let (name, after) = split_name(after)?;
                    (name.to_string(), after)
                }
            };
            let deep = parse_json_path(&format!("$..['{name}']{after}")).ok()?;
            return finish(prefix, Tail::Descendant(name, deep), after);
        }
        if let Some(after) = rest.strip_prefix('.') {
            if let Some(after) = after.strip_prefix('*') {
                prefix.push(Step::Wildcard);
                rest = after;
            } else {
                let (name, after) = split_name(after)?;
                prefix.push(Step::Key(name.to_string()));
                rest = after;
            }
        } else {
            let (inner, after) = split_bracket(rest.strip_prefix('[')?)?;
            if let Some(step) = parse_bracket(inner) {
                prefix.push(step);
                rest = after;
                continue;
            }
            if inner.starts_with('?') {
                // A second selector in the same brackets, or `$`, needs more than one child.
                if has_top_level_comma(inner) || rest.contains('$') || after.contains(',') {
                    return None;
                }
                let tail = Tail::Filter(parse_json_path(&format!("${rest}")).ok()?);
                return Some(Path::new(prefix, Some(tail), None));
            }
            return finish(prefix, parse_tail(inner)?, after);
        }
    }
    (!prefix.is_empty()).then(|| Path::new(prefix, None, None))
}

fn finish(prefix: Vec<Step>, tail: Tail, after: &str) -> Option<Path> {
    if after.contains('$') || after.contains(',') {
        return None;
    }
    let rest = match after {
        "" => None,
        _ => Some(parse_json_path(&format!("${after}")).ok()?),
    };
    Some(Path::new(prefix, Some(tail), rest))
}

/// A bracket that is neither a single name, a non-negative index, `*` nor a filter.
fn parse_tail(inner: &str) -> Option<Tail> {
    if inner.contains(',') {
        let selectors = inner
            .split(',')
            .map(|s| parse_bracket(s.trim()).filter(|s| *s != Step::Wildcard))
            .collect::<Option<Vec<_>>>()?;
        return Some(Tail::Union(selectors));
    }
    if inner.contains(':') {
        let mut parts = inner.split(':');
        let mut bound = || match parts.next() {
            None | Some("") => Some(None),
            Some(text) => parse_integer(text).map(Some),
        };
        let (start, end, step) = (bound()?, bound()?, bound()?);
        if parts.next().is_some() {
            return None;
        }
        return Some(Tail::Slice(start, end, step.unwrap_or(1)));
    }
    let from_end = parse_integer(inner).filter(|n| *n < 0)?;
    usize::try_from(from_end.unsigned_abs())
        .ok()
        .map(Tail::FromEnd)
}

/// An integer written the one canonical way, short enough that no arithmetic on it overflows.
fn parse_integer(text: &str) -> Option<i64> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let canonical = !digits.is_empty()
        && digits.len() <= 15
        && digits.bytes().all(|b| b.is_ascii_digit())
        && (text == "0" || !digits.starts_with('0'));
    canonical.then(|| text.parse().ok()).flatten()
}

fn parse_bracket(inner: &str) -> Option<Step> {
    if inner == "*" {
        return Some(Step::Wildcard);
    }
    for quote in ['\'', '"'] {
        if let Some(name) = inner
            .strip_prefix(quote)
            .and_then(|s| s.strip_suffix(quote))
        {
            return is_name(name).then(|| Step::Key(name.to_string()));
        }
    }
    let index = parse_integer(inner)?;
    usize::try_from(index).ok().map(Step::Index)
}

/// Splits the text after a `[` at the matching `]`.
fn split_bracket(text: &str) -> Option<(&str, &str)> {
    let (end, _) = scan(text).find(|(_, event)| *event == Event::Close)?;
    Some((&text[..end], &text[end + 1..]))
}

fn has_top_level_comma(inner: &str) -> bool {
    scan(inner).any(|(_, event)| event == Event::Comma)
}

#[derive(PartialEq)]
enum Event {
    Comma,
    Close,
}

/// The commas and closing brackets of `text` that are outside quotes and nested brackets.
fn scan(text: &str) -> impl Iterator<Item = (usize, Event)> + '_ {
    let (mut depth, mut quote, mut escaped) = (0usize, None, false);
    text.char_indices().filter_map(move |(at, c)| {
        if let Some(open) = quote {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == open {
                quote = None;
            }
            return None;
        }
        match c {
            '\'' | '"' => quote = Some(c),
            '[' | '(' => depth += 1,
            ']' | ')' if depth > 0 => depth -= 1,
            ']' => return Some((at, Event::Close)),
            ',' if depth == 0 => return Some((at, Event::Comma)),
            _ => {}
        }
        None
    })
}

fn split_name(text: &str) -> Option<(&str, &str)> {
    let end = text
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(text.len());
    let (name, after) = text.split_at(end);
    is_name(name).then_some((name, after))
}

fn is_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

impl Path {
    /// Runs `query`, if there is one, on one piece of the document.
    fn apply<E: serde::de::Error>(
        &self,
        query: Option<&JpQuery>,
        value: Value,
        selector: usize,
        out: &mut Matches,
    ) -> Result<(), E> {
        match query {
            None => out.push((selector, value)),
            Some(query) => out.extend(
                query
                    .execute_with_context(&value, &mut self.context.borrow_mut())
                    .map_err(E::custom)?
                    .into_iter()
                    .map(|found| (selector, found.val().clone())),
            ),
        }
        Ok(())
    }
}

/// The indexes a slice selects from an array of `len` elements, as the library computes them.
fn slice_indexes(len: i64, start: Option<i64>, end: Option<i64>, step: i64) -> Vec<i64> {
    let norm = |i: i64| if i >= 0 { i } else { len + i };
    let mut indexes = Vec::new();
    if step > 0 {
        let mut at = norm(start.unwrap_or(0)).clamp(0, len);
        let upper = norm(end.unwrap_or(len)).clamp(0, len);
        while at < upper {
            indexes.push(at);
            at += step;
        }
    } else if step < 0 {
        let lower = norm(end.unwrap_or(-len - 1)).max(-1).min(len - 1);
        let mut at = norm(start.unwrap_or(len - 1)).max(-1).min(len - 1);
        while lower < at {
            indexes.push(at);
            at += step;
        }
    }
    indexes
}

/// Matches per object key, with the order and replacement of repeated keys that a parsed
/// `Value` has: a key keeps its first position and its last value.
#[derive(Default)]
struct ByKey {
    position: HashMap<String, usize>,
    found: Vec<Matches>,
}

impl ByKey {
    fn insert(&mut self, key: String, found: Matches) {
        match self.position.entry(key) {
            Entry::Occupied(at) => self.found[*at.get()] = found,
            Entry::Vacant(at) => {
                at.insert(self.found.len());
                self.found.push(found);
            }
        }
    }

    fn append_to(self, out: &mut Matches) {
        out.extend(self.found.into_iter().flatten());
    }
}

/// Parses one value, pushing what the remaining path matches inside it onto `out`.
struct Walk<'a> {
    path: &'a Path,
    /// The part of the prefix still to descend.
    steps: &'a [Step],
    out: &'a mut Matches,
}

impl<'de> DeserializeSeed<'de> for Walk<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        if self.steps.is_empty() && self.path.tail.is_none() {
            self.out
                .push((0, <Value as serde::Deserialize>::deserialize(deserializer)?));
            Ok(())
        } else {
            deserializer.deserialize_any(self)
        }
    }
}

impl<'de> Visitor<'de> for Walk<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let path = self.path;
        let rest = path.rest.as_ref();
        let Some((step, steps)) = self.steps.split_first() else {
            match &path.tail {
                Some(Tail::Filter(query)) => {
                    let mut by_key = ByKey::default();
                    while let Some(key) = map.next_key::<String>()? {
                        let mut child = Map::new();
                        child.insert(key.clone(), map.next_value::<Value>()?);
                        let mut found = Matches::new();
                        path.apply(Some(query), Value::Object(child), 0, &mut found)?;
                        by_key.insert(key, found);
                    }
                    by_key.append_to(self.out);
                }
                Some(Tail::Union(selectors)) => {
                    let mut found: Vec<Matches> = selectors.iter().map(|_| Vec::new()).collect();
                    while let Some(key) = map.next_key::<String>()? {
                        let wanted = |s: &Step| matches!(s, Step::Key(k) if *k == key);
                        if !selectors.iter().any(wanted) {
                            map.next_value_seed(Skip)?;
                            continue;
                        }
                        let value = map.next_value::<Value>()?;
                        for (i, selector) in selectors.iter().enumerate() {
                            if wanted(selector) {
                                found[i].clear();
                                path.apply(rest, value.clone(), i, &mut found[i])?;
                            }
                        }
                    }
                    self.out.extend(found.into_iter().flatten());
                }
                Some(Tail::Descendant(name, deep)) => {
                    // A node's own match comes before those inside its children.
                    let mut direct = Matches::new();
                    let mut by_key = ByKey::default();
                    while let Some(key) = map.next_key::<String>()? {
                        let mut found = Matches::new();
                        if key == *name {
                            let value = map.next_value::<Value>()?;
                            direct.clear();
                            path.apply(Some(deep), value.clone(), 0, &mut found)?;
                            path.apply(rest, value, 0, &mut direct)?;
                        } else {
                            map.next_value_seed(Walk {
                                path,
                                steps: &[],
                                out: &mut found,
                            })?;
                        }
                        by_key.insert(key, found);
                    }
                    self.out.append(&mut direct);
                    by_key.append_to(self.out);
                }
                // An index or a slice matches nothing in an object.
                Some(Tail::FromEnd(_) | Tail::Slice(..)) | None => Skip.visit_map(map)?,
            }
            return Ok(());
        };
        match step {
            Step::Key(wanted) => {
                // A repeated key replaces the earlier one, as it does in a parsed `Value`.
                let mut found = Matches::new();
                while let Some(key) = map.next_key::<String>()? {
                    if key == *wanted {
                        found.clear();
                        map.next_value_seed(Walk {
                            path,
                            steps,
                            out: &mut found,
                        })?;
                    } else {
                        map.next_value_seed(Skip)?;
                    }
                }
                self.out.append(&mut found);
            }
            Step::Wildcard => {
                let mut by_key = ByKey::default();
                while let Some(key) = map.next_key::<String>()? {
                    let mut found = Matches::new();
                    map.next_value_seed(Walk {
                        path,
                        steps,
                        out: &mut found,
                    })?;
                    by_key.insert(key, found);
                }
                by_key.append_to(self.out);
            }
            Step::Index(_) => Skip.visit_map(map)?,
        }
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        let path = self.path;
        let rest = path.rest.as_ref();
        let Some((step, steps)) = self.steps.split_first() else {
            match &path.tail {
                Some(Tail::Filter(query)) => {
                    while let Some(value) = seq.next_element::<Value>()? {
                        path.apply(Some(query), Value::Array(vec![value]), 0, self.out)?;
                    }
                }
                Some(Tail::Union(selectors)) => {
                    let mut index = 0usize;
                    loop {
                        let wanted = |s: &Step| *s == Step::Index(index);
                        if selectors.iter().any(wanted) {
                            let Some(value) = seq.next_element::<Value>()? else {
                                break;
                            };
                            for (i, selector) in selectors.iter().enumerate() {
                                if wanted(selector) {
                                    path.apply(rest, value.clone(), i, self.out)?;
                                }
                            }
                        } else if seq.next_element_seed(Skip)?.is_none() {
                            break;
                        }
                        index += 1;
                    }
                }
                Some(Tail::Descendant(..)) => {
                    while seq
                        .next_element_seed(Walk {
                            path,
                            steps: &[],
                            out: &mut *self.out,
                        })?
                        .is_some()
                    {}
                }
                Some(Tail::FromEnd(back)) => {
                    let mut last = VecDeque::new();
                    while let Some(value) = seq.next_element::<Value>()? {
                        last.push_back(value);
                        if last.len() > *back {
                            last.pop_front();
                        }
                    }
                    if last.len() == *back
                        && let Some(value) = last.pop_front()
                    {
                        path.apply(rest, value, 0, self.out)?;
                    }
                }
                // The selected indexes are known without the length.
                &Some(Tail::Slice(start, end, step))
                    if step > 0 && start.unwrap_or(0) >= 0 && end.unwrap_or(0) >= 0 =>
                {
                    let start = start.unwrap_or(0);
                    let mut index = 0i64;
                    loop {
                        let wanted = index >= start
                            && end.is_none_or(|end| index < end)
                            && (index - start) % step == 0;
                        if wanted {
                            let Some(value) = seq.next_element::<Value>()? else {
                                break;
                            };
                            path.apply(rest, value, 0, self.out)?;
                        } else if seq.next_element_seed(Skip)?.is_none() {
                            break;
                        }
                        index += 1;
                    }
                }
                &Some(Tail::Slice(start, end, step)) => {
                    // The length decides. Counting from the end with a forward step needs only
                    // that many elements; otherwise every element's matches are held.
                    let window = match start {
                        Some(start) if step > 0 && start < 0 => start.unsigned_abs(),
                        _ => u64::MAX,
                    };
                    let mut held = VecDeque::new();
                    let mut len = 0i64;
                    while let Some(value) = seq.next_element::<Value>()? {
                        let mut found = Matches::new();
                        path.apply(rest, value, 0, &mut found)?;
                        held.push_back(found);
                        if held.len() as u64 > window {
                            held.pop_front();
                        }
                        len += 1;
                    }
                    let first = len - held.len() as i64;
                    for index in slice_indexes(len, start, end, step) {
                        // Each index is selected once, so its matches can be moved out.
                        self.out.append(&mut held[(index - first) as usize]);
                    }
                }
                None => Skip.visit_seq(seq)?,
            }
            return Ok(());
        };
        let mut index = 0usize;
        loop {
            let wanted = match step {
                Step::Wildcard => true,
                Step::Index(n) => index == *n,
                Step::Key(_) => false,
            };
            let more = if wanted {
                seq.next_element_seed(Walk {
                    path,
                    steps,
                    out: &mut *self.out,
                })?
            } else {
                seq.next_element_seed(Skip)?
            };
            if more.is_none() {
                return Ok(());
            }
            index += 1;
        }
    }

    // A path step matches nothing inside a scalar.
    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }
    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }
    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }
    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }
    fn visit_str<E>(self, _: &str) -> Result<(), E> {
        Ok(())
    }
    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }
}

/// Parses one value and drops it. Unlike `IgnoredAny`, this applies every check a full parse
/// does (UTF-8, escapes, number range, nesting depth).
pub(crate) struct Skip;

impl<'de> DeserializeSeed<'de> for Skip {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Skip {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while map.next_key_seed(Skip)?.is_some() {
            map.next_value_seed(Skip)?;
        }
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while seq.next_element_seed(Skip)?.is_some() {}
        Ok(())
    }

    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }
    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }
    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }
    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }
    fn visit_str<E>(self, _: &str) -> Result<(), E> {
        Ok(())
    }
    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsonpath_rust::JsonPath;
    use std::io::Write;

    const DOCUMENTS: &[&str] = &[
        r#"{"a":1,"b":{"a":[1,2,3],"c":null},"users":[{"name":"x","tags":["p"]},{"name":"y"},{}]}"#,
        r#"{"a":{"b":1},"a":{"c":2}}"#,
        r#"{"a":{"b":1},"z":0,"a":{"b":2}}"#,
        r#"{"x":{"a":1},"y":{"a":2},"x":{"a":3}}"#,
        r#"[[1,2],[3],[],{"a":true},"s",4.5,-7,18446744073709551615,1e300]"#,
        r#"{"":1,"0":2,"a b":3,"é":4,"escaped":5,"escaped_":"😀"}"#,
        r#"{}"#,
        r#"[]"#,
        r#""just a string""#,
        r#"42"#,
        "  {\"a\" : [ {\"name\" : 0.1} ] }  \n",
        r#"[0,1,2,3,4,5,6,7,8]"#,
        r#"[{"a":1},{"a":2,"b":3},{"b":4},{},5,[9,8],"s",null]"#,
        r#"{"a":[{"a":{"a":1,"b":2}},{"b":{"a":3}}],"name":{"name":{"name":4}},"b":0}"#,
        r#"{"a":{"a":1},"x":{"a":2},"a":{"b":{"a":3}},"b":[{"a":4}]}"#,
        r#"{"users":[{"name":"x","tags":[]},{"name":"y","tags":["q","r"]}],"users":[{"name":"z","tags":["s"]}]}"#,
    ];

    const QUERIES: &[&str] = &[
        "$.a",
        "$.a.b",
        "$.a.c",
        "$.b.a[0]",
        "$.b.a[2]",
        "$.b.a[3]",
        "$.users[0].name",
        "$.users[*].name",
        "$.users[*].tags[*]",
        "$['users'][1]['name']",
        "$[\"a\"]",
        "$.*",
        "$.*.a",
        "$[*]",
        "$[*][0]",
        "$[0]",
        "$[0][1]",
        "$[3].a",
        "$[99]",
        "$.escaped",
        "$.escaped_",
        "$.missing",
        "$[-1]",
        "$[-2]",
        "$[-9]",
        "$[-99]",
        "$.b.a[-1]",
        "$.users[-1].name",
        "$.users[-2].tags[0]",
        "$[*][-1]",
        "$[0:2]",
        "$[1:]",
        "$[:2]",
        "$[::2]",
        "$[1:8:3]",
        "$[-2:]",
        "$[-3:-1]",
        "$[:-1]",
        "$[2:-1]",
        "$[::-1]",
        "$[5:1:-2]",
        "$[-1::-3]",
        "$[0:9:0]",
        "$[99:]",
        "$[-99:]",
        "$.users[0:2].name",
        "$.b.a[::-1]",
        "$[*][0:1]",
        "$[0,2]",
        "$[2,0,2]",
        "$[0, 99]",
        "$['a','b']",
        "$['b','a','b']",
        "$.users[1,0].name",
        "$.*['a','b']",
        "$[*]['a','b']",
        "$[*][1,0]",
        "$..a",
        "$..b",
        "$..name",
        "$..['a']",
        "$..a[0]",
        "$..a.b",
        "$..a..b",
        "$..a[-1]",
        "$..tags[*]",
        "$.b..a",
        "$[*]..a",
        "$..missing",
        "$[?@]",
        "$[?@ > 1]",
        "$[?@.a]",
        "$[?(@.a > 1)]",
        "$[?@.name == 'y']",
        "$.users[?@.name].name",
        "$.users[?length(@.tags) > 0].tags[0]",
        "$.users[?@.name == 'x' || @.name == 'y']",
        "$.users[?match(@.name, 'x')]",
        "$.b.a[?@ >= 2]",
        "$[*][?@ > 1]",
        "$.*[?@]",
        "$[?@['a','b']]",
        "$[?@.a][-1]",
    ];

    fn file_with(bytes: &[u8]) -> tempfile::NamedTempFile {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(bytes).unwrap();
        file
    }

    /// Checks `query` against the full parse and returns how many values it matched.
    fn agrees(file: &tempfile::NamedTempFile, document: &str, query: &str) -> usize {
        let value: Value = serde_json::from_str(document).unwrap();
        let expected: Vec<Value> = value.query(query).unwrap().into_iter().cloned().collect();
        let actual = query_file(file.path().to_str().unwrap(), query)
            .unwrap_or_else(|| panic!("not streamed: {query} on {document}"));
        // Compare serialized text so that object key order counts.
        assert_eq!(
            serde_json::to_string(&actual).unwrap(),
            serde_json::to_string(&expected).unwrap(),
            "{query} on {document}"
        );
        actual.len()
    }

    #[test]
    fn matches_the_full_parse_on_every_document_and_path() {
        let mut matched = 0;
        for document in DOCUMENTS {
            let file = file_with(document.as_bytes());
            for query in QUERIES {
                matched += agrees(&file, document, query);
            }
        }
        assert!(matched > 500, "the comparison is mostly empty: {matched}");
    }

    /// A small deterministic generator, so that a failure can be replayed.
    struct Random(u64);

    impl Random {
        fn below(&mut self, n: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % n
        }

        fn document(&mut self, depth: u32) -> String {
            let kinds = if depth > 3 { 3 } else { 5 };
            // The top level is always a container.
            let kind = if depth == 0 {
                3 + self.below(2)
            } else {
                self.below(kinds)
            };
            match kind {
                0 => self.below(5).to_string(),
                1 => "\"x\"".to_string(),
                2 => "null".to_string(),
                3 => {
                    let items: Vec<String> = (0..self.below(6))
                        .map(|_| self.document(depth + 1))
                        .collect();
                    format!("[{}]", items.join(","))
                }
                _ => {
                    // Few names, so that repeated keys are common.
                    let items: Vec<String> = (0..self.below(5))
                        .map(|_| {
                            let name = ["a", "b", "name", "tags", "users"][self.below(5) as usize];
                            format!("\"{name}\":{}", self.document(depth + 1))
                        })
                        .collect();
                    format!("{{{}}}", items.join(","))
                }
            }
        }
    }

    #[test]
    fn random_documents_match_the_full_parse() {
        let mut random = Random(0x9e37_79b9_7f4a_7c15);
        let mut matched = 0;
        for _ in 0..200 {
            let document = random.document(0);
            let file = file_with(document.as_bytes());
            for query in QUERIES {
                matched += agrees(&file, &document, query);
            }
        }
        assert!(matched > 1_000, "the comparison is mostly empty: {matched}");
    }

    #[test]
    fn an_invalid_part_that_is_not_selected_still_defers_to_the_full_parse() {
        let deep = format!(r#"{{"a":1,"z":{}{}}}"#, "[".repeat(200), "]".repeat(200));
        let invalid: &[&[u8]] = &[
            br#"{"a":1,"z":}"#,
            br#"{"a":1} trailing"#,
            br#"{"a":1,"z":1e999}"#,
            br#"{"a":1,"z":"\ud800"}"#,
            br#"{"a":1,"\ud800":0}"#,
            b"{\"a\":1,\"z\":\"\xff\"}",
            b"{\"a\":1,\"\xff\":0}",
            br#"{"a":1"#,
            br#"[1,2"#,
            deep.as_bytes(),
        ];
        for bytes in invalid {
            let text = String::from_utf8_lossy(bytes);
            assert!(
                std::str::from_utf8(bytes)
                    .ok()
                    .and_then(|s| serde_json::from_str::<Value>(s).ok())
                    .is_none(),
                "the full parse accepts {text}"
            );
            let file = file_with(bytes);
            for query in [
                "$.a", "$.*", "$[0]", "$[-1]", "$[0:1]", "$[::-1]", "$[0,1]", "$..a", "$[?@]",
            ] {
                assert_eq!(
                    query_file(file.path().to_str().unwrap(), query),
                    None,
                    "{query} on {text}"
                );
            }
        }
    }

    #[test]
    fn other_paths_are_not_streamed() {
        for query in [
            "$",
            "$..*",
            "$..[0]",
            "$[-0]",
            "$[01]",
            "$[*,0]",
            "$[0,-1]",
            "$[0:1,2]",
            "$[?@.a > $.limit]",
            "$[?@.a, ?@.b]",
            "$[?@.a]['a','b']",
            "$[-1]['a','b']",
            "$['a b']",
            "$.1a",
            "a.b",
            "$.",
            "$[",
            "$[]",
        ] {
            assert!(parse_path(query).is_none(), "{query}");
        }
    }
}
