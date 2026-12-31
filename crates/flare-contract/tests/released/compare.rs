//! The comparison of flare's API schema with its released copy. It reads only the keywords that
//! schemars writes and fails on any other. A moved `$ref` breaks both ways; a `const`, `format` or
//! limit breaks a request when it is added or changed, and a reply when it is removed or changed.

use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// The breaks by place, or why the schemas cannot be compared.
type Found = Result<BTreeMap<String, String>, String>;

const KNOWN: &str = "title description default $comment $ref additionalProperties anyOf const \
                     format items maximum minimum oneOf properties required type";

/// Each place where `now` breaks `was`. Clients send `asks`, and send and get back `both`; the
/// rest are replies. A reply's required fields may not go or become optional, no field may gain
/// a type, and a new variant must be a value. A request may not require a field or refuse a value.
pub(crate) fn breaks(was: &Value, now: &Value, asks: &[&str], both: &[&str]) -> Found {
    known(was, "").and(known(now, ""))?;
    let defs = |schema: &Value| schema["$defs"].as_object().cloned().unwrap_or_default();
    let mut walk = Walk::default();
    (walk.old, walk.new) = (defs(was), defs(now));
    let named: Vec<&str> = asks.iter().chain(both).copied().collect();
    if let Some(missing) = named.iter().find(|name| !walk.old.contains_key(**name)) {
        return Err(format!("{missing} is not a released definition"));
    }
    for name in &named {
        walk.def(name, true);
    }
    let mut replies: Vec<String> = walk.old.keys().cloned().collect();
    replies.retain(|name| !walk.seen.contains(&(name.clone(), true)));
    replies.extend(both.iter().map(|name| (*name).to_owned()));
    for name in &replies {
        walk.def(name, false);
    }
    Ok(walk.found)
}

/// The problems of `found` against `breaks.json`: unadmitted breaks, bad entries, unused entries.
pub(crate) fn unadmitted(found: &BTreeMap<String, String>, breaks: &Value) -> Vec<String> {
    let (mut ok, mut problems) = (BTreeSet::new(), Vec::new());
    for entry in list(breaks, "breaks") {
        let text = |key| entry[key].as_str().filter(|text| !text.is_empty());
        let part = |(p, (len, max)): (&str, (usize, u32))| {
            p.len() == len && p.parse().is_ok_and(|n: u32| (1..=max).contains(&n))
        };
        let parts = |date: &str| date.split('-').zip([(4, 9999), (2, 12), (2, 31)]).all(part);
        let date = text("date").filter(|d| d.len() == 10 && !d.contains('+') && parts(d));
        match (text("at"), date, text("reason")) {
            (Some(at), Some(_), Some(_)) if found.contains_key(at) => _ = ok.insert(at),
            (Some(at), Some(_), Some(_)) => problems.push(format!("{at} admits no break")),
            _ => problems.push(format!("{entry} needs a YYYY-MM-DD date, `at` and reason")),
        }
    }
    let admit = "admit it in schema/released/breaks.json with its date, `at` and reason";
    let left = found.iter().filter(|(at, _)| !ok.contains(at.as_str()));
    problems.extend(left.map(|(at, what)| format!("{at}: {what}. Restore it, or {admit}")));
    problems
}

/// Fails on an unknown keyword, `$defs` below the root, a map, an `items` list or two equal keys.
fn known(schema: &Value, at: &str) -> Result<(), String> {
    for (key, value) in schema.as_object().into_iter().flatten() {
        let here = format!("{at}/{key}");
        let root = at.is_empty() && (key == "$defs" || key == "$schema");
        let odd = (key == "additionalProperties" && *value != json!(false))
            || (key == "items" && !value.is_object())
            || variants(schema, key).len() < list(schema, key).count();
        if odd || !(root || KNOWN.split_whitespace().any(|known| known == key)) {
            return Err(format!("{here}: compare.rs cannot read this"));
        }
        let named = key == "properties" || key == "$defs";
        for (name, field) in value.as_object().filter(|_| named).into_iter().flatten() {
            known(field, &format!("{here}/{name}"))?;
        }
        let inner = list(schema, key).filter(|_| key.ends_with("Of"));
        let mut inner = inner.chain((key == "items").then_some(value));
        inner.try_for_each(|inner| known(inner, &here))?;
    }
    Ok(())
}

fn list<'a>(schema: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    schema[key].as_array().into_iter().flatten()
}

/// What matches a variant across schemas: its `const`, `$ref`, tag or type.
fn key(variant: &Value, index: usize) -> String {
    let text = |value: &Value| value.as_str().map_or(value.to_string(), str::to_owned);
    let mut fields = variant["properties"].as_object().into_iter().flatten();
    let tag = |(name, field): (_, &Value)| Some(format!("{name}={}", text(field.get("const")?)));
    let pick = |key| Some(format!("{key}:{}", text(variant.get(key)?)));
    let found = pick("const").or_else(|| Some(format!("ref:{}", target(variant)?)));
    let found = found.or_else(|| fields.find_map(tag)).or(pick("type"));
    found.unwrap_or_else(|| index.to_string())
}

