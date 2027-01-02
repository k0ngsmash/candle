//! What a program asks a character's mind, from the call to the answer
//! (`docs/questions_to_the_mind.md` §3).
//!
//! A question calls the character away from what it waits for. That program goes on
//! meanwhile, and after the answer the character waits for it again: a rest is not stopped
//! and begun anew, and no turn is spent on going back to it.

use super::*;
use crate::engine::identity::Deliberation;
use crate::engine::marks::unmarked;
use crate::engine::workspace::answer_act::WHY;
use crate::engine::workspace::calls::{Failed, Started};
use crate::engine::workspace::question::Thinking;
use crate::engine::workspace::questions::Put;
use crate::engine::workspace::Workspace;

/// What a character is told whose answer came when nothing was asked any more.
const CLOSED: &str = "Nothing is asked of you any more, so your answer went nowhere.";

impl From<Thinking> for Deliberation {
    fn from(asked: Thinking) -> Self {
        match asked {
            Thinking::None => Self::None,
            Thinking::Quick => Self::Quick,
            Thinking::Balanced => Self::Balanced,
            Thinking::Deep => Self::Deep,
        }
    }
}

impl Runtime {
    /// Whether `npc` is called away from the program in front by a question alone, and
    /// what it reads of that program then. `None` when something else ended the wait too.
    pub(super) fn called_by_question(&self, npc: u64) -> Option<String> {
        self.workspaces.with(npc, |held| {
            if !held.questions.any(Instant::now()) || !held.ended.is_empty() || held.found {
                return None;
            }
            let front = held.front.take()?;
            let line = format!(
                "You were called away from it, as one of your programs asks you something. {} \
                 goes on meanwhile.",
                front.job
            );
            held.questions.leave(front);
            Some(line)
        })
    }

    /// The question the turn of `npc`'s that begins now is about.
    pub(super) async fn put_question(&self, npc: u64) -> Option<Put> {
        let put = self
            .workspaces
            .with(npc, |held| held.questions.put(Instant::now()));
        if put.is_none() {
            self.leave_for_good(npc).await;
        }
        put
    }

    /// Answer the question this turn of `npc`'s is about with `act`.
    pub(super) async fn answer_question(&self, npc: u64, ws: &Workspace, act: &Act) -> Recorded {
        let refused = |why: String| Recorded {
            feed: format!("{} {REFUSED} {why}", act.summary()),
            answer: why,
            landed: false,
            departing: false,
        };
        let asked = self
            .workspaces
            .with(npc, |held| held.questions.asking().cloned());
        let Some(question) = asked else {
            return refused(CLOSED.into());
        };
        let answer = match question.read(&act.args) {
            Ok(answer) => answer,
            Err(why) => return refused(why),
        };
        let why = act.args.get(WHY).and_then(Value::as_str).unwrap_or("");
        let sent = ws.answer(&question.ask, &answer, why.trim()).await;
        if !matches!(sent, Err(Failed::Away(_))) {
            self.workspaces
                .with(npc, |held| held.questions.closed(&question.ask));
        }
        match sent {
            Ok(()) => {
                let answer = format!("`{}` has your answer and goes on by it.", question.job);
                Recorded {
                    feed: format!("{} {LANDED} {answer}", act.summary()),
                    answer,
                    landed: true,
                    departing: false,
                }
            }
            Err(Failed::Refused(why)) => refused(unmarked(&why)),
            Err(Failed::Away(e)) => {
                tracing::warn!(npc, "an answer did not reach the workspace: {e}");
                refused("Nothing was answered: your world does not answer. Try again.".into())
            }
        }
    }

    /// The turn a question was put in is over. The program `npc` goes on waiting for, or
    /// `None` when another turn has to be taken: the question is still open, or another, or
    /// something has happened meanwhile that it has to see to (`more`).
    pub(super) async fn after_question(&self, npc: u64, more: bool) -> Option<Started> {
        enum Next {
            Waits(Started),
            Asked,
            Acts,
        }
        let next = self.workspaces.with(npc, |held| {
            let owes = held.questions.owes(more);
            if held.questions.any(Instant::now()) {
                return Next::Asked;
            }
            let free = !owes && held.ended.is_empty() && !held.found;
            let runs = held.running();
            match held.questions.take_left() {
                Some(left) if free && runs.contains(&left.job) => {
                    held.front = Some(left.clone());
                    Next::Waits(left)
                }
                Some(left) => {
                    held.questions.leave(left);
                    Next::Acts
                }
                None => Next::Acts,
            }
        });
        match next {
            Next::Waits(front) => return Some(front),
            Next::Asked => {}
            Next::Acts => self.leave_for_good(npc).await,
        }
        self.scheduler.think_again(npc);
        None
    }

    /// `npc` does not go back to what it was called away from: one that only waits is
    /// stopped, as nobody waits for it.
    async fn leave_for_good(&self, npc: u64) {
        let left = self.workspaces.with(npc, |held| {
            let runs = held.running();
            let left = held.questions.take_left();
            left.filter(|left| left.waits && runs.contains(&left.job))
        });
        if let Some(left) = left {
            self.give_up(npc, &left.job).await;
        }
    }
}
