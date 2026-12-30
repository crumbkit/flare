//! The comparison of flare's API schema with the copy of its last release.
//!
//! RUST-10: it reads only the keywords in `KNOWN`, which schemars writes for
//! flare's types, and fails on any other. A changed `const`, `format`, limit
//! or `$ref` breaks both directions, so a renamed definition or a wider range
//! is a break. crumbkit-test's released shape check reads only the documents
//! a command prints; this moves there once a second repository publishes an
//! API schema file.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

/// The keywords that describe a value and change no shape.
const ANNOTATIONS: &str = "title description default $comment";

/// The keywords the comparison reads.
const KNOWN: &str = "$ref additionalProperties anyOf const format items maximum minimum oneOf \
                     properties required type";

/// Each place where `current` breaks `released`, as a JSON pointer into
/// `released`, with what changed. `requests` names what clients send, and
/// `both` what clients send and get back; the rest are replies. A
/// definition that a request or reply uses is one too. A reply may only
/// narrow, or gain a field where unknown fields are read; a request may
/// only widen.
///
/// # Errors
///
/// Fails on a keyword outside `KNOWN`, and when `requests` or `both` names
/// a definition that the release lacks.
pub(crate) fn breaks(
    released: &Value,
    current: &Value,
    requests: &[&str],
    both: &[&str],
) -> Result<BTreeMap<String, String>, String> {
    let defs = |schema: &Value| schema["$defs"].as_object().cloned().unwrap_or_default();
    let (old, new) = (defs(released), defs(current));
    let (mut used, mut unused) = (BTreeSet::new(), BTreeSet::new());
    for (name, schema) in &old {
        known(schema, &format!("/$defs/{name}"), &mut used)?;
    }
    for (name, schema) in &new {
        known(schema, &format!("/$defs/{name}"), &mut unused)?;
    }
    let named: Vec<&str> = requests.iter().chain(both).copied().collect();
    if let Some(missing) = named.iter().find(|name| !old.contains_key(**name)) {
        return Err(format!("{missing} is not a released definition"));
    }
    let mut walk = Walk {
        old: old.clone(),
        new,
        ..Walk::default()
    };
    for name in named {
        walk.def(name, true, false);
    }
    walk.request = false;
    let asked: BTreeSet<String> = walk.seen.iter().map(|(name, ..)| name.clone()).collect();
    // The replies are the definitions that no request reaches and no other
    // definition uses, so each is reached once with what it sits beside.
    for name in old
        .keys()
        .filter(|name| !asked.contains(*name) && !used.contains(*name))
    {
        walk.def(name, false, false);
    }
    both.iter().for_each(|name| walk.def(name, false, false));
    Ok(walk.found)
}

/// The problems of `found` against `breaks.json`: each break that no entry
/// admits, each entry without a date, place or reason, and each entry that
/// admits no break.
pub(crate) fn unadmitted(found: &BTreeMap<String, String>, breaks: &Value) -> Vec<String> {
    let (mut admitted, mut problems) = (BTreeSet::new(), Vec::new());
    for entry in list(breaks, "breaks") {
        let text = |key| entry[key].as_str().filter(|text| !text.is_empty());
        let digit = |(i, byte): (usize, u8)| (byte == b'-') == matches!(i, 4 | 7);
        let digits = |date: &str| {
            date.bytes()
                .all(|byte| byte == b'-' || byte.is_ascii_digit())
        };
        let date = text("date").filter(|date| date.len() == 10 && digits(date));
        match (
            text("at"),
            date.filter(|date| date.bytes().enumerate().all(digit)),
            text("reason"),
        ) {
            (Some(at), Some(_), Some(_)) if found.contains_key(at) => _ = admitted.insert(at),
            (Some(at), Some(_), Some(_)) => problems.push(format!("{at} admits no break")),
            _ => problems.push(format!("{entry} needs a YYYY-MM-DD date, `at` and reason")),
        }
    }
    for (at, what) in found
        .iter()
        .filter(|(at, _)| !admitted.contains(at.as_str()))
    {
        problems.push(format!(
            "{at}: {what}. Restore the released shape, or admit the break in \
             schema/released/breaks.json with its date, `at` and reason"
        ));
    }
    problems
}

