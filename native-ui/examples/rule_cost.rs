//! Measure the actual worker and the rule pass separately, without a window.
#[path = "../src/rules.rs"]
mod rules;
#[path = "../src/worker.rs"]
mod worker;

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

fn main() {
    let path = format!(
        "{}/target/rules-{}.json",
        env!("CARGO_MANIFEST_DIR"),
        std::process::id()
    );
    let plugin = concat!(env!("CARGO_MANIFEST_DIR"), "/../plugins/lens.py");
    let lines: Vec<String> = (0..40)
        .map(|i| format!("中文 [{i:02}] {}", "x".repeat(92)))
        .collect();
    let blank: Vec<_> = lines
        .iter()
        .map(|text| Block {
            style: "body".into(),
            text: text.clone(),
            links: vec![],
        })
        .collect();
    for n in [0, 1, 4, 16, 64, 16, 4, 1, 0] {
        let config: Vec<_> = (0..n)
            .map(|i| json!({"find":format!("[{i:02}]"),"copy":true,"style":"accent"}))
            .collect();
        fs::write(&path, serde_json::to_string(&config).unwrap()).unwrap();
        let paths = if n > 0 { vec![path.clone()] } else { vec![] };
        let rules = rules::load(&paths).unwrap();
        let start = Instant::now();
        let (worker, rx) = Worker::start(plugin, paths).unwrap();
        let project = || {
            worker.screen(lines.clone()).unwrap();
            let Reply::Screen {
                blocks,
                readonly: false,
            } = rx.recv_blocking().unwrap().unwrap()
            else {
                panic!()
            };
            blocks
        };
        let expected = project();
        let cold = start.elapsed().as_micros();
        assert_eq!(
            expected.iter().map(|b| b.links.len()).sum::<usize>(),
            n.min(40)
        );
        worker.draft("/upper ok".into()).unwrap();
        assert_eq!(
            rx.recv_blocking().unwrap().unwrap(),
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
        assert!(blocks.iter().all(|block| block.links == [(0, 64)]));
    }
    println!("overlap {} us", summary(&mut samples));
}
