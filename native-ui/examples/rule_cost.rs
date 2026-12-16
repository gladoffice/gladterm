//! Measure the actual worker and the rule pass separately, without a window.
#[path = "../../shared/event_log.rs"]
pub mod event_log;
#[path = "../src/i18n.rs"]
pub mod i18n;
#[path = "../src/platform/mod.rs"]
pub mod platform;
#[path = "../../shared/plugin_paths.rs"]
pub mod plugin_paths;
#[path = "../src/rules.rs"]
mod rules;
#[path = "../src/worker.rs"]
pub mod worker;

use serde_json::json;
use std::{fs, time::Instant};
use worker::{Block, Reply, Worker};

fn summary(samples: &mut [u128]) -> String {
    samples.sort_unstable();
    format!(
        "{:.1}/{:.1}",
        samples[samples.len() / 2] as f64 / 1000.,
        samples[samples.len() * 95 / 100] as f64 / 1000.
    )
}

fn pss(pid: &str) -> i64 {
    let stats = fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).unwrap();
    stats
        .lines()
        .find(|line| line.starts_with("Pss:"))
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap()
}

fn memory(before: i64) {
    // The benchmark runs in a fresh process. Include children separately.
    // Linux attributes a plugin process to the worker thread that spawned it.
    let child: i64 = fs::read_dir("/proc/self/task")
        .unwrap()
        .map(|task| {
            let children = fs::read_to_string(task.unwrap().path().join("children")).unwrap();
            children.split_whitespace().map(pss).sum::<i64>()
        })
        .sum();
    println!(
        "PSS after warmup: host delta {} KiB, child {child} KiB",
        pss("self") - before
    );
}

