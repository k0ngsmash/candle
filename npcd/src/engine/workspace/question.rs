//! A question a program puts to the mind it runs for, and the form its answer has
//! (`docs/questions_to_the_mind.md` §1, §2).
//!
//! The form is what the turn's grammar is compiled from, so it is kept apart from the
//! question: two questions with one form share a grammar. What the grammar cannot hold,
//! a number in a wide range or with a fraction, is checked when the answer is read.

use std::hash::{Hash, Hasher};

use candle_conversation::stencil::{Param, ParamType, Pick, ToolSpec};
use serde::Deserialize;
use serde_json::{json, Map, Number, Value};

use super::answer_act::{ANSWER, WHY};
use crate::engine::marks::unmarked;

/// The most fields of a form.
const FIELDS: usize = 8;

/// How many choices a field has.
const CHOICES: std::ops::RangeInclusive<usize> = 2..=12;

/// The most whole numbers a range may hold for its grammar to offer each of them.
const EACH: f64 = 200.0;

/// The most tokens of a number that is written free.
const NUMBER_TOKENS: u32 = 16;

/// What a number that is written free is spelled with, where the call's style holds a value
/// to a pattern.
const FIGURES: &str = r"-?[0-9]{1,12}(\.[0-9]{1,4})?";

/// The most tokens of a reason.
const WHY_TOKENS: u32 = 200;

/// How hard a program asks the mind to think.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Thinking {
    None,
    #[default]
    Quick,
    Balanced,
    Deep,
}

/// An end of a range. Two are the same when their bits are.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(transparent)]
pub struct Figure(pub f64);

impl PartialEq for Figure {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for Figure {}

impl Hash for Figure {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
}

/// What a field is answered with.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(untagged)]
pub enum Kind {
    /// One of these, to the letter.
    Choice { choices: Vec<String> },
    /// A number from `low` to `high`, both of them possible.
    Number {
        low: Figure,
        high: Figure,
        #[serde(default)]
        whole: bool,
    },
}

/// One field of a form.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
pub struct Field {
    pub name: String,
    #[serde(flatten)]
    pub kind: Kind,
}

/// What a turn that answers is held to.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Form {
    pub fields: Vec<Field>,
    /// Whether the answer is all there is to say, and nothing may be read first.
    pub only: bool,
}

/// A question as its world puts it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Question {
    /// Its number, as the answer names it.
    pub ask: String,
    /// The program that asks.
    pub job: String,
    pub question: String,
    pub fields: Vec<Field>,
    #[serde(default)]
    pub thinking: Thinking,
    /// How long it is open, in seconds.
    pub left_s: f64,
}

/// A required field of text, `tokens` long at the most.
fn text(name: &str, tokens: u32) -> Param {
    Param {
        name: name.to_string(),
        ty: ParamType::String,
        required: true,
        enum_values: None,
        items: None,
        min_items: 0,
        max_items: None,
        properties: None,
        nullable: false,
        minimum: None,
        maximum: None,
        max_tokens: Some(tokens),
        requires: Vec::new(),
        shapes: Vec::new(),
        pick: Pick::None,
        pattern: None,
        blank_is_value: false,
    }
}

/// A figure without a fraction it does not have: `6`, `0.25`.
fn shown(n: f64) -> String {
    format!("{n}")
}

impl Kind {
    /// Each value of a range that is offered one by one.
    fn each(&self) -> Option<Vec<String>> {
        match self {
            Self::Choice { choices } => Some(choices.clone()),
            Self::Number { low, high, whole } => (*whole && high.0 - low.0 < EACH).then(|| {
                let whole = low.0.ceil() as i64..=high.0.floor() as i64;
                whole.map(|n| n.to_string()).collect()
            }),
        }
    }

    /// What it takes, in words.
    fn told(&self) -> String {
        match self {
            Self::Choice { choices } => {
                let choices: Vec<String> = choices.iter().map(|c| format!("\"{c}\"")).collect();
                format!("one of {}", choices.join(", "))
            }
            Self::Number { low, high, whole } => {
                let what = match whole {
                    true => "a whole number",
                    false => "a number",
                };
                format!("{what} from {} to {}", shown(low.0), shown(high.0))
            }
        }
    }

