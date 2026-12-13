mod rules;
#[cfg(test)]
mod tests;

use rules::{Effect::*, Mode, Reader, Rule};
use std::{hint::black_box, time::Instant};

const WARM: usize = 32;
const RUNS: usize = 128;

fn timed(run: impl FnOnce()) -> u128 {
    let start = Instant::now();
    run();
    start.elapsed().as_nanos()
}

fn summary(mut times: Vec<u128>) -> String {
    times.sort_unstable();
    format!(
        "{:.2}/{:.2}",
        times[RUNS / 2 - 1] as f64 / 1000.,
        times[RUNS * 95 / 100] as f64 / 1000.
    )
}

fn lifecycle(n: usize, rules: &[Rule]) {
    for mode in [Mode::Each, Mode::Shared] {
        let mut reader = Reader::default();
        let mut reload = Vec::new();
        let mut close = Vec::new();
        for i in 0..WARM + RUNS {
            reader.reload(mode, rules).unwrap();
            let replace = timed(|| reader.reload(mode, black_box(rules)).unwrap());
            let disable = timed(|| reader.reload(mode, black_box(&[])).unwrap());
            if i >= WARM {
                reload.push(replace);
                close.push(disable);
            }
        }
        let name = match mode {
            Mode::Each => "each",
            Mode::Shared | Mode::Grouped => "shared",
        };
        println!(
            "lifecycle {n:2} {name:6} reload={} close={}",
            summary(reload),
            summary(close)
        );
    }
}

fn compare(n: usize, case: &str, rules: &[Rule], lines: &[String]) {
    let plans = [Mode::Each, Mode::Shared, Mode::Grouped].map(|mode| {
        let mut reader = Reader::default();
        reader.reload(mode, rules).unwrap();
        reader
    });
    let hits = plans[0].candidates(lines);
    assert_eq!(hits, plans[1].candidates(lines));
    let expected = plans[0].render(lines).unwrap();
    assert_eq!(expected, plans[1].render(lines).unwrap());
    assert_eq!(expected, plans[2].render(lines).unwrap());
    let buttons: usize = expected.iter().map(|p| p.links.len()).sum();
    let mut scan = [vec![], vec![]];
    let mut render = [vec![], vec![], vec![]];
    for i in 0..WARM + RUNS {
        for j in [i % 2, 1 - i % 2] {
            let plan = &plans[j];
            let collect = timed(|| {
                black_box(plan.candidates(black_box(lines)));
            });
            if i >= WARM {
                scan[j].push(collect);
            }
        }
        for j in [i % 3, (i + 1) % 3, (i + 2) % 3] {
            let total = timed(|| drop(black_box(plans[j].render(black_box(lines)).unwrap())));
            if i >= WARM {
                render[j].push(total);
            }
        }
    }
    let [a, b] = scan.map(summary);
    let [c, d, e] = render.map(summary);
    println!("frame {n:2} {case:8} {hits:5} {buttons:2} {a:>15} {b:>15} {c:>15} {d:>15} {e:>15}");
}

fn frame(n: usize, tags: usize) -> Vec<String> {
    (0..40)
        .map(|row| {
            let active = if tags == 1 && row % 8 != 0 { 0 } else { tags };
            let ticket = if active > 0 { (row * 11) % n } else { 99 };
            let mut text = format!("中 👩‍💻 é {row:02} ISS-{ticket:02}");
            for j in 0..10 {
                let tag = if j < active { (row * 10 + j) % n } else { 99 };
                text.push_str(&format!(" TAG-{tag:02}"));
            }
            text.push_str(&" ".repeat(100 - text.chars().count()));
            text
        })
        .collect()
}

fn main() {
    println!(
        "microseconds, p50/p95. frame columns: plugins case hits buttons scanEach scanShared fullEach fullShared fullGrouped"
    );
    let disabled = Reader::default();
    let dense = frame(64, 10);
    let mut off = Vec::new();
    for i in 0..WARM + RUNS {
        let t = timed(|| {
            for _ in 0..1000 {
                drop(black_box(
                    black_box(&disabled).render(black_box(&dense)).unwrap(),
                ));
            }
        });
        if i >= WARM {
            off.push(t);
        }
    }
    println!("disabled, 1000 frames {}", summary(off));
    for n in [1, 4, 16, 64] {
        let rules: Vec<_> = (0..n)
            .flat_map(|i| {
                [
                    Rule(format!("ISS-{i:02}"), i as u8, Copy),
                    Rule(
                        format!("TAG-{i:02}"),
                        i as u8,
                        Style(if i % 2 == 0 { "added" } else { "removed" }),
                    ),
                ]
            })
            .collect();
        lifecycle(n, &rules);
        for (case, tags) in [("none", 0), ("sparse", 1), ("dense", 10)] {
            compare(n, case, &rules, &frame(n, tags));
        }
    }
    let nested: Vec<_> = (1..=64)
        .map(|k| Rule("a".repeat(k), k as u8, Copy))
        .collect();
    let line = format!("{}{}", "a".repeat(64), " ".repeat(36));
    compare(64, "nested", &nested, &vec![line; 40]);
}
