//! The addresses of a world's workspace (`docs/world_workspace.md` §6).
//!
//! Each call names the character it is made for. A world refuses by answering
//! `{"refused": "why"}`, one line the character reads; anything but an answer means
//! that the world is away.

use std::sync::Arc;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::question::Question;
use crate::engine::view::{AttachedWorld, Away};

/// A world's workspace, as one character uses it.
#[derive(Clone, Debug)]
pub struct Workspace {
    world: Arc<AttachedWorld>,
    character: u64,
}

/// Why a call came to nothing.
#[derive(Debug)]
pub enum Failed {
    /// The world said no, and this is what it says.
    Refused(String),
    /// It was not reached, or answered something else.
    Away(Away),
}

/// What an address answers: a refusal, or what was asked for.
#[derive(Deserialize)]
#[serde(untagged)]
enum Reply<T> {
    Refused { refused: String },
    Answer(T),
}

/// A job just started.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Started {
    /// Its name: what every other call and the character name it by.
    pub job: String,
    /// It does nothing but wait, so it is stopped when nobody waits for it.
    #[serde(default)]
    pub waits: bool,
}

/// How a job ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// It came to its end.
    Done,
    /// Something changed that it is not made to decide.
    Panic,
    /// It broke.
    Error,
    /// It was stopped, or its time was up.
    Stopped,
}

/// A job that has ended.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Ended {
    pub job: String,
    pub how: How,
    /// How long it ran, in seconds.
    #[serde(default)]
    pub after_s: u64,
    #[serde(default)]
    pub reason: Option<String>,
    /// The last it printed.
    #[serde(default)]
    pub lines: Vec<String>,
    /// The world says that this cannot wait.
    #[serde(default)]
    pub pressing: bool,
    /// What it was started with, as npcd held it ([`super::held::Held::end`]).
    #[serde(skip)]
    pub command: Option<String>,
}

impl Ended {
    /// The end of `job`, of which the world says no more than `how`, or nothing: it is
    /// no longer there.
    pub fn unseen(job: String, how: Option<How>) -> Self {
        Self {
            job,
            how: how.unwrap_or(How::Stopped),
            after_s: 0,
            reason: how.is_none().then(|| "It is no longer there.".into()),
            lines: Vec::new(),
            pressing: false,
            command: None,
        }
    }
}

/// How a job stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Running,
    /// It waits for something of the world's, and goes on by itself.
    Paused,
    #[serde(untagged)]
    Ended(How),
}

/// One job, as the world lists it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Job {
    pub job: String,
    pub command: String,
    /// When it began, in Unix milliseconds.
    #[serde(default)]
    pub since_ms: u64,
    pub state: State,
    /// The last line it printed.
    #[serde(default)]
    pub last: Option<String>,
}

impl Job {
    pub fn runs(&self) -> bool {
        !matches!(self.state, State::Ended(_))
    }
}

/// What a job printed.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Output {
    pub lines: Vec<String>,
    /// Which line the first of them is, from 1.
    pub from: usize,
    /// How many it has printed.
    pub total: usize,
}

/// What the world lists of a character: its jobs, and every question they have open.
#[derive(Debug, Deserialize)]
pub struct Listed {
    pub jobs: Vec<Job>,
    #[serde(default)]
    pub asks: Vec<Question>,
}

/// What a waiting call came back with: the jobs that have ended, and the questions npcd
/// had not been told of.
#[derive(Debug, Deserialize)]
pub struct Heard {
    pub ended: Vec<Ended>,
    #[serde(default)]
    pub asks: Vec<Question>,
}

/// What an address answers that has nothing to say.
#[derive(Deserialize)]
struct Taken {}

impl Workspace {
    pub fn of(world: Arc<AttachedWorld>, character: u64) -> Self {
        Self { world, character }
    }

    /// Start `command`.
    pub async fn start(&self, command: &str) -> Result<Started, Failed> {
        self.ask("jobs/start", json!({ "command": command })).await
    }

    /// Wait up to `most` for any of `jobs` to have ended or to ask what is not among the
    /// `known` questions: at once when one already had, and nothing when the time is up.
    pub async fn wait(
        &self,
        jobs: &[String],
        known: &[String],
        most: Duration,
    ) -> Result<Heard, Failed> {
        let fields = json!({ "jobs": jobs, "asks_known": known, "most_s": most.as_secs() });
        self.ask_waiting("jobs/wait", fields, most).await
    }

    /// Answer the question `ask`.
    pub async fn answer(
        &self,
        ask: &str,
        answer: &Map<String, Value>,
        why: &str,
    ) -> Result<(), Failed> {
        let fields = json!({ "ask": ask, "answer": answer, "why": why });
        let _: Taken = self.ask("jobs/answer", fields).await?;
        Ok(())
    }

    /// The last `lines` that `job` printed.
    pub async fn output(&self, job: &str, lines: u64) -> Result<Output, Failed> {
        self.ask("jobs/output", json!({ "job": job, "lines": lines }))
            .await
    }

    pub async fn stop(&self, job: &str) -> Result<Ended, Failed> {
        self.ask("jobs/stop", json!({ "job": job })).await
    }

    /// Every job of the character's the world knows of, and what they ask.
    pub async fn list(&self) -> Result<Listed, Failed> {
        self.ask("jobs/list", json!({})).await
    }

    /// Put `fields` to the address `at`, for this character.
    pub(super) async fn ask<T: DeserializeOwned>(
        &self,
        at: &str,
        fields: Value,
    ) -> Result<T, Failed> {
        self.ask_waiting(at, fields, Duration::ZERO).await
    }

    async fn ask_waiting<T: DeserializeOwned>(
        &self,
        at: &str,
        fields: Value,
        most: Duration,
    ) -> Result<T, Failed> {
        let mut asking = Map::new();
        asking.insert("for".into(), json!(self.character.to_string()));
        if let Value::Object(fields) = fields {
            asking.extend(fields);
        }
        let reply = self
            .world
            .ask(&format!("workspace/{at}"), &asking, most)
            .await
            .map_err(Failed::Away)?;
        match reply {
            Reply::Refused { refused } => Err(Failed::Refused(refused)),
            Reply::Answer(answer) => Ok(answer),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::from_value;

    use super::*;

    /// **A job's state is one word**: that it runs, or how it ended.
    #[test]
    fn a_state_is_one_word() {
        let state = |s: &str| from_value::<State>(json!(s)).ok();
        assert_eq!(state("running"), Some(State::Running));
        assert_eq!(state("paused"), Some(State::Paused));
        assert_eq!(state("panic"), Some(State::Ended(How::Panic)));
        assert_eq!(state("done"), Some(State::Ended(How::Done)));
        assert_eq!(state("asleep"), None);
    }

    /// A world that knows no questions asks none.
    #[test]
    fn a_world_may_ask_nothing() {
        let heard: Heard = from_value(json!({"ended": []})).unwrap();
        assert!(heard.asks.is_empty());
        let listed: Listed = from_value(json!({"jobs": []})).unwrap();
        assert!(listed.asks.is_empty());
    }

    /// A refusal is told from an answer, whatever the answer holds.
    #[test]
    fn a_refusal_is_no_answer() {
        let reply = |v: Value| from_value::<Reply<Started>>(v).ok();
        assert!(matches!(
            reply(json!({"refused": "8 run already"})),
            Some(Reply::Refused { refused }) if refused == "8 run already"
        ));
        assert!(matches!(
            reply(json!({"job": "count"})),
            Some(Reply::Answer(Started { job, waits: false })) if job == "count"
        ));
        assert!(reply(json!({})).is_none());
    }
}