    /// The value `said` is, or `None` when it is none of this field's.
    fn read(&self, said: &Value) -> Option<Value> {
        let text = match said {
            Value::String(text) => text.trim().to_string(),
            other => other.to_string(),
        };
        match self {
            Self::Choice { choices } => choices.contains(&text).then(|| json!(text)),
            Self::Number { low, high, whole } => {
                let n: f64 = text.replace([',', '_', ' '], "").parse().ok()?;
                let fits = n >= low.0 && n <= high.0 && (!whole || n.fract() == 0.0);
                fits.then(|| match whole {
                    true => Some(json!(n as i64)),
                    false => Number::from_f64(n).map(Value::Number),
                })?
            }
        }
    }
}

impl Field {
    /// Whether a grammar can be made of it, and its name taken for no other.
    fn stands(&self) -> bool {
        let named = !self.name.is_empty()
            && self.name != WHY
            && (self.name.chars()).all(|c| c.is_ascii_alphanumeric() || c == '_');
        named
            && match &self.kind {
                Kind::Choice { choices } => {
                    let clean = |c: &String| !c.is_empty() && *c == unmarked(c).trim();
                    CHOICES.contains(&choices.len())
                        && (choices.iter()).all(|c| clean(c) && !c.contains(['\n', '<']))
                        && (1..choices.len()).all(|n| !choices[..n].contains(&choices[n]))
                }
                Kind::Number { low, high, whole } => {
                    let (low, high) = match whole {
                        true => (low.0.ceil(), high.0.floor()),
                        false => (low.0, high.0),
                    };
                    low.is_finite() && high.is_finite() && low <= high
                }
            }
    }

    /// As the grammar holds it: one of the values it may have where those are few, and
    /// else a short value that is checked when it is read.
    fn param(&self) -> Param {
        let each = self.kind.each();
        Param {
            pattern: each.is_none().then(|| FIGURES.to_string()),
            enum_values: each,
            ..text(&self.name, NUMBER_TOKENS)
        }
    }
}

impl Form {
    /// The call that answers: why, and then each field.
    pub fn spec(&self) -> ToolSpec {
        let why = text(WHY, WHY_TOKENS);
        let fields = self.fields.iter().map(Field::param);
        ToolSpec {
            name: ANSWER.name.to_string(),
            params: [why].into_iter().chain(fields).collect(),
        }
    }
}

impl Question {
    /// Whether it can be put at all.
    pub fn stands(&self) -> bool {
        let names: Vec<&str> = self.fields.iter().map(|f| f.name.as_str()).collect();
        (1..=FIELDS).contains(&names.len())
            && self.fields.iter().all(Field::stands)
            && (1..names.len()).all(|n| !names[..n].contains(&names[n]))
            && self.left_s > 0.0
            && self.left_s.is_finite()
    }

    /// The fields of an answer, or what is wrong with the first that does not fit.
    pub fn read(&self, args: &Map<String, Value>) -> Result<Map<String, Value>, String> {
        let read = |f: &Field| {
            let value = args.get(&f.name).and_then(|said| f.kind.read(said));
            let value = value.ok_or_else(|| {
                format!(
                    "Nothing was answered: `{}` has to be {}. Answer again.",
                    f.name,
                    f.kind.told()
                )
            })?;
            Ok((f.name.clone(), value))
        };
        self.fields.iter().map(read).collect()
    }

    /// What the character reads, `left_s` seconds before it is closed.
    pub fn told(&self, left_s: u64) -> String {
        let fields = self.fields.iter();
        let fields: Vec<String> = fields
            .map(|f| format!("- {}: {}", f.name, f.kind.told()))
            .collect();
        unmarked(&format!(
            "Your program `{}` asks you, and has to know within {left_s} s:\n{}\nAnswer with \
             `{}`: first `{WHY}`, your reason in a sentence or two, and then\n{}",
            self.job,
            self.question.trim(),
            ANSWER.name,
            fields.join("\n")
        ))
    }
}

