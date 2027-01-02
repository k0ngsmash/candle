# Questions to the mind

A program that runs for a character in its world's workspace (`world_workspace.md`) can put a
question to the character's mind at any time, go on or sleep meanwhile, and act on the answer. The
mind answers in a turn of its own conversation, held to the form the program gave. So a program
keeps what it is good at, moving, aiming and counting, and the mind decides what is a decision:
whether to attack, how, when to stop, whom to trust, what to spend.

## 1. The form

A question is a text of what is the case and what is to be decided, and up to eight fields. Each
field is one of:

| Kind | As it is asked | What is answered |
|---|---|---|
| choice | `{"choices": ["press on", "go home"]}`, 2 to 12 of them | one of them, to the letter |
| number | `{"low": 1, "high": 24, "whole": true}` | a number in that range |

Free text is no field: a program cannot act on it. The mind's reason is always given beside the
fields, as `why`, and it is written first: with the value first, 70 of 108 test answers were right,
with the reason first 90 (`npcd/src/engine/mind/ask.rs`).

Every question has a deadline and a fallback for each field. The program gets the fallback when the
deadline passes, when the mind is away, when the character has too many questions open, and at once
when no mind plays it: a person's programs run on the fallbacks. So no program hangs on an answer.

Where none of the choices can be right, the program offers one that ends it with a `Panic` ("none
of these"). That wakes the mind in the ordinary way, with every tool it has.

## 2. What the world says

The workspace's `jobs/list` and `jobs/wait` answer with `asks` beside what they answer now, and
`jobs/wait` returns as soon as there is a question it has not told of:

    {"ended": [], "asks": [{
        "ask": "77.1", "job": "rally", "question": "Four of yours have fallen. ...",
        "fields": [{"name": "act", "choices": ["press on", "fall back"]},
                   {"name": "break_off_at", "low": 1, "high": 24, "whole": true}],
        "thinking": "quick", "left_s": 38}]}

`jobs/wait` is sent `asks_known`, the numbers of the questions the mind has already been told of. The
answer goes to `jobs/answer`:

    {"for": "12", "ask": "77.1", "answer": {"act": "fall back", "break_off_at": 6}, "why": "..."}

It answers `{}`, or refuses: the question is closed, or the answer does not fit the form.

## 3. The mind's turn

- A question makes the character due at once; ends are gathered for two seconds, questions are not.
- It is a turn of the main conversation: the perception as ever, then the question. What it thinks
  there is cleared away like any other thinking, and the question, the reason and the answer stay.
- The turn's grammar has the tools that only read (files, guides, a job's output), the journal note,
  and `answer`, whose fields are compiled from the form. Nothing else can be said, so the turn
  cannot wander off into another task.
- After two turns that only read, or with less than ten seconds left, `answer` is all there is.
- `thinking` is the program's: `none`, `quick`, `balanced`, `deep`.
- A character that only rested rests again after its answer without another turn.
- Several open questions are answered one at a turn, the one with the least time left first.

## 4. What a program writes

    from std.deciding import NONE, ask_mind, offer_number, offer_words, put_question

    said = ask_mind("Four of yours have fallen. ...",
                    act=offer_words("press on", "fall back and heal", "go home", NONE, otherwise="go home"),
                    break_off_at=offer_number(1, 24, otherwise=4),
                    within=40, thinking="quick")
    if said.act == "go home": ...

`ask_mind` sleeps until the answer. `put_question` takes the same and gives the question back at
once, so a fight goes on: `question.take_answer()` is None while it is open and the answer
afterwards, and `question.wait_told()` sleeps on it. `NONE` is "none of these": it ends the program
with a `Panic`, which wakes the mind with every tool it has. `said.why` is the mind's reason.

Underneath are three natives of the engine's (`crates/script`): `pose(question, fields, within,
thinking)` gives a number at once, `read_answer(ask)` and `wait_answer(ask)` give what came of it. A
question is kept with its run, so it outlives a restart of the game.

The game tells the link of open questions by a message of its own, `RequestQuestions`, which also
says that a mind is there: a tower for which nobody asks has every question closed as it is put.

## 5. What is worth a question

A question costs a turn of a model that all characters share. It is asked where three things hold:
the outcome matters, it depends on what the mind knows and the program does not (friends, plans, the
journal, what others said), and there is time for it. What to aim at, when to heal and where to step
stay with the program. A program asks again only when the situation has changed: at most three open
at once and thirty in ten minutes for each character, and what is over that gets the fallback.
