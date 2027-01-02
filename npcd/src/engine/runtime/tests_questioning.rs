//! Tests of what a program asks a character's mind, against the world of
//! [`super::tests_working`] (`docs/questions_to_the_mind.md` §3).

use super::*;

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use candle_conversation::stencil::{
        compile, compile_action_loop, TestVocab, ToolCallEnvelope,
    };
    use serde_json::from_value;
    use tokio::time::timeout;

    use super::super::tests_support::tests::act;
    use super::super::tests_working::tests::{may_write, playing, run, NPC};
    use super::*;
    use crate::engine::mind::{act_specs, past_marker};
    use crate::engine::tools::{Catalog, Within};
    use crate::engine::workspace::answer_act::CALLS;
    use crate::engine::workspace::question::tests::rally;
    use crate::engine::workspace::question::{Form, Question};

    /// Sooner than ends that are gathered would be told.
    const AT_ONCE: Duration = Duration::from_millis(1000);

    fn answers(act_: &str, at: Value) -> Act {
        let args = json!({"why": "No medicine is left.", "act": act_, "break_off_at": at});
        act("answer", args)
    }

    fn form(only: bool) -> Form {
        let question: Question = from_value(rally("1", 30.0)).unwrap();
        Form {
            fields: question.fields,
            only,
        }
    }

    /// **A question calls a resting character at once, its rest goes on meanwhile, and
    /// after the answer it is waited for again**: nothing is stopped, started or asked of
    /// the mind beside that one turn.
    #[tokio::test]
    async fn who_rested_rests_on_after_its_answer() {
        let (rt, world) = playing().await;
        run(&rt, "rally", true).await;
        run(&rt, "wait", false).await;
        let waiting = tokio::spawn({
            let rt = Arc::clone(&rt);
            async move { rt.wait_in_front(NPC).await }
        });
        tokio::time::sleep(Duration::from_millis(100)).await;
        world.ask(rally("77.1", 60.0));
        let asked = Instant::now();
        let line = timeout(AT_ONCE, waiting).await.expect("it is called at once");
        assert!(asked.elapsed() < AT_ONCE);
        assert!(line.unwrap().unwrap().ends_with("wait goes on meanwhile."));

        rt.hear_of_jobs(NPC).await;
        let put = rt.put_question(NPC).await.unwrap();
        assert_eq!(put.question.ask, "77.1");
        // A turn that only read leaves it open, and is followed by another.
        assert!(rt.after_question(NPC, false).await.is_none());
        rt.hear_of_jobs(NPC).await;
        assert!(rt.put_question(NPC).await.is_some());

        let wrong = rt.perform(NPC, &answers("press on", json!("25")), None).await;
        assert!(!wrong.recorded.landed);
        assert!(wrong.recorded.answer.contains("a whole number from 1 to 24"));
        assert!(world.asked("answer").is_empty());
        let right = rt.perform(NPC, &answers("fall back", json!("6")), None).await;
        assert!(right.recorded.landed, "{:?}", right.recorded);
        assert_eq!(
            world.asked("answer"),
            [json!({"for": "7", "ask": "77.1", "why": "No medicine is left.",
                    "answer": {"act": "fall back", "break_off_at": 6}})]
        );
        let front = rt.after_question(NPC, false).await.unwrap();
        assert_eq!(front.job, "wait");
        assert!(rt.waits_in_front(NPC));
        assert!(world.asked("stop").is_empty());
        assert_eq!(world.asked("start").len(), 2);
        // The world was told which it need not tell again.
        assert!(!world.asked("wait").is_empty());
        world.end("wait", "done", &["it is morning"]);
        let line = timeout(AT_ONCE, rt.wait_in_front(NPC)).await.unwrap();
        assert!(line.unwrap().contains("it is morning"));
    }

    /// **What happened beside the question is seen to after its answer**, though a turn
    /// that only read lies between: the rest is given up, and another turn follows.
    #[tokio::test]
    async fn who_was_spoken_to_meanwhile_does_not_go_back_to_rest() {
        let (rt, world) = playing().await;
        run(&rt, "rally", true).await;
        run(&rt, "wait", false).await;
        world.ask(rally("77.1", 60.0));
        let called = timeout(AT_ONCE, rt.wait_in_front(NPC)).await.unwrap();
        assert!(called.unwrap().contains("asks you something"));
        assert!(rt.put_question(NPC).await.is_some());
        assert!(rt.after_question(NPC, true).await.is_none());
        assert!(rt.put_question(NPC).await.is_some());
        let answered = rt.perform(NPC, &answers("fall back", json!(6)), None).await;
        assert!(answered.recorded.landed);
        assert!(rt.after_question(NPC, false).await.is_none());
        assert_eq!(world.asked("stop").len(), 1);
    }

    /// An answer to a question the world has closed is told so, and is none to give again.
    #[tokio::test]
    async fn an_answer_that_comes_late_is_told() {
        let (rt, world) = playing().await;
        run(&rt, "rally", true).await;
        world.ask(rally("77.1", 60.0));
        rt.hear_of_jobs(NPC).await;
        assert!(rt.put_question(NPC).await.is_some());
        world.close();
        let late = answers("fall back", json!(6));
        let told = rt.perform(NPC, &late, None).await.recorded;
        assert_eq!((told.landed, told.answer.as_str()), (false, "the question is closed"));
        let again = rt.perform(NPC, &late, None).await.recorded;
        assert!(again.answer.starts_with("Nothing is asked of you"), "{again:?}");
        rt.hear_of_jobs(NPC).await;
        assert!(rt.put_question(NPC).await.is_none());
    }

    /// **In a question's turn nothing can be said but what reads, a note, and an answer
    /// that fits**; after that there is only the answer.
    #[tokio::test]
    async fn the_grammar_holds_the_turn_to_the_answer() {
        let (rt, _world) = playing().await;
        run(&rt, "rally", true).await;
        let within = |only| Within {
            question: Some(form(only)),
            ..rt.within(NPC)
        };
        let specs = act_specs(Catalog::ROOM, &within(false));
        let names: Vec<&str> = specs.iter().map(|s| s.name.as_str()).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        assert_eq!(
            sorted,
            [
                "answer",
                "file_grep",
                "file_list",
                "file_read",
                "file_search",
                "journal_grep",
                "journal_note",
                "journal_read",
                "output"
            ]
        );
        let only = act_specs(Catalog::ROOM, &within(true));
        assert_eq!(only.len(), 1);

        let env = past_marker(ToolCallEnvelope::qwen35());
        let v = TestVocab::new();
        let may = |act_: &str, at: &str| {
            let spec = compile_action_loop(&only, &env, 1, "<|im_end|>", None).unwrap();
            let text = format!(
                "\n<function=answer>\n<parameter=why>\nNo medicine.\n</parameter>\n\
                 <parameter=act>\n{act_}</parameter>\n<parameter=break_off_at>\n{at}\
                 </parameter>\n</function>\n</tool_call><|im_end|>"
            );
            may_write(compile(&spec, &v).unwrap(), &v, &text)
        };
        assert!(may("fall back", "6"));
        assert!(may("press on", "24"));
        assert!(!may("flee", "6"));
        assert!(!may("press on", "25"));
        let both = compile_action_loop(&specs, &env, CALLS, "<|im_end|>", None).unwrap();
        compile(&both, &v).unwrap();
    }

    /// **Turns with one form share a grammar**, wherever they are taken and whatever is
    /// asked.
    #[tokio::test]
    async fn one_form_is_one_grammar() {
        let (rt, _world) = playing().await;
        let here = rt.within(NPC);
        let elsewhere = Within {
            places: vec!["the yard".into()],
            ..here.clone()
        };
        assert_eq!(here.answering(&form(false)), elsewhere.answering(&form(false)));
        assert_ne!(here.answering(&form(false)), here.answering(&form(true)));
    }
}
