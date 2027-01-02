//! The questions open for one character, as npcd last heard of them
//! (`docs/questions_to_the_mind.md` §3).
//!
//! A question has little time, so it calls the character at once and the one with the
//! least time left is put first. What the character waited for when it was called is
//! kept, so that it goes on waiting for that after its answer and no turn is spent on it.

use std::mem::take;
use std::time::{Duration, Instant};

use super::calls::Started;
use super::question::{Form, Question};

/// After how many turns that did not answer a question its answer is all there is to say.
const READS: u32 = 2;

/// With less time left than this, the answer is all there is to say.
const SHORT: Duration = Duration::from_secs(10);

/// One that is open.
#[derive(Clone, Debug)]
struct Open {
    question: Question,
    until: Instant,
    /// How many turns it has been put in.
    turns: u32,
}

/// The questions of one character.
#[derive(Clone, Debug, Default)]
pub struct Questions {
    open: Vec<Open>,
    /// The character has been called for them, and has not come yet.
    called: bool,
    /// The number of the one this turn is about.
    asking: Option<String>,
    /// The program the character waited for when it was called away.
    left: Option<Started>,
    /// Something happened since it was called away that it has to see to after its answer.
    owes: bool,
}

/// A question as a turn puts it.
#[derive(Clone, Debug)]
pub struct Put {
    pub question: Question,
    pub form: Form,
    pub told: String,
}

impl Questions {
    /// The world says at `now` that `questions` are open beside those npcd has.
    pub fn heard(&mut self, questions: Vec<Question>, now: Instant) {
        for question in questions {
            if !question.stands() {
                tracing::warn!(
                    ask = question.ask,
                    job = question.job,
                    "a question is left: it has no form"
                );
            } else if !self.open.iter().any(|o| o.question.ask == question.ask) {
                self.open.push(Open {
                    until: now + Duration::from_secs_f64(question.left_s.min(86_400.0)),
                    question,
                    turns: 0,
                });
            }
        }
    }

    /// The world says at `now` that `questions` are all that are open.
    pub fn listed(&mut self, questions: Vec<Question>, now: Instant) {
        self.open
            .retain(|o| questions.iter().any(|q| q.ask == o.question.ask));
        self.heard(questions, now);
    }

    /// The numbers of those npcd has.
    pub fn known(&self) -> Vec<String> {
        self.open.iter().map(|o| o.question.ask.clone()).collect()
    }

    /// Whether one is open at `now`.
    pub fn any(&self, now: Instant) -> bool {
        self.open.iter().any(|o| o.until > now)
    }

    /// Whether the character is to be called at `now`. Only once for the same: until the
    /// next is put ([`Self::put`]).
    pub fn call(&mut self, now: Instant) -> bool {
        let calls = !self.called && self.any(now);
        self.called |= calls;
        calls
    }

    /// The one a turn that begins at `now` is about: the one with the least time left.
    pub fn put(&mut self, now: Instant) -> Option<Put> {
        self.called = false;
        self.open.retain(|o| o.until > now);
        let next = self.open.iter_mut().min_by_key(|o| o.until);
        self.asking = next.as_ref().map(|o| o.question.ask.clone());
        let next = next?;
        let left = next.until - now;
        let form = Form {
            fields: next.question.fields.clone(),
            only: next.turns >= READS || left < SHORT,
        };
        next.turns += 1;
        Some(Put {
            told: next.question.told(left.as_secs()),
            question: next.question.clone(),
            form,
        })
    }

    /// The one this turn is about, while it is not answered.
    pub fn asking(&self) -> Option<&Question> {
        let ask = self.asking.as_ref()?;
        let open = self.open.iter().find(|o| o.question.ask == *ask);
        open.map(|o| &o.question)
    }

    /// The question `ask` is closed.
    pub fn closed(&mut self, ask: &str) {
        self.open.retain(|o| o.question.ask != ask);
    }

    /// Something happened, or did not (`more`), that it has to see to after its answer.
    /// Whether there is any since it was called away.
    pub fn owes(&mut self, more: bool) -> bool {
        self.owes |= more;
        self.owes
    }

    /// The character is called away from `front`.
    pub fn leave(&mut self, front: Started) {
        self.left = Some(front);
    }

    /// What it was called away from, and none of it again.
    pub fn take_left(&mut self) -> Option<Started> {
        self.owes = false;
        take(&mut self.left)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::from_value;

    use super::super::question::tests::rally;
    use super::*;

    fn of(ask: &str, left_s: f64) -> Question {
        from_value(rally(ask, left_s)).unwrap()
    }

    /// **The one with the least time left is put first**, and one that is over never.
    #[test]
    fn the_most_pressing_is_put_first() {
        let now = Instant::now();
        let mut q = Questions::default();
        q.heard(vec![of("1", 60.0), of("2", 30.0), of("3", 1.0)], now);
        assert_eq!(q.known(), ["1", "2", "3"]);
        let later = now + Duration::from_secs(2);
        let put = q.put(later).unwrap();
        assert_eq!((put.question.ask.as_str(), put.form.only), ("2", false));
        assert!(put.told.contains("within 28 s"), "{}", put.told);
        q.closed("2");
        assert!(q.asking().is_none());
        assert_eq!(q.put(later).unwrap().question.ask, "1");
        q.closed("1");
        assert!(q.put(later).is_none() && !q.any(later));
    }

    /// **After two turns, or with little time, there is only the answer.**
    #[test]
    fn who_has_read_twice_answers() {
        let now = Instant::now();
        let mut q = Questions::default();
        q.heard(vec![of("1", 60.0)], now);
        let only: Vec<bool> = (0..3).map(|_| q.put(now).unwrap().form.only).collect();
        assert_eq!(only, [false, false, true]);
        // Told of again, it is the same one.
        q.listed(vec![of("1", 50.0)], now);
        assert!(q.put(now).unwrap().form.only);
        q.listed(vec![of("2", 9.0)], now);
        let put = q.put(now).unwrap();
        assert_eq!((put.question.ask.as_str(), put.form.only), ("2", true));
    }

    /// The character is called once, and again only after it came.
    #[test]
    fn it_calls_once() {
        let now = Instant::now();
        let mut q = Questions::default();
        assert!(!q.call(now));
        q.heard(vec![of("1", 60.0)], now);
        assert!(q.call(now));
        assert!(!q.call(now));
        q.put(now);
        assert!(q.call(now));
    }
}
