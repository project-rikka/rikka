use std::sync::Arc;

use ade_outline::{Detail, Outline, Piece};
use ade_thread::{Answer, Call, CallResult, Reply, Round, RoundSummary};
use rikka_llm::json;

const EDIT: &str = "Edit";

enum Step {
    Say(&'static str),
    Start(&'static str, &'static str),
    Finish(&'static str),
    Notice,
    Responded,
}

use Step::{Finish, Notice, Responded, Say, Start};

fn answered(steps: &[Step]) -> Answer {
    let mut answer = Answer::new("a model");
    for step in steps {
        answer.apply(&match step {
            Say(text) => Reply::Delta((*text).to_owned()),
            Start(id, tool) => Reply::Started {
                id: Arc::from(*id),
                tool: Arc::from(*tool),
                input: Arc::new(json!({})),
            },
            Finish(id) => Reply::Finished {
                id: Arc::from(*id),
                result: CallResult::default(),
            },
            Notice => Reply::Noticed("a job ended".to_owned()),
            Responded => Reply::TurnFinished { context_tokens: 0 },
        });
    }
    answer
}

fn outlined(rounds: &[Arc<Round>], detail: Detail) -> Outline {
    let summaries = rounds.iter().map(|round| RoundSummary::new(round));
    Outline::new(summaries.enumerate(), detail, |tool| tool == EDIT)
}

fn drawn(answer: &Answer, detail: Detail) -> Vec<String> {
    let rounds = answer.rounds();
    outlined(rounds, detail)
        .pieces()
        .iter()
        .map(|piece| match piece {
            Piece::Said(round) => format!("said {}", rounds[*round].text()),
            Piece::Call(at) => format!("call {}", at.of(rounds).map_or("missing", Call::id)),
            Piece::Run(run) => {
                let ids: Vec<&str> = run.finished(rounds).map(Call::id).collect();
                format!("run {}", ids.join(" "))
            }
            Piece::Noticed(..) => "noticed".to_owned(),
        })
        .collect()
}

fn running(answer: &Answer, detail: Detail) -> Vec<&str> {
    outlined(answer.rounds(), detail)
        .running()
        .iter()
        .filter_map(|at| at.of(answer.rounds()))
        .map(Call::id)
        .collect()
}

#[test]
fn calls_run_together_until_something_stands_between_them() {
    for (steps, pieces) in [
        (
            vec![
                Say("look"),
                Responded,
                Start("a", "Bash"),
                Finish("a"),
                Responded,
                Start("b", "View"),
                Start("c", "Bash"),
                Finish("b"),
                Finish("c"),
                Say("done"),
                Responded,
            ],
            vec!["said look", "run a b c", "said done"],
        ),
        (
            vec![
                Start("a", "Bash"),
                Start("b", EDIT),
                Start("c", "Bash"),
                Finish("a"),
                Finish("b"),
                Finish("c"),
            ],
            vec!["run a", "call b", "run c"],
        ),
        (
            vec![
                Responded,
                Start("a", "Bash"),
                Finish("a"),
                Notice,
                Responded,
                Start("b", "Bash"),
                Finish("b"),
            ],
            vec!["run a", "noticed", "run b"],
        ),
    ] {
        assert_eq!(drawn(&answered(&steps), Detail::Grouped), pieces);
    }
}

#[test]
fn a_running_call_joins_its_run_once_it_finished() {
    let mut steps = vec![Start("a", "Bash"), Start("b", "Bash"), Start("c", EDIT)];
    let answer = answered(&steps);
    assert_eq!(drawn(&answer, Detail::Grouped), ["call c"]);
    assert_eq!(running(&answer, Detail::Grouped), ["a", "b"]);

    steps.push(Finish("b"));
    let later = answered(&steps);
    assert_eq!(drawn(&later, Detail::Grouped), ["run b", "call c"]);
    assert_eq!(running(&later, Detail::Grouped), ["a"]);

    steps.push(Finish("a"));
    let ended = answered(&steps);
    assert_eq!(drawn(&ended, Detail::Grouped), ["run a b", "call c"]);

    let first = |answer: &Answer| match outlined(answer.rounds(), Detail::Grouped).pieces() {
        [Piece::Run(run), ..] => run.first(),
        pieces => panic!("outline should start with a run: {pieces:?}"),
    };
    assert_eq!(first(&later), first(&ended));
}

#[test]
fn every_call_stands_alone_in_full_detail() {
    let answer = answered(&[Start("a", "Bash"), Finish("a"), Start("b", "Bash")]);
    assert_eq!(drawn(&answer, Detail::Every), ["call a", "call b"]);
    assert!(running(&answer, Detail::Every).is_empty());
}
