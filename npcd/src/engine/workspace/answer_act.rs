//! The call that answers a program's question (`docs/questions_to_the_mind.md` §3).
//!
//! It is offered only in a turn a question is put in, its fields are the question's, and
//! the question itself says what they are. So it stands in no list of tools.

use super::acts::{CATEGORY, OUTPUT};
use super::file_acts::{FILE_GREP, FILE_LIST, FILE_READ, FILE_SEARCH};
use super::journal_acts::{JOURNAL_GREP, JOURNAL_READ};
use super::note_act::JOURNAL_NOTE;
use crate::engine::tools::{Availability, Example, Param, Plane, Tool};

/// The field of an answer its reason is in.
pub const WHY: &str = "why";

/// Answer the program that asks.
pub const ANSWER: Tool = Tool {
    name: "answer",
    at: &[],
    category: CATEGORY,
    plane: Plane::World,
    availability: Availability::Always,
    description: "Answer the program that asks you.",
    params: &[Param {
        name: WHY,
        ty: "string",
        required: true,
        description: "Your reason, in a sentence or two.",
    }],
    examples: &[Example {
        situation: "Your program `rally` asks whether to go on, as four have fallen.",
        call: r#"{"why": "We have no medicine left.", "act": "go home"}"#,
        because: "The program goes on with what you answer.",
    }],
};

/// What else may be called in a turn a question is put in: what only reads, and the note.
pub const BESIDE: [&str; 8] = [
    OUTPUT.name,
    FILE_LIST.name,
    FILE_GREP.name,
    FILE_SEARCH.name,
    FILE_READ.name,
    JOURNAL_NOTE.name,
    JOURNAL_GREP.name,
    JOURNAL_READ.name,
];

/// How many calls such a turn has: a reading or a note, and the answer.
pub const CALLS: usize = 2;
