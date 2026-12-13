use super::*;
use aho_corasick::AhoCorasick;

fn timed(mut run: impl FnMut(&str) -> u32, data: &str, expected: u32) -> f64 {
    let mut samples = Vec::new();
    for n in 0..192 {
        let start = Instant::now();
        assert_eq!(black_box(run(black_box(data))), expected);
        if n >= 64 {
            samples.push(start.elapsed().as_nanos());
        }
    }
    samples.sort_unstable();
    samples[63] as f64 / 1000.
}

pub fn compare() {
    let data: String = (0..128).map(fixture).collect();
    println!("plugins matching allLua_us eachFinder_us combined_us prefilterLua_us");
    for count in [1, 8, 64] {
        let cases = if count == 1 { vec![1] } else { vec![1, count] };
        for matching in cases {
            let patterns: Vec<_> = (0..count)
                .map(|i| {
                    if i < matching {
                        String::from("https://")
                    } else {
                        format!("tip{i:02}://")
                    }
                })
                .collect();
            let finders: Vec<_> = patterns.iter().map(Finder::new).collect();
            let multi = AhoCorasick::new(&patterns).unwrap();
            let mut scripts: Vec<_> = patterns.iter().map(|p| script(p)).collect();
            let expected = scalar(&data) * matching as u32;
            let naive = timed(|s| scripts.iter_mut().map(|f| f(s)).sum(), &data, expected);
            let per_rule = timed(
                |s| {
                    finders
                        .iter()
                        .map(|f| f.find_iter(s.as_bytes()).map(|i| i as u32 + 1).sum::<u32>())
                        .sum()
                },
                &data,
                expected,
            );
            // Overlaps: every extension receives each subscribed marker,
            // including duplicates registered by different extensions.
            let combined = timed(
                |s| {
                    multi
                        .find_overlapping_iter(s)
                        .map(|m| m.start() as u32 + 1)
                        .sum()
                },
                &data,
                expected,
            );
            let routed = timed(
                |s| {
                    let mut hits = [false; 64];
                    for m in multi.find_overlapping_iter(s) {
                        hits[m.pattern().as_usize()] = true;
                    }
                    scripts
                        .iter_mut()
                        .zip(hits)
                        .filter(|(_, hit)| *hit)
                        .map(|(f, _)| f(s))
                        .sum()
                },
                &data,
                expected,
            );
            println!(
                "{count:7} {matching:8} {naive:9.2} {per_rule:13.2} {combined:11.2} {routed:15.2}"
            );
        }
    }
}