/// The variants under `keyword` by their key; `items` is a list of one.
fn variants<'a>(schema: &'a Value, keyword: &str) -> BTreeMap<String, &'a Value> {
    let all = list(schema, keyword).chain(schema.get(keyword).filter(|it| it.is_object()));
    all.enumerate().map(|(i, v)| (key(v, i), v)).collect()
}

fn target(schema: &Value) -> Option<&str> {
    schema["$ref"].as_str()?.strip_prefix("#/$defs/")
}

#[derive(Default)]
struct Walk {
    old: Map<String, Value>,
    new: Map<String, Value>,
    found: BTreeMap<String, String>,
    seen: BTreeSet<(String, bool)>,
    request: bool,
}

impl Walk {
    /// Records a break when a request narrows or a reply widens.
    fn hit(&mut self, at: String, narrowed: bool, widened: bool, what: &str) {
        if (self.request && narrowed) || (!self.request && widened) {
            self.found.entry(at).or_insert_with(|| what.to_owned());
        }
    }

    fn def(&mut self, name: &str, request: bool) {
        self.request = request;
        let first = self.seen.insert((name.to_owned(), request));
        let at = format!("/$defs/{name}");
        match (self.old.get(name).cloned(), self.new.get(name).cloned()) {
            (Some(was), Some(now)) if first => self.schema(&was, &now, &at),
            (Some(_), None) if first => self.hit(at, true, true, "the definition is gone"),
            _ => {}
        }
    }

    fn schema(&mut self, was: &Value, now: &Value, at: &str) {
        let types = |schema: &Value| -> BTreeSet<String> {
            let one = Some(&schema["type"]).filter(|one| !one.is_array());
            let all = list(schema, "type").chain(one);
            all.map(Value::to_string).collect()
        };
        // No `type` reads as JSON `null`, unquoted, which allows every type.
        let lost = |a: &BTreeSet<String>, b: &BTreeSet<_>| !b.contains("null") && !a.is_subset(b);
        let (old, new, here) = (types(was), types(now), format!("{at}/type"));
        self.hit(here, lost(&old, &new), lost(&new, &old), "the type changed");
        for keyword in "$ref const format minimum maximum additionalProperties".split(' ') {
            let (old, new) = (was.get(keyword), now.get(keyword));
            // A moved `$ref` is compared nowhere else; an opened object breaks no reader.
            let (moved, opened) = (keyword == "$ref", keyword == "additionalProperties");
            let (narrowed, widened) = (new.is_some() || moved, (old.is_some() && !opened) || moved);
            if old != new {
                self.hit(format!("{at}/{keyword}"), narrowed, widened, "it changed");
            }
        }
        if let Some(name) = target(was).filter(|_| was.get("$ref") == now.get("$ref")) {
            self.def(name, self.request);
        }
        self.object(was, now, at);
        for keyword in ["anyOf", "oneOf", "items"] {
            let (old, new) = (variants(was, keyword), variants(now, keyword));
            let (here, moved) = (format!("{at}/{keyword}"), old.is_empty() != new.is_empty());
            self.hit(here.clone(), moved, moved, "it appeared or went");
            for (name, variant) in &old {
                match new.get(name) {
                    Some(now) => self.schema(variant, now, &format!("{here}/{name}")),
                    None => self.hit(format!("{here}/{name}"), true, false, "the variant is gone"),
                }
            }
            let had: BTreeSet<String> = old.values().flat_map(|variant| types(variant)).collect();
            for (name, variant) in new.iter().filter(|(name, _)| !old.contains_key(*name)) {
                let at = format!("{here}/{name}");
                // A value needs a type of its own: a bare `$ref` puts the no-type `null` in `had`.
                let (has, constant) = (types(variant), variant.get("const").is_some());
                let value = constant && !has.contains("null") && has.is_subset(&had);
                self.hit(at, false, !value, "only a new value is safe");
            }
        }
    }

    fn object(&mut self, was: &Value, now: &Value, at: &str) {
        let fields = |s: &Value| s["properties"].as_object().cloned().unwrap_or_default();
        let needs = |schema: &Value, name: &str| list(schema, "required").any(|each| each == name);
        let closed = |schema: &Value| schema["additionalProperties"] == json!(false);
        let (old, new) = (fields(was), fields(now));
        for (name, field) in &old {
            let (here, needed) = (format!("{at}/properties/{name}"), needs(was, name));
            match new.get(name) {
                Some(now) => self.schema(field, now, &here),
                None => self.hit(here.clone(), closed(now), needed, "the field is gone"),
            }
            let optional = needed && new.contains_key(name) && !needs(now, name);
            self.hit(here, false, optional, "the field became optional");
        }
        for name in list(now, "required").filter_map(Value::as_str) {
            let here = format!("{at}/required/{name}");
            self.hit(here, !needs(was, name), false, "the field became required");
        }
        for name in new.keys().filter(|name| !old.contains_key(*name)) {
            let here = format!("{at}/properties/{name}");
            self.hit(here, false, closed(was), "a reader refuses this new field");
        }
    }
}
