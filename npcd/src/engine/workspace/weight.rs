//! How hard a character of a workspace thinks when something wakes it
//! (`docs/world_workspace.md` §6.2).
//!
//! What woke it says it: a rest that was over asks for nothing, what it has to decide
//! about asks for thought, what much hangs on asks for a long one, and what cannot wait
//! asks for an answer at once. What the programs of a world print when it cannot wait,
//! when nothing was the matter, or when much hangs on it, the world's file says ([`WakeWords`]).

use serde::Deserialize;
use serde_json::{from_value, Value};

use super::calls::{Ended, How};
use crate::engine::event::{Event, EventKind};
use crate::engine::identity::Deliberation;

/// What stands at the head of the last line of a program that waited: what goes on.
const GOES_ON: &str = "still running:";

/// What stands at the head of the answer of a program that came to its end.
const ENDED: &str = " done after ";

/// The words a world's programs print that say how a wake is to be thought about.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WakeWords {
    /// It cannot wait for a long thought.
    pub quick: Vec<String>,
    /// Nothing was the matter.
    pub off: Vec<String>,
    /// Much hangs on it, and it can wait for a long thought.
    pub deep: Vec<String>,
    /// The program only said something for the character, which has nothing to read of it.
    pub spoke: Vec<String>,
}

impl WakeWords {
    /// As a world's file has them under `thinking`; none when it has none.
    pub fn of(file: Option<&Value>) -> Result<Self, String> {
        match file {
            None | Some(Value::Null) => Ok(Self::default()),
            Some(said) => from_value(said.clone()).map_err(|e| e.to_string()),
        }
    }

    /// Whether `answer`, what a program in front came to, is no more than that the
    /// character has spoken: one program, which ended well and first says so. Nothing in
    /// that calls for another turn.
    pub fn only_spoke(&self, answer: &str) -> bool {
        let mut lines = answer.lines().filter(|l| !l.trim().is_empty());
        let (Some(head), Some(said)) = (lines.next(), lines.next()) else {
            return false;
        };
        let is_told = |l: &str| l.starts_with(char::is_whitespace);
        let mut others = lines.take_while(|l| !l.starts_with(GOES_ON));
        head.contains(ENDED)
            && is_told(said)
            && holds(said, &self.spoke)
            && others.all(is_told)
    }
}

fn holds(line: &str, words: &[String]) -> bool {
    words.iter().any(|w| line.contains(w.as_str()))
}

/// What woke a character, the weightiest of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weight {
    /// A rest was over, and nothing else.
    Nothing,
    /// Something to take note of.
    Something,
    /// Something to decide about.
    Decision,
    /// Something to decide about on which much hangs.
    Grave,
    /// It cannot wait.
    Hurry,
}

impl Weight {
    pub fn deliberation(self) -> Deliberation {
        match self {
            Weight::Nothing => Deliberation::None,
            Weight::Something | Weight::Hurry => Deliberation::Quick,
            Weight::Decision => Deliberation::Balanced,
            Weight::Grave => Deliberation::Deep,
        }
    }

    /// The weight of `e`, the end of a program, which was a rest or was not.
    pub fn of_end(e: &Ended, rest: bool, words: &WakeWords) -> Self {
        let said = || e.lines.iter().map(|l| l.trim()).filter(|l| !l.is_empty());
        let idle = e.lines.iter().any(|l| holds(l, &words.off));
        let called = || !idle && said().take_while(|l| !l.starts_with(GOES_ON)).count() > 0;
        // Nothing was the matter, and it says something of how things stand.
        let adds = || said().any(|l| !l.starts_with(GOES_ON) && !holds(l, &words.off));
        if e.lines.iter().any(|l| holds(l, &words.quick)) {
            return Weight::Hurry;
        }
        if e.lines.iter().any(|l| holds(l, &words.deep)) {
            return Weight::Grave;
        }
        match e.how {
            How::Panic | How::Error => Weight::Decision,
            _ if e.pressing => Weight::Decision,
            How::Stopped if rest => Weight::Nothing,
            _ if !rest => Weight::Something,
            _ if called() => Weight::Decision,
            _ if adds() => Weight::Something,
            _ => Weight::Nothing,
        }
    }

    /// The weight of `events`; `None` when there are none.
    pub fn of_events(events: &[Event]) -> Option<Self> {
        let of = |e: &Event| match e.kind {
            EventKind::Nudge { .. } => Weight::Decision,
            _ if e.calls() => Weight::Decision,
            _ => Weight::Something,
        };
        events.iter().map(of).max()
    }
}

#[cfg(test)]
mod tests {
    use std::slice::from_ref;

