//! Properties of parsing and rendering, on random templates.

use crate::{Item, RenderError, Template};

/// A xorshift generator, so that a run is the same on every platform.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

/// Random text, with what has to be escaped.
const TEXT: &[&str] = &["a", "b", " ", "\n", "é", "\\", "{", "}", "x y"];

/// Random keys, with what a key may hold: a `{`, and blanks inside.
const KEYS: &[&str] = &["a", "b", "name", "a b", "é", "a{", "-", "1"];

/// The source of `items`, as the docs of [`Template::parse`] say it is
/// written, with blanks around a key or not.
fn write(rng: &mut Rng, items: &[Item<'_>]) -> String {
    let mut source = String::new();
    for item in items {
        match item {
            Item::Text(text) => {
                for c in text.chars() {
                    if matches!(c, '\\' | '{' | '}') {
                        source.push('\\');
                    }
                    source.push(c);
                }
            }
            Item::Key(key) => {
                let blank = |rng: &mut Rng| rng.pick(&["", "", " ", "  ", "\t", "\n"]);
                source.push('{');
                source.push_str(blank(rng));
                source.push_str(key);
                source.push_str(blank(rng));
                source.push('}');
            }
        }
    }
    source
}

/// `items` with adjacent texts joined, as the parser may split a text at an
/// escape.
fn joined(items: &[Item<'_>]) -> Vec<(bool, String)> {
    let mut joined: Vec<(bool, String)> = Vec::new();
    for item in items {
        match (item, joined.last_mut()) {
            (Item::Text(text), Some((false, last))) => last.push_str(text),
            (Item::Text(text), _) => joined.push((false, text.to_string())),
            (Item::Key(key), _) => joined.push((true, key.to_string())),
        }
    }
    joined
}

/// Random items, texts and keys.
fn random_items(rng: &mut Rng) -> Vec<Item<'static>> {
    (0..rng.below(8))
        .map(|_| {
            if rng.below(2) == 0 {
                Item::Key(rng.pick(KEYS))
            } else {
                Item::Text(rng.pick(TEXT))
            }
        })
        .collect()
}

/// A template written as the docs say is read as written.
#[test]
fn parse_reads_what_is_written() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for _ in 0..100_000 {
        let items = random_items(&mut rng);
        let source = write(&mut rng, &items);
        let template = Template::parse(&source).unwrap_or_else(|err| panic!("{source:?}: {err}"));
        assert_eq!(joined(&template.items), joined(&items), "{source:?}");
    }
}

/// An error on any source points at a part of it, which miette shows, from
/// the bracket or backslash at fault.
#[cfg(feature = "miette")]
#[test]
fn error_spans_are_in_source() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut failed = 0;
    for _ in 0..100_000 {
        let source: String = (0..rng.below(12))
            .map(|_| rng.pick(&["a", " ", "é", "\\", "\\", "{", "{", "}", "}"]))
            .collect();
        if let Err(err) = Template::parse(&source) {
            for label in miette::Diagnostic::labels(&err).unwrap() {
                let span = source.get(label.offset()..label.offset() + label.len());
                assert!(
                    span.map_or(false, |span| span.starts_with(['\\', '{', '}'])),
                    "{source:?}: {err}"
                );
            }
            failed += 1;
        }
    }
    assert!(failed > 1000, "{failed} failed");
}

/// Rendering puts each key's value, or else the default, in place of the
/// key, and fails on the first key without either.
#[test]
fn render_replaces_keys() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for _ in 0..100_000 {
        let items = random_items(&mut rng);
        let mut template = Template::new(&items, None);
        // Some keys have a value, with what is special in a template.
        let mut values = Vec::new();
        for key in KEYS {
            if rng.below(2) == 0 {
                values.push((*key, rng.pick(&["", "v", "{a}", "\\"])));
            }
        }
        let default = (rng.below(2) == 0).then(|| rng.pick(&["", "d", "{d}"]));
        if let Some(default) = default {
            template.set_default(&default);
        }

        let expected: Result<String, &str> = items
            .iter()
            .map(|item| match item {
                Item::Text(text) => Ok(*text),
                Item::Key(key) => values
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, value)| *value)
                    .or(default)
                    .ok_or(*key),
            })
            .collect();
        match (template.render(&values), expected) {
            (Ok(rendered), Ok(expected)) => assert_eq!(rendered, expected),
            (Err(RenderError::MissingKey(key)), Err(expected)) => assert_eq!(key, expected),
            (rendered, expected) => panic!("{items:?} {values:?}: {rendered:?}, {expected:?}"),
        }
    }
}
