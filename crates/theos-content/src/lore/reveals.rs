//! Who reveals what (spec §5.8): the truths a clue reveals, the clues that reveal a truth, and
//! the one driver of the two guardrails that judge a clue and the beats that place it.

use std::collections::BTreeSet;
use std::rc::Rc;

use crate::finding::Finding;
use crate::index::Slot;
use crate::lore::availability::State;
use crate::lore::{Context, FactError, LoreRule, RecordFacts, Subject};

/// The records of kind `truth` that the `reveals` link of `clue` names (more than one when the
/// id is duplicated). Empty when the link is missing, invalid or dangling.
///
/// # Errors
///
/// Fails when the store fails.
pub fn truths_of(
    ctx: &mut Context<'_>,
    clue: &RecordFacts,
) -> Result<Vec<Rc<RecordFacts>>, FactError> {
    let reveals = Slot::Field(crate::lore::CLUE_REVEALS.to_owned());
    let Some(link) = clue.links_in(&reveals).next() else {
        return Ok(Vec::new());
    };
    Ok(ctx
        .records(&link.target)?
        .into_iter()
        .filter(|record| record.kind.as_deref() == Some("truth"))
        .collect())
}

/// The records of kind `clue` whose `reveals` link names `truth_id`, one per path.
///
/// # Errors
///
/// Fails when the store fails.
pub fn clues_of(ctx: &mut Context<'_>, truth_id: &str) -> Result<Vec<Rc<RecordFacts>>, FactError> {
    let reveals = Slot::Field(crate::lore::CLUE_REVEALS.to_owned());
    let mut seen = BTreeSet::new();
    let mut clues = Vec::new();
    for link in ctx.linking_to(truth_id)? {
        if link.slot != reveals || !seen.insert(link.source_path.clone()) {
            continue;
        }
        let found = ctx.records(&link.source_id)?;
        clues.extend(found.into_iter().find(|record| {
            record.path == link.source_path && record.kind.as_deref() == Some("clue")
        }));
    }
    Ok(clues)
}

/// What a clue does to a truth that a guardrail objects to: the field of the clue it sits at and
/// what is wrong, as a predicate of the clue ("hints at T-1, whose …").
pub(crate) struct Breach {
    /// The front-matter field of the clue the finding sits at.
    pub field: &'static str,
    /// The predicate that follows the clue's id in the message.
    pub predicate: String,
}

/// The `moves_to` state of a clue, when valid.
pub(crate) fn moves_to(clue: &RecordFacts) -> Option<State> {
    clue.text(crate::lore::CLUE_MOVES_TO)
        .and_then(|value| value.text.as_deref())
        .and_then(State::parse)
}

/// How a state reads in a message: "hints at", "raises suspicion of", "confirms".
pub(crate) fn state_verb(state: State) -> &'static str {
    match state {
        State::Hinted => "hints at",
        State::Suspected => "raises suspicion of",
        State::Confirmed => "confirms",
    }
}

/// How a clue's `moves_to` reads in a message; "reveals" when it has no valid one.
pub(crate) fn verb(clue: &RecordFacts) -> &'static str {
    moves_to(clue).map_or("reveals", state_verb)
}

/// Judges one clue against one truth.
pub(crate) type Judge = fn(&RecordFacts, &RecordFacts) -> Option<Breach>;

/// Runs a guardrail on its subject: a clue is judged against the truth its `reveals` names, a
/// script on each beat's `reveals::` link to a clue. A duplicated truth or clue id breaks the
/// guardrail when any record with it does; a beat's link gets one finding, from the first clue
/// record by path that breaks it.
pub(crate) fn judge(
    ctx: &mut Context<'_>,
    subject: &Subject,
    rule: &LoreRule,
    breach: Judge,
) -> Result<Vec<Finding>, FactError> {
    let Subject::Record(record) = subject else {
        return Ok(Vec::new());
    };
    let mut findings = Vec::new();
    match record.kind.as_deref() {
        Some("clue") => {
            if let Some(breach) = breach_of(ctx, record, breach)?
                && let Some((span, position)) = record.value_at(breach.field)
            {
                let message = format!("{} {}", record.id, breach.predicate);
                findings.push(subject.finding(rule, span, position, message));
            }
        }
        Some("script") => {
            let beat = Slot::Beat("reveals".to_owned());
            for link in record.links_in(&beat) {
                let Some(number) = link.beat else { continue };
                let mut broken = None;
                for clue in ctx.records(&link.target)? {
                    if clue.kind.as_deref() != Some("clue") {
                        continue;
                    }
                    broken = breach_of(ctx, &clue, breach)?;
                    if broken.is_some() {
                        break;
                    }
                }
                if let Some(breach) = broken {
                    let message = format!(
                        "Beat {number} places {}, which {}",
                        link.target, breach.predicate
                    );
                    findings.push(subject.finding(rule, link.span, link.position, message));
                }
            }
        }
        _ => {}
    }
    Ok(findings)
}

/// The first breach of `clue` against the records of its truth id.
fn breach_of(
    ctx: &mut Context<'_>,
    clue: &RecordFacts,
    breach: Judge,
) -> Result<Option<Breach>, FactError> {
    Ok(truths_of(ctx, clue)?
        .iter()
        .find_map(|truth| breach(clue, truth)))
}