    use serde_json::json;

    use super::*;
    use crate::engine::event::{Addressed, Salience};

    fn words() -> WakeWords {
        let file = json!({"quick": ["FIRE:"], "off": ["the time is up"], "deep": ["WAR:"]});
        WakeWords::of(Some(&file)).unwrap()
    }

    fn end(how: &str, lines: &[&str], rest: bool) -> Deliberation {
        let e = json!({"job": "a", "how": how, "lines": lines});
        Weight::of_end(&from_value(e).unwrap(), rest, &words()).deliberation()
    }

    /// **A rest that nothing ended is not thought about, and one that somebody ended
    /// is.** What breaks or panics is, and what cannot wait is answered fast.
    #[test]
    fn what_woke_it_says_how_hard_it_thinks() {
        let goes_on = "still running: count";
        let idle = "Your shelf is free.";
        assert_eq!(
            end("stopped", &["the door opened"], true),
            Deliberation::None
        );
        let over = "the time is up";
        assert_eq!(
            end("done", &[over, goes_on, idle], true),
            Deliberation::Quick
        );
        assert_eq!(
            end("done", &[over, "nothing else runs", idle], true),
            Deliberation::Quick
        );
        assert_eq!(
            end("done", &["the time is up", goes_on], true),
            Deliberation::None
        );
        assert_eq!(
            end("done", &["the door opened", goes_on], true),
            Deliberation::Balanced
        );
        assert_eq!(
            end("done", &["count calls: FIRE: shelf 4"], true),
            Deliberation::Quick
        );
        assert_eq!(end("panic", &["FIRE: shelf 4"], false), Deliberation::Quick);
        assert_eq!(
            end("panic", &["no more room"], false),
            Deliberation::Balanced
        );
        assert_eq!(end("error", &[], false), Deliberation::Balanced);
        assert_eq!(end("done", &["counted 9"], false), Deliberation::Quick);
    }

    /// **What much hangs on is thought through**, whatever else stands beside it, unless
    /// something cannot wait.
    #[test]
    fn a_grave_matter_is_thought_through() {
        let war = "WAR: the Reds have declared it";
        let both = ["count calls: FIRE: shelf 4", war];
        assert_eq!(end("done", &["Ann wrote", war], true), Deliberation::Deep);
        assert_eq!(end("panic", &[war], false), Deliberation::Deep);
        assert_eq!(end("done", &both, true), Deliberation::Quick);
    }

    /// Somebody who speaks and a task that is due are thought about, and what merely
    /// happened a little.
    #[test]
    fn what_reached_it_weighs_too() {
        let event = |kind| Event::new(1, 0, Salience::NORMAL, kind);
        let happened = event(EventKind::Description {
            text: "rain".into(),
        });
        let due = event(EventKind::Nudge {
            text: "count".into(),
        });
        let spoken = event(EventKind::Speech {
            speaker: "Ann".into(),
            text: "come".into(),
            to: Addressed::You,
        });
        assert_eq!(Weight::of_events(&[]), None);
        assert_eq!(
            Weight::of_events(from_ref(&happened)),
            Some(Weight::Something)
        );
        assert_eq!(
            Weight::of_events(&[happened.clone(), due]),
            Some(Weight::Decision)
        );
        assert_eq!(
            Weight::of_events(&[spoken, happened]),
            Some(Weight::Decision)
        );
    }

    /// **Who has only spoken is told nothing it must act on**, and who was refused is.
    #[test]
    fn what_a_program_said_for_it_is_nothing_to_read() {
        let file = json!({"spoke": ["written to "]});
        let words = WakeWords::of(Some(&file)).unwrap();
        let goes_on = "still running: count";
        let told = format!("tell done after 0s\n  written to Ann: \"come\"\n{goes_on}");
        assert!(words.only_spoke(&told));
        assert!(!words.only_spoke("count done after 2s\n  counted 9"));
        assert!(!words.only_spoke("tell PANIC after 0s\n  not written to Ann: written to "));
        let more = "tell done after 0s\n  written to Ann\ncount done after 9s\n  counted 9";
        assert!(!words.only_spoke(more));
        let heard = "wait done after 9s\n  Ann wrote to you\ntell done after 0s\n  written to Ann";
        assert!(!words.only_spoke(heard));
        assert!(!WakeWords::default().only_spoke("written to Ann"));
    }

    /// Words that are no lists are an error, and none are none.
    #[test]
    fn a_world_need_not_say_any() {
        assert_eq!(WakeWords::of(None), Ok(WakeWords::default()));
        assert!(WakeWords::of(Some(&json!({"fast": []}))).is_err());
    }
}