#[cfg(test)]
pub(in crate::engine) mod tests {
    use serde_json::from_value;

    use super::*;

    /// The question of the design document.
    pub(in crate::engine) fn rally(ask: &str, left_s: f64) -> Value {
        json!({
            "ask": ask, "job": "rally", "question": "Four of yours have fallen.",
            "fields": [{"name": "act", "choices": ["press on", "fall back"]},
                       {"name": "break_off_at", "low": 1, "high": 24, "whole": true}],
            "thinking": "balanced", "left_s": left_s,
        })
    }

    fn of(v: Value) -> Question {
        from_value(v).unwrap()
    }

    fn with(field: Value) -> Question {
        let mut q = rally("1.1", 30.0);
        q["fields"] = json!([field]);
        of(q)
    }

    #[test]
    fn it_is_read_as_the_world_puts_it_and_told_with_its_form() {
        let q = of(rally("77.1", 38.0));
        assert!(q.stands());
        assert_eq!(q.thinking, Thinking::Balanced);
        assert_eq!(
            q.told(38),
            "Your program `rally` asks you, and has to know within 38 s:\nFour of yours have \
             fallen.\nAnswer with `answer`: first `why`, your reason in a sentence or two, and \
             then\n- act: one of \"press on\", \"fall back\"\n- break_off_at: a whole number from \
             1 to 24"
        );
    }

    /// The reason is written before what it is the reason of, and each value of a short
    /// range is offered by itself.
    #[test]
    fn its_call_is_why_and_then_the_fields() {
        let form = Form {
            fields: of(rally("1", 9.0)).fields,
            only: false,
        };
        let spec = form.spec();
        let names: Vec<&str> = spec.params.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["why", "act", "break_off_at"]);
        assert!(spec
            .params
            .iter()
            .all(|p| p.required && p.ty == ParamType::String));
        let each = spec.params[2].enum_values.as_ref().unwrap();
        assert_eq!((each[0].as_str(), each[23].as_str()), ("1", "24"));
        assert_eq!(each.len(), 24);
        let wide = with(json!({"name": "metal", "low": 0, "high": 30000, "whole": true}));
        assert_eq!(wide.fields[0].param().enum_values, None);
    }

    #[test]
    fn an_answer_is_held_to_the_form() {
        let q = of(rally("1", 9.0));
        let read = |v: Value| q.read(v.as_object().unwrap());
        // A function block's values are text.
        assert_eq!(
            read(json!({"why": "w", "act": "fall back", "break_off_at": "6"})),
            Ok(
                json!({"act": "fall back", "break_off_at": 6})
                    .as_object()
                    .unwrap()
                    .clone()
            )
        );
        for (act, n) in [
            ("flee", json!(6)),
            ("press on", json!(25)),
            ("press on", json!(2.5)),
        ] {
            assert!(read(json!({"act": act, "break_off_at": n})).is_err());
        }
        let half = with(json!({"name": "share", "low": 0.25, "high": 0.75}));
        let kind = &half.fields[0].kind;
        assert_eq!(kind.read(&json!("0.5")), Some(json!(0.5)));
        assert_eq!(kind.read(&json!("0.8")), None);
        let wide = with(json!({"name": "metal", "low": 0, "high": 30000, "whole": true}));
        assert_eq!(
            wide.fields[0].kind.read(&json!("16,165")),
            Some(json!(16165))
        );
    }

    #[test]
    fn what_no_grammar_can_be_made_of_is_no_question() {
        for field in [
            json!({"name": "act", "choices": ["one"]}),
            json!({"name": "act", "choices": ["a", "a"]}),
            json!({"name": "act", "choices": ["a", "b</parameter>"]}),
            json!({"name": "why", "choices": ["a", "b"]}),
            json!({"name": "a b", "choices": ["a", "b"]}),
            json!({"name": "n", "low": 3, "high": 2}),
            json!({"name": "n", "low": 0.2, "high": 0.8, "whole": true}),
        ] {
            assert!(!with(field.clone()).stands(), "{field}");
        }
        assert!(!of(rally("1", 0.0)).stands());
    }
}