/// Fails on a keyword outside `KNOWN` and `ANNOTATIONS`, and collects the
/// definitions that `schema` uses.
fn known(schema: &Value, at: &str, used: &mut BTreeSet<String>) -> Result<(), String> {
    used.extend(target(schema).map(str::to_owned));
    for (key, value) in schema.as_object().into_iter().flatten() {
        let here = format!("{at}/{key}");
        if !is(KNOWN, key) && !is(ANNOTATIONS, key) {
            return Err(format!("{here}: compare.rs does not read this keyword"));
        }
        let fields = value.as_object().filter(|_| key == "properties");
        for (name, field) in fields.into_iter().flatten() {
            known(field, &format!("{here}/{name}"), used)?;
        }
        let variants = list(schema, key).filter(|_| key.ends_with("Of"));
        let items = Some(value).filter(|_| key == "items");
        variants
            .chain(items)
            .try_for_each(|inner| known(inner, &here, used))?;
    }
    Ok(())
}

/// Whether the space-separated `words` hold `word`.
fn is(words: &str, word: &str) -> bool {
    words.split_whitespace().any(|each| each == word)
}

/// The items of the array under `key`, or none.
fn list<'a>(schema: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> + Clone {
    schema
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

/// The type of a variant that holds only `type` and annotations.
fn bare(variant: &Value) -> Option<&str> {
    let mut keys = variant.as_object()?.keys();
    let bare = keys.all(|key| key == "type" || is(ANNOTATIONS, key));
    variant["type"].as_str().filter(|_| bare)
}

/// The key that matches a variant across the schemas: its `const`, `$ref`,
/// tag or bare type, or else its place.
fn key(variant: &Value, index: usize) -> String {
    let text = |value: &Value| value.as_str().map_or(value.to_string(), str::to_owned);
    let mut fields = variant["properties"].as_object().into_iter().flatten();
    let tag =
        |(name, field): (&String, &Value)| Some(format!("{name}={}", text(field.get("const")?)));
    let found = variant
        .get("const")
        .map(|value| format!("const:{}", text(value)));
    let found = found.or_else(|| Some(format!("ref:{}", target(variant)?)));
    let found = found.or_else(|| fields.find_map(tag));
    let found = found.or_else(|| Some(format!("type:{}", bare(variant)?)));
    found.unwrap_or_else(|| index.to_string())
}

/// The definition that a schema's `$ref` names.
fn target(schema: &Value) -> Option<&str> {
    schema["$ref"].as_str()?.strip_prefix("#/$defs/")
}

/// The walk that compares the definitions both schemas share, in the
/// direction `request` names.
#[derive(Default)]
struct Walk {
    old: Map<String, Value>,
    new: Map<String, Value>,
    found: BTreeMap<String, String>,
    /// Each definition compared, as a request or not, and beside a plain
    /// string or not.
    seen: BTreeSet<(String, bool, bool)>,
    request: bool,
}

impl Walk {
    /// Records a break when a request narrows or a reply widens.
    fn hit(&mut self, at: String, narrowed: bool, widened: bool, what: &str) {
        if (self.request && narrowed) || (!self.request && widened) {
            self.found.entry(at).or_insert_with(|| what.to_owned());
        }
    }

    /// Compares the definition `name` once. `open` says that it is a variant
    /// beside a plain string, as ApiCode is in ProblemDocument, so a reader
    /// takes a new variant as that string.
    fn def(&mut self, name: &str, request: bool, open: bool) {
        self.request = request;
        let (Some(was), now) = (self.old.get(name).cloned(), self.new.get(name).cloned()) else {
            return;
        };
        if self.seen.insert((name.to_owned(), request, open)) {
            let at = format!("/$defs/{name}");
            match now {
                Some(now) => self.schema(&was, &now, open, &at),
                None => self.hit(at, true, true, "the definition is gone"),
            }
        }
    }

