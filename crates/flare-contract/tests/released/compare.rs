//! The comparison of flare's API schema with the copy of its last release. RUST-10: it reads
//! only the keywords that schemars writes, and fails on any other. A changed `const`, `format`,
//! limit or `$ref` breaks both ways, and a new variant breaks nothing. It moves to crumbkit-test,
//! which compares only what a command prints, once a second repository has an API schema.

use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// The breaks by place, or why the schemas cannot be compared.
type Found = Result<BTreeMap<String, String>, String>;

/// The keywords the comparison reads; the first four change no shape.
const KNOWN: &str = "title description default $comment $ref additionalProperties anyOf const \
                     format items maximum minimum oneOf properties required type";

/// Each place, as a JSON pointer, where `now` breaks the released `was`. Clients send `asks`, and
/// send and get back `both`; the rest are replies, and a type is read as its users are. A reply's
/// fields may not go, become optional or change type, and it gains a field only where readers
/// ignore unknown ones. A request may not require a new field or refuse a value it accepted.
pub(crate) fn breaks(was: &Value, now: &Value, asks: &[&str], both: &[&str]) -> Found {
    let defs = |schema: &Value| schema["$defs"].as_object().cloned().unwrap_or_default();
    let mut walk = Walk::default();
    (walk.old, walk.new) = (defs(was), defs(now));
    for (name, schema) in walk.old.iter().chain(&walk.new) {
        known(schema, &format!("/$defs/{name}"))?;
    }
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

/// The problems of `found` against `breaks.json`: each break no entry admits,
/// each entry without a date, place or reason, and each that admits none.
pub(crate) fn unadmitted(found: &BTreeMap<String, String>, breaks: &Value) -> Vec<String> {
    let (mut ok, mut problems) = (BTreeSet::new(), Vec::new());
    for entry in list(breaks, "breaks") {
        let text = |key| entry[key].as_str().filter(|text| !text.is_empty());
        let digits = |p: &str| p.bytes().all(|b| b.is_ascii_digit()).then_some(p.len());
        let date = text("date").filter(|date| date.split('-').map(digits).eq([4, 2, 2].map(Some)));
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

/// Fails on a keyword outside `KNOWN`.
fn known(schema: &Value, at: &str) -> Result<(), String> {
    for (key, value) in schema.as_object().into_iter().flatten() {
        let here = format!("{at}/{key}");
        if !KNOWN.split_whitespace().any(|known| known == key) {
            return Err(format!("{here}: compare.rs does not read this keyword"));
        }
        let fields = value.as_object().filter(|_| key == "properties");
        let variants = list(schema, key).filter(|_| key.ends_with("Of"));
        let inner = fields.into_iter().flat_map(Map::values).chain(variants);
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
    let found = found.or_else(|| fields.find_map(tag));
    let found = found.or_else(|| pick("type"));
    found.unwrap_or_else(|| index.to_string())
}

fn target(schema: &Value) -> Option<&str> {
    schema["$ref"].as_str()?.strip_prefix("#/$defs/")
}

/// The walk that compares the definitions both schemas share.
#[derive(Default)]
struct Walk {
    old: Map<String, Value>,
    new: Map<String, Value>,
    found: BTreeMap<String, String>,
    /// Each definition compared, as a request or not.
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
        let types = |schema: &Value| -> Option<BTreeSet<String>> {
            let one = Some(&schema["type"]).filter(|one| one.is_string());
            let all = list(schema, "type").chain(one).map(Value::to_string);
            schema.get("type").map(|_| all.collect())
        };
        // Whether `from` allows a type `to` does not; no `type` allows all.
        let lost = |from: &Option<BTreeSet<_>>, to: &Option<BTreeSet<_>>| match (from, to) {
            (_, None) => false,
            (None, Some(_)) => true,
            (Some(from), Some(to)) => !from.is_subset(to),
        };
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
        let here = format!("{at}/items");
        match (was.get("items"), now.get("items")) {
            (Some(old), Some(new)) => self.schema(old, new, &here),
            (old, new) => self.hit(here, new.is_some(), old.is_some(), "it changed"),
        }
        self.object(was, now, at);
        for keyword in ["anyOf", "oneOf"] {
            let variants = |schema| -> BTreeMap<String, &Value> {
                let all = list(schema, keyword).enumerate();
                all.map(|(index, each)| (key(each, index), each)).collect()
            };
            let new = variants(now);
            for (name, variant) in variants(was) {
                let here = format!("{at}/{keyword}/{name}");
                match new.get(&name) {
                    Some(now) => self.schema(variant, now, &here),
                    None => self.hit(here, true, false, "the variant is gone"),
                }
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
