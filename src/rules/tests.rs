//! Behavior of the engine with made-up rules. Several cases follow
//! src/detect/manifest/tests.rs in herdr (Apache License 2.0).
use super::*;

const ORIGIN: Origin = Origin::GladTerm("test");

fn parse(rules: &str) -> Result<Rules, String> {
    let mut result = Rules::default();
    result.merge(&format!("id = \"test\"\n{rules}"), "test", ORIGIN)?;
    Ok(result)
}

fn look(text: &str) -> Look {
    Look {
        text: text.into(),
        ..Look::default()
    }
}

fn found<'a>(rules: &'a Rules, text: &str) -> Option<&'a str> {
    rules.find(&look(text)).map(|rule| rule.id.as_str())
}

#[test]
fn gates_and_priorities_pick_one_rule() {
    let rules = parse(
        r#"
[[rules]]
id = "low"
state = "idle"
priority = 1
contains = ["MATCH"]
[[rules]]
id = "same"
state = "working"
priority = 1
contains = ["match"]
[[rules]]
id = "gates"
state = "working"
priority = 10
contains = ["match"]
all = [{ any = [{ regex = ["w[io]n"] }, { contains = ["fallback"] }] }]
not = [{ contains = ["blocked"] }]
[[rules]]
id = "line"
state = "blocked"
priority = 20
line_regex = ["^exact line$"]
"#,
    )
    .unwrap();
    assert_eq!(found(&rules, "match win"), Some("gates"));
    assert_eq!(found(&rules, "a Match fallback"), Some("gates"));
    // Equal priorities keep the order of the file.
    assert_eq!(found(&rules, "match win blocked"), Some("low"));
    assert_eq!(found(&rules, "before\nexact line\nafter"), Some("line"));
    assert_eq!(found(&rules, "not an exact line"), None);
    assert_eq!(found(&rules, ""), None);
}

#[test]
fn later_files_replace_and_add_rules_by_id() {
    let rule = |id: &str, state: &str, text: &str| {
        format!("[[rules]]\nid = \"{id}\"\nstate = \"{state}\"\ncontains = [\"{text}\"]\n")
    };
    let first = rule("a", "working", "one") + &rule("b", "idle", "two");
    let mut rules = parse(&first).unwrap();
    let user = Origin::User("/user/test.toml".into());
    let text = "id = \"other\"\naliases = [\"test\"]\n".to_owned() + &rule("a", "blocked", "three");
    rules
        .merge(
            &(text.clone() + &rule("c", "idle", "four")),
            "test",
            user.clone(),
        )
        .unwrap();
    assert_eq!(found(&rules, "one"), None);
    assert_eq!(found(&rules, "two"), Some("b"));
    assert_eq!(found(&rules, "four"), Some("c"));
    let replaced = rules.find(&look("three")).unwrap();
    assert_eq!(replaced.state, State::Blocked);
    assert_eq!(replaced.origin, user);

    // A rejected file leaves everything as it was.
    let bad = text + &rule("d", "idle", "five") + "regex = [\"[\"]\n";
    assert!(rules.merge(&bad, "test", ORIGIN).is_err());
    assert_eq!(rules.rules.len(), 3);
    assert_eq!(found(&rules, "three"), Some("a"));
    let many: String = (0..126)
        .map(|i| rule(&format!("n{i}"), "idle", "x"))
        .collect();
    let error = rules.merge(&format!("id = \"test\"\n{many}"), "test", ORIGIN);
    assert!(error.unwrap_err().contains("128"));
    assert_eq!(rules.rules.len(), 3);
}

#[test]
fn titles_and_progress_are_separate_from_the_screen() {
    let rules = parse(
        r#"
[[rules]]
id = "screen"
state = "idle"
contains = ["screen-marker"]
[[rules]]
id = "title"
state = "working"
priority = 20
region = "osc_title"
regex = ['^title-marker$']
[[rules]]
id = "progress"
state = "blocked"
priority = 30
region = "osc_progress"
regex = ['^4;1']
"#,
    )
    .unwrap();
    let mut look = look("screen-marker title-marker\n4;1");
    assert_eq!(rules.find(&look).unwrap().id, "screen");
    look.title = "title-marker".into();
    assert_eq!(rules.find(&look).unwrap().id, "title");
    look.progress = "4;1;-1".into();
    assert_eq!(rules.find(&look).unwrap().id, "progress");
    (look.text, look.title) = ("".into(), "4;1".into());
    look.progress = "title-marker".into();
    assert!(rules.find(&look).is_none());
}

