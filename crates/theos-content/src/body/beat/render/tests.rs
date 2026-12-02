use crate::body::AttributeValue;
use crate::body::{BeatDraft, RenderError, render_beats};
use crate::test_support::record;

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

fn example() -> Vec<BeatDraft> {
    vec![
        BeatDraft {
            name: "Arrival".into(),
            at: Some("fates-shrine".into()),
            with: ids(&["mother-ilse"]),
            says: ids(&["B-016"]),
            when: Some("T1".into()),
            text: "> [!voice] [[mother-ilse]] · [[B-016]] · T1\n> The Fates spin for those who climb. Hum with me, stair-child, and they will hear you.".into(),
            ..BeatDraft::default()
        },
        BeatDraft {
            name: "The murmur".into(),
            at: Some("fates-shrine".into()),
            reveals: ids(&["C-031"]),
            when: Some("T1".into()),
            ..BeatDraft::default()
        },
    ]
}

#[test]
fn renders_data_model_example() {
    let expected = "## Beat 1 — Arrival\nat:: [[fates-shrine]]\nwith:: [[mother-ilse]]\nsays:: [[B-016]]\nwhen:: T1\n\n\
        > [!voice] [[mother-ilse]] · [[B-016]] · T1\n\
        > The Fates spin for those who climb. Hum with me, stair-child, and they will hear you.\n\n\
        ## Beat 2 — The murmur\nat:: [[fates-shrine]]\nreveals:: [[C-031]]\nwhen:: T1\n";
    assert_eq!(render_beats(&example()).unwrap(), expected);
}

#[test]
fn round_trips_through_parser() {
    let mut drafts = example();
    drafts[0].with = ids(&["mother-ilse", "ilse-two"]);
    let text = render_beats(&drafts).unwrap();
    let r = record("id: a\n", &text);
    assert_eq!(r.body().malformed().len(), 0);
    let beats = r.body().beats();
    assert_eq!(beats.len(), 2);
    for (i, (beat, draft)) in beats.iter().zip(&drafts).enumerate() {
        assert_eq!(beat.number as usize, i + 1);
        assert_eq!(beat.name, draft.name);
    }
    let with: Vec<String> = match &beats[0].attributes[1].value {
        AttributeValue::Links(l) => l.iter().map(|l| l.target.clone()).collect(),
        other => panic!("not links: {other:?}"),
    };
    assert_eq!(with, ["mother-ilse", "ilse-two"]);
    let keys: Vec<&str> = beats[1].attributes.iter().map(|a| a.key.as_str()).collect();
    assert_eq!(keys, ["at", "reveals", "when"]);
}

#[test]
fn refuses_line_break_in_name() {
    let drafts = [BeatDraft {
        name: "a\nb".into(),
        ..BeatDraft::default()
    }];
    assert_eq!(
        render_beats(&drafts),
        Err(RenderError::LineBreak {
            field: "name",
            beat: 1
        })
    );
}

#[test]
fn refuses_id_that_is_not_an_id() {
    for bad in ["[[x]]", "a b", ""] {
        let drafts = [BeatDraft {
            name: "n".into(),
            says: ids(&[bad]),
            ..BeatDraft::default()
        }];
        assert_eq!(
            render_beats(&drafts),
            Err(RenderError::BadId {
                id: bad.into(),
                beat: 1
            })
        );
    }
}

#[test]
fn refuses_prose_with_a_heading_line() {
    for text in [
        "## Beat 3 — Extra",
        "Fine.\n## Notes",
        "Fine.\r\n## Beat 9 — X\r\n",
    ] {
        let drafts = [
            BeatDraft {
                name: "a".into(),
                ..BeatDraft::default()
            },
            BeatDraft {
                name: "b".into(),
                text: text.into(),
                ..BeatDraft::default()
            },
        ];
        assert_eq!(
            render_beats(&drafts),
            Err(RenderError::Heading { beat: 2 }),
            "{text:?}"
        );
    }
    let fine = [BeatDraft {
        name: "a".into(),
        text: "A line with ## inside.\n### A smaller heading".into(),
        ..BeatDraft::default()
    }];
    assert!(render_beats(&fine).is_ok());
}