// Compare adjacent ABCCBA samples inside one VM so that frequency changes
// between separate benchmark processes don't dominate the difference.
fn card_cost(lines: &[String], expected: &[Block]) {
    let script = tempfile::Builder::new().suffix(".lua").tempfile().unwrap();
    let lua = concat!(
        include_str!("../../plugins/lens.lua"),
        r#"
local base, step = handle, 0
function handle(e)
    local result = base(e)
    if step > 0 and step < 5 then
        local groups = {}
        for start = 0, #result.blocks - 4, 4 do
            groups[#groups + 1] = {
                id = "part-" .. start, kind = "code", title = "Source",
                start = start, count = 4,
                actions = {{id = "review", label = "Review"}}
            }
            if step == 2 or step == 3 then
                local card = groups[#groups]
                card.facts = {{label="Lines", value="4"}, {label="Source", value="Shell"},
                              {label="Offset", value=tostring(start)}}
                card.actions[2] = {id="explain",label="Explain"}
                card.actions[3] = {id="ask",label="Ask",fields={
                    {id="notes",label="Notes",kind="text"}
                }}
            end
        end
        result.sections = groups
    end
    step = (step + 1) % 6
    return result
end
"#
    );
    fs::write(script.path(), lua).unwrap();
    let (worker, rx) = Worker::start(script.path().to_str().unwrap(), vec![]).unwrap();
    let mut samples = [vec![], vec![], vec![]];
    let mut delta = vec![];
    let mut extra = vec![];
    for round in 0..525 {
        let mut pair = [0i128; 3];
        for variant in [0, 1, 2, 2, 1, 0] {
            let start = Instant::now();
            worker.screen(lines.to_vec()).unwrap();
            let Reply::Screen(doc) = rx.recv_blocking().unwrap().unwrap().reply else {
                panic!()
            };
            let elapsed = start.elapsed().as_nanos();
            assert_eq!(doc.blocks, expected);
            assert_eq!(doc.sections.len(), if variant == 0 { 0 } else { 10 });
            for card in &doc.sections {
                assert_eq!(card.actions.len(), if variant == 1 { 1 } else { 3 });
                assert_eq!(card.facts.len(), if variant == 1 { 0 } else { 3 });
            }
            if round >= 25 {
                samples[variant].push(elapsed);
                pair[variant] += elapsed as i128;
            }
        }
        if round >= 25 {
            delta.push((pair[1] - pair[0]) / 2);
            extra.push((pair[2] - pair[1]) / 2);
        }
    }
    delta.sort_unstable();
    extra.sort_unstable();
    println!(
        "p50/p95 plain {} us, 10 cards {} us, 10 with facts + actions {} us, paired median deltas {:+.1} us and {:+.1} us",
        summary(&mut samples[0]),
        summary(&mut samples[1]),
        summary(&mut samples[2]),
        delta[delta.len() / 2] as f64 / 1000.,
        extra[extra.len() / 2] as f64 / 1000.
    );
}

// Measure the real Reader round trip. Keep the two fenced bodies identical
// and change only the language hint or one identifier between repaints.
fn rich_cost() {
    let (worker, rx) = Worker::start("builtin", vec![]).unwrap();
    let mut code = vec!["```rust".to_owned()];
    code.extend((0..38).map(|i| format!("fn run{i:02}() -> u32 {{ {i:02} + 1 }} // 任务")));
    code.push("```".into());
    let mut plain = code.clone();
    plain[0] = "```text".into();
    let mut prose = (0..40)
        .map(|i| format!("任务 **{i:02}** uses `run{i:02}` for *input*"))
        .collect();
    let mut editing = code.clone();
    for (name, lines) in [
        ("text", &mut plain),
        ("markdown", &mut prose),
        ("rust", &mut code),
        ("editing", &mut editing),
    ] {
        let mut samples = vec![];
        let mut cold = 0;
        for i in 0..525 {
            if name == "editing" {
                lines[20].replace_range(6..8, if i % 2 == 0 { "42" } else { "19" });
            }
            let start = Instant::now();
            worker.screen(lines.clone()).unwrap();
            let update = rx.recv_blocking().unwrap().unwrap();
            let elapsed = start.elapsed().as_nanos();
            assert_eq!(update.lines.len(), if name == "markdown" { 40 } else { 38 });
            assert!(
                update
                    .lines
                    .iter()
                    .all(|l| l.spans.is_empty() == (name == "text"))
            );
            if i == 0 {
                cold = elapsed;
            } else if i >= 25 {
                samples.push(elapsed);
            }
        }
        println!(
            "{name}: first {} us, p50/p95 {} us",
            cold / 1000,
            summary(&mut samples)
        );
    }
}

fn main() {
    let path = format!(
        "{}/target/rules-{}.json",
        env!("CARGO_MANIFEST_DIR"),
        std::process::id()
    );
    let plugin = std::env::args().nth(1).unwrap_or_else(|| "builtin".into());
    if plugin == "--rich" {
        return rich_cost();
    }
    println!("Plugin {plugin}");
    let include_urls = std::env::args().nth(2).as_deref() == Some("urls");
    let lines: Vec<String> = (0..40)
        .map(|i| {
            let suffix = if include_urls && i % 8 == 0 {
                "https://example.org/"
            } else {
                ""
            };
            format!("中文 [{i:02}] {}{suffix}", "x".repeat(92 - suffix.len()))
        })
        .collect();
    let mut blank: Vec<_> = lines
        .iter()
        .map(|text| Block {
            style: "body".into(),
            text: text.clone(),
            links: if text.ends_with("https://example.org/") {
                vec![gladterm_plugin::Link::Copy(80, 100)]
            } else {
                vec![]
            },
        })
        .collect();
    if plugin == "--cards" {
        return card_cost(&lines, &blank);
    }
    let before = pss("self");
    let mut first = true;
    for n in [0, 1, 4, 16, 64, 16, 4, 1, 0] {
        let config: Vec<_> = (0..n)
            .map(|i| json!({"find":format!("[{i:02}]"),"copy":true,"style":"accent"}))
            .collect();
        fs::write(&path, serde_json::to_string(&config).unwrap()).unwrap();
        let paths = if n > 0 { vec![path.clone()] } else { vec![] };
        let rules = rules::load(&paths).unwrap();
        let start = Instant::now();
        let (worker, rx) = Worker::start(&plugin, paths).unwrap();
        let project = || {
            worker.screen(lines.clone()).unwrap();
            let Reply::Screen(worker::Screen {
                blocks,
                readonly: false,
                ..
            }) = rx.recv_blocking().unwrap().unwrap().reply
            else {
                panic!()
            };
            blocks
        };
        let expected = project();
        let cold = start.elapsed().as_micros();
        assert_eq!(
            expected.iter().map(|b| b.links.len()).sum::<usize>(),
            n.min(40) + if include_urls { 5 } else { 0 }
        );
        // Use the plugin's own URL actions for the isolated rule pass. Check
        // their Copy ranges against the fixture before retaining the metadata.
        if first && include_urls {
            for (base, block) in blank.iter_mut().zip(&expected) {
                if let [link] = block.links.as_slice() {
                    assert!(link.copies());
                    assert_eq!(base.links[0].bounds(), link.bounds());
                    base.links.clone_from(&block.links);
                }
            }
        }
        worker.draft("/upper ok".into(), None).unwrap();
        assert_eq!(
            rx.recv_blocking().unwrap().unwrap().reply,
            Reply::Draft { text: "OK".into() }
        );
        let mut rpc = vec![];
        let mut local = vec![];
        for i in 0..340 {
            let mut blocks = blank.clone();
            let start = Instant::now();
            rules::apply(&rules, &mut blocks, &mut false).unwrap();
            let cpu = start.elapsed().as_nanos();
            assert_eq!(blocks, expected);
            let start = Instant::now();
            let result = project();
            let whole = start.elapsed().as_nanos();
            assert_eq!(result, expected);
            if i >= 40 {
                rpc.push(whole);
                local.push(cpu);
            }
        }
        if first {
            memory(before);
            first = false;
        }
        println!(
            "{n} rules, cold {cold} us, rules {} us, worker {} us",
            summary(&mut local),
            summary(&mut rpc)
        );
    }
    fs::remove_file(path).unwrap();
    // Many rejected candidates for one link per row.
    let config: Vec<_> = (1..=64)
        .rev()
        .map(|n| json!({"find":"a".repeat(n),"copy":true}))
        .collect();
    let rules: Vec<rules::Rule> = serde_json::from_value(json!(config)).unwrap();
    let mut samples = vec![];
    for _ in 0..40 {
        let mut blocks = vec![
            Block {
                style: "body".into(),
                text: "a".repeat(64),
                links: vec![]
            };
            40
        ];
        let start = Instant::now();
        rules::apply(&rules, &mut blocks, &mut false).unwrap();
        samples.push(start.elapsed().as_nanos());
        assert!(
            blocks
                .iter()
                .all(|block| block.links == [gladterm_plugin::Link::Copy(0, 64)])
        );
    }
    println!("overlap {} us", summary(&mut samples));
}