#[test]
fn regions_cut_the_same_text_as_upstream() {
    for (text, region, expected) in [
        ("old\n\nnew\n", "bottom_lines(2)", "\nnew\n"),
        ("old\nnew", "bottom_lines(9)", "old\nnew"),
        (
            "before\n› input\nafter\n",
            "after_last_prompt_marker",
            "after\n",
        ),
        ("before\n› input", "after_last_prompt_marker", ""),
        ("no marker", "after_last_prompt_marker", "no marker"),
        (
            "before\n› input\nafter\n",
            "before_current_prompt_marker",
            "before\n",
        ),
        (
            "› old\n• answer",
            "before_current_prompt_marker",
            "› old\n• answer",
        ),
        (
            "before\n› input\n",
            "whole_recent_without_current_prompt_marker",
            "",
        ),
        (
            "no marker\n",
            "whole_recent_without_current_prompt_marker",
            "no marker\n",
        ),
        (
            "• old\n■ latest\n› input\n",
            "current_prompt_block_marker",
            "■ latest",
        ),
        (
            "• old\n■ latest\n› input\n",
            "after_current_prompt_block_marker",
            "■ latest\n› input\n",
        ),
        ("› old\n• new\n", "current_prompt_block_marker", ""),
        (
            "above\n\n───\nbody\n───\nfooter\n",
            "above_prompt_box",
            "above\n\n",
        ),
        ("one ───\nbody", "above_prompt_box", "one ───\nbody"),
        (
            "above\n\n───\nbody\n───\nfooter\n",
            "last_non_empty_above_prompt_box",
            "above",
        ),
        (
            "above\n─── name\nbody\n─\nfooter\n",
            "prompt_box_body",
            "body\n",
        ),
        ("above\n── name\nbody\n─\nfooter\n", "prompt_box_body", ""),
        (
            "above\n───\nbody\n───\nfooter\n",
            "after_last_horizontal_rule",
            "footer\n",
        ),
        (
            "a\nb\n\nc\nd\n\n",
            "bottom_non_empty_lines(3)",
            "b\n\nc\nd\n\n",
        ),
        ("\n \n", "bottom_non_empty_lines(3)", ""),
        ("\na\n\nb\nc\n", "top_non_empty_lines(2)", "\na\n\nb\n"),
        ("中\n文", "bottom_lines(1)", "文"),
    ] {
        let region = Region::named(region).unwrap_or_else(|| panic!("{region}"));
        assert_eq!(region.cut(&look(text)), expected, "{text:?}");
    }
    for name in [
        "",
        "after_last_promt_marker",
        "bottom_lines",
        "bottom_lines()",
        "bottom_lines(-1)",
        "bottom_lines(1",
        "middle(1)",
        "top_non_empty_lines(0)",
        "top_non_empty_lines(01)",
        "top_non_empty_lines(+1)",
        "top_non_empty_lines(65536)",
    ] {
        assert!(Region::named(name).is_none(), "{name}");
    }
}