    fn schema(&mut self, was: &Value, now: &Value, open: bool, at: &str) {
        let types = |schema: &Value| -> Option<BTreeSet<String>> {
            let one = schema.get("type").filter(|kind| kind.is_string());
            let all = list(schema, "type")
                .chain(one)
                .map(Value::to_string)
                .collect();
            schema.get("type").map(|_| all)
        };
        // Whether `from` allows a type that `to` does not; no `type` allows all.
        let lost = |from: &Option<BTreeSet<_>>, to: &Option<BTreeSet<_>>| match (from, to) {
            (_, None) => false,
            (None, Some(_)) => true,
            (Some(from), Some(to)) => !from.is_subset(to),
        };
        let (old, new) = (types(was), types(now));
        let (narrowed, widened) = (lost(&old, &new), lost(&new, &old));
        self.hit(format!("{at}/type"), narrowed, widened, "the type changed");
        for keyword in "$ref const format minimum maximum additionalProperties".split(' ') {
            let (old, new) = (was.get(keyword), now.get(keyword));
            // A moved `$ref` is compared nowhere else, and an object that
            // stops refusing unknown fields breaks no reader.
            let (moved, opened) = (keyword == "$ref", keyword == "additionalProperties");
            let widened = (old.is_some() && !opened) || moved;
            if old != new {
                self.hit(
                    format!("{at}/{keyword}"),
                    new.is_some() || moved,
                    widened,
                    "it changed",
                );
            }
        }
        if let Some(name) = target(was).filter(|_| was.get("$ref") == now.get("$ref")) {
            self.def(name, self.request, open);
        }
        match (was.get("items"), now.get("items")) {
            (Some(old), Some(new)) => self.schema(old, new, false, &format!("{at}/items")),
            (old, new) => self.hit(
                format!("{at}/items"),
                new.is_some(),
                old.is_some(),
                "it changed",
            ),
        }
        self.object(was, now, at);
        for keyword in ["anyOf", "oneOf"] {
            self.variants(was, now, open, &format!("{at}/{keyword}"), keyword);
        }
    }

    fn variants(&mut self, was: &Value, now: &Value, open: bool, at: &str, keyword: &str) {
        let variants = |schema| -> BTreeMap<String, &Value> {
            let all = list(schema, keyword).enumerate();
            all.map(|(index, variant)| (key(variant, index), variant))
                .collect()
        };
        let (old, new) = (variants(was), variants(now));
        let text: BTreeSet<&str> = old.values().filter_map(|variant| bare(variant)).collect();
        for (name, variant) in &old {
            match new.get(name) {
                Some(now) => self.schema(
                    variant,
                    now,
                    text.contains("string"),
                    &format!("{at}/{name}"),
                ),
                None => self.hit(format!("{at}/{name}"), true, false, "the variant is gone"),
            }
        }
        for (name, variant) in new.iter().filter(|(name, _)| !old.contains_key(*name)) {
            let read = open
                || variant["type"]
                    .as_str()
                    .is_some_and(|kind| text.contains(kind));
            self.hit(format!("{at}/{name}"), false, !read, "the variant is new");
        }
    }

    fn object(&mut self, was: &Value, now: &Value, at: &str) {
        let fields = |schema: &Value| {
            schema["properties"]
                .as_object()
                .cloned()
                .unwrap_or_default()
        };
        let needs = |schema: &Value, name: &str| list(schema, "required").any(|each| each == name);
        let closed = |schema: &Value| schema["additionalProperties"] == json!(false);
        let (old, new) = (fields(was), fields(now));
        for (name, field) in &old {
            let (here, needed) = (format!("{at}/properties/{name}"), needs(was, name));
            match new.get(name) {
                Some(now) => self.schema(field, now, false, &here),
                None => self.hit(here.clone(), closed(now), needed, "the field is gone"),
            }
            let optional = needed && new.contains_key(name) && !needs(now, name);
            self.hit(here, false, optional, "the field became optional");
        }
        for name in list(now, "required").filter_map(Value::as_str) {
            let at = format!("{at}/required/{name}");
            self.hit(at, !needs(was, name), false, "the field became required");
        }
        for name in new.keys().filter(|name| !old.contains_key(*name)) {
            let at = format!("{at}/properties/{name}");
            self.hit(
                at,
                false,
                closed(was),
                "a reader that refuses unknown fields gets it",
            );
        }
    }
}
