// SPDX-License-Identifier: MIT OR Apache-2.0
//! Evaluates simple JSONPaths while parsing, so only the matched values are kept in memory.
//!
//! The whole document is still parsed and validated. Anything this module does not handle,
//! including any error, is left to the full parse, which stays the reference behaviour.

use serde::de::{DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};
use std::fmt;
use std::fs::File;
use std::io::BufReader;

#[derive(Debug, PartialEq)]
enum Step {
    Key(String),
    Index(usize),
    Wildcard,
}

/// Returns the values `query` matches in the file, or `None` when the caller must parse the
/// whole document: the path is not a simple one, or reading or parsing failed.
pub(crate) fn query_file(file_path: &str, query: &str) -> Option<Vec<Value>> {
    let steps = parse_simple(query)?;
    let file = File::open(file_path).ok()?;
    let mut de = serde_json::Deserializer::from_reader(BufReader::new(file));
    let mut out = Vec::new();
    Walk {
        steps: &steps,
        out: &mut out,
    }
    .deserialize(&mut de)
    .ok()?;
    de.end().ok()?;
    Some(out)
}

/// Accepts `$` followed by one or more of `.name`, `['name']`, `["name"]`, `[N]`, `.*` and
/// `[*]`, where `name` is ASCII letters, digits and `_` and does not start with a digit.
fn parse_simple(query: &str) -> Option<Vec<Step>> {
    let mut rest = query.strip_prefix('$')?;
    let mut steps = Vec::new();
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('.') {
            if let Some(after) = after.strip_prefix('*') {
                steps.push(Step::Wildcard);
                rest = after;
            } else {
                let end = after
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .unwrap_or(after.len());
                let (name, after) = after.split_at(end);
                if !is_name(name) {
                    return None;
                }
                steps.push(Step::Key(name.to_string()));
                rest = after;
            }
        } else {
            let (inner, after) = rest.strip_prefix('[')?.split_once(']')?;
            steps.push(parse_bracket(inner)?);
            rest = after;
        }
    }
    (!steps.is_empty()).then_some(steps)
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
    let canonical = !inner.is_empty()
        && inner.len() <= 15
        && inner.bytes().all(|b| b.is_ascii_digit())
        && (inner == "0" || !inner.starts_with('0'));
    if !canonical {
        return None;
    }
    inner.parse().ok().map(Step::Index)
}

fn is_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Parses one value, pushing what the remaining steps match inside it onto `out`.
struct Walk<'a> {
    steps: &'a [Step],
    out: &'a mut Vec<Value>,
}

impl<'de> DeserializeSeed<'de> for Walk<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        if self.steps.is_empty() {
            self.out
                .push(<Value as serde::Deserialize>::deserialize(deserializer)?);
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
        let Some((step, steps)) = self.steps.split_first() else {
            return Ok(());
        };
        match step {
            Step::Key(wanted) => {
                // A repeated key replaces the earlier one, as it does in a parsed `Value`.
                let mut found = Vec::new();
                while let Some(key) = map.next_key::<String>()? {
                    if key == *wanted {
                        found.clear();
                        map.next_value_seed(Walk {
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
                // `Map` gives repeated keys the same order and replacement as a parsed `Value`.
                let mut by_key = Map::new();
                while let Some(key) = map.next_key::<String>()? {
                    let mut found = Vec::new();
                    map.next_value_seed(Walk {
                        steps,
                        out: &mut found,
                    })?;
                    by_key.insert(key, Value::Array(found));
                }
                for (_, found) in by_key {
                    if let Value::Array(mut found) = found {
                        self.out.append(&mut found);
                    }
                }
            }
            Step::Index(_) => {
                while map.next_key_seed(Skip)?.is_some() {
                    map.next_value_seed(Skip)?;
                }
            }
        }
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        let Some((step, steps)) = self.steps.split_first() else {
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
struct Skip;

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
    ];

    fn file_with(bytes: &[u8]) -> tempfile::NamedTempFile {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(bytes).unwrap();
        file
    }

    #[test]
    fn matches_the_full_parse_on_every_document_and_path() {
        for document in DOCUMENTS {
            let file = file_with(document.as_bytes());
            let value: Value = serde_json::from_str(document).unwrap();
            for query in QUERIES {
                let expected: Vec<Value> =
                    value.query(query).unwrap().into_iter().cloned().collect();
                let actual = query_file(file.path().to_str().unwrap(), query)
                    .unwrap_or_else(|| panic!("not streamed: {query} on {document}"));
                // Compare serialized text so that object key order counts.
                assert_eq!(
                    serde_json::to_string(&actual).unwrap(),
                    serde_json::to_string(&expected).unwrap(),
                    "{query} on {document}"
                );
            }
        }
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
            for query in ["$.a", "$.*", "$[0]"] {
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
            "$..a",
            "$[-1]",
            "$[01]",
            "$[0:2]",
            "$[0,1]",
            "$['a','b']",
            "$[?(@.a > 1)]",
            "$['a b']",
            "$.1a",
            "$.a ",
            "$ .a",
            "a.b",
            "$.",
            "$[",
            "$[]",
        ] {
            assert_eq!(parse_simple(query), None, "{query}");
        }
    }
}