#[test]
fn invalid_files_and_excessive_rules_are_rejected() {
    let nested = |depth: usize| {
        let (open, close) = ("{ contains = [\"x\"], all = [", "] }");
        format!(
            "contains = [\"x\"]\nall = [{}{{ contains = [\"x\"] }}{}]",
            open.repeat(depth - 1),
            close.repeat(depth - 1)
        )
    };
    let rule = |body: &str| parse(&format!("[[rules]]\nid = \"r\"\n{body}")).err();
    for body in [
        "contain = [\"typo\"]",
        "state = \"done\"\ncontains = [\"x\"]",
        "state = \"idle\"",
        "not = [{ contains = [\"x\"] }]",
        "contains = [\"x\"]\nnot = [{}]",
        "contains = [\"x\"]\nany = [{}]",
        "regex = [\"[\"]",
        "any = [{ line_regex = [\"[\"] }]",
        "regex = ['(\\w{100}){100}']",
        "region = \"somewhere\"\ncontains = [\"x\"]",
        "state = \"idle\"\nskip_state_update = true\ncontains = [\"x\"]",
        "state = \"unknown\"\nskip_state_update = true\nvisible_idle = true\ncontains = [\"x\"]",
        &format!("contains = [{}]", "\"x\",".repeat(33)),
        &format!("contains = [\"{}\"]", "x".repeat(513)),
        &nested(9),
    ] {
        assert!(rule(body).is_some(), "{body}");
    }
    for body in [
        "contains = [\"x\"]\nnot = [{ not = [{ contains = [\"y\"] }] }]",
        "state = \"unknown\"\nskip_state_update = true\ncontains = [\"x\"]",
        &format!("contains = [{}]", "\"x\",".repeat(32)),
        &format!("contains = [\"{}\"]", "界".repeat(512)),
        &nested(8),
    ] {
        assert_eq!(rule(body), None, "{body}");
    }
    let many = |count: usize, body: &str| {
        let rules = (0..count).map(|i| format!("[[rules]]\nid = \"r{i}\"\n{body}\n"));
        parse(&rules.collect::<String>()).err()
    };
    assert!(many(129, "contains = [\"x\"]").is_some());
    assert!(many(128, "contains = [\"x\"]").is_none());
    let full = format!("contains = [{}]", "\"x\",".repeat(32));
    assert!(many(33, &full).unwrap().contains("matchers"));
    let gates = format!("any = [{}]", "{ contains = [\"x\"] },".repeat(8));
    assert!(many(57, &gates).unwrap().contains("gates"));

    assert!(parse("").is_err());
    assert!(parse("[[rules]]\nid = \" \"\ncontains = [\"x\"]").is_err());
    let versioned = |version: u32, region: &str| {
        parse(&format!(
            "min_engine_version = {version}\n[[rules]]\nid = \"r\"\nregion = \"{region}\"\ncontains = [\"x\"]"
        ))
        .is_ok()
    };
    assert!(versioned(ENGINE, "top_non_empty_lines(1)"));
    assert!(!versioned(2, "top_non_empty_lines(1)"));
    assert!(!versioned(ENGINE + 1, "whole_recent"));
    let wrong = Rules::default().merge(
        "id = \"other\"\n[[rules]]\nid = \"r\"\ncontains = [\"x\"]",
        "test",
        ORIGIN,
    );
    assert!(wrong.is_err());
}

#[test]
fn damaged_files_are_refused_as_a_whole_or_still_match_safely() {
    let file = r#"id="test"
version="2"
[[rules]]
id="more"
regex=["测{2}"]
[[rules]]
id="new"
state="idle"
priority=5
region="bottom_non_empty_lines(2)"
line_regex=['^测试 [0-9]+$']
any=[{contains=["é"]},{contains=["y"],not=[{contains=["x"]}]}]
"#;
    let merged = |text: &str| {
        let mut rules = parse("[[rules]]\nid = \"old\"\ncontains = [\"测试\"]").unwrap();
        let accepted = rules.merge(text, "test", ORIGIN).is_ok();
        assert_eq!(rules.rules.len(), 1 + 2 * usize::from(accepted), "{text}");
        let rule = found(&rules, "一\n\n测试 3\né").map(str::to_owned);
        (accepted, rule)
    };
    assert_eq!(merged(file), (true, Some("new".into())));
    let mut results = [0; 2];
    for at in 0..file.len() {
        for bit in 0..8 {
            let mut data = file.as_bytes().to_vec();
            data[at] ^= 1 << bit;
            let Ok(text) = String::from_utf8(data) else {
                continue;
            };
            let (accepted, rule) = merged(&text);
            assert!(accepted || rule.as_deref() == Some("old"), "{text}");
            results[usize::from(accepted)] += 1;
        }
    }
    assert!(results.iter().all(|count| *count > 100), "{results:?}");
}
