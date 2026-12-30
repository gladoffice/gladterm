//! Exercise the real readers together in a child so a hang, allocation failure
//! or stack overflow fails one test. GLADTERM_MUTATIONS adds seeded bit flips
//! and cuts large samples at each byte.
use super::process;
use serde_json::{Deserializer, Value, json};
use std::{env, process::Command, time::Duration};

fn extra() -> usize {
    env::var("GLADTERM_MUTATIONS").map_or(0, |n| n.parse().unwrap())
}

#[test]
fn reader_mutations() {
    let mut command = Command::new(env::current_exe().unwrap());
    command.args(["--ignored", "--test-threads=1", "mutate_reader_"]);
    let memory = 1024 * 1024 * 1024;
    process::kill_with_parent(&mut command);
    process::limit_memory(&mut command, memory);
    // They take a few seconds. A busy computer needs more.
    let time = Duration::from_secs(if extra() == 0 { 120 } else { 3600 });
    let mut group = process::Group::spawn(&mut command, Some(memory)).unwrap();
    assert!(group.wait(time, || false).unwrap().success());
}

pub(crate) fn bytes(seed: &[u8], mut read: impl FnMut(&[u8])) {
    let step = if extra() == 0 {
        1 + seed.len() / 512
    } else {
        1
    };
    for end in (0..seed.len()).step_by(step) {
        read(&seed[..end]);
    }
    read(seed);
    let mut pick = crate::seeded(0x5eed);
    let mut changed = seed.to_vec();
    for _ in 0..64 + extra() {
        let at = pick(seed.len());
        changed[at] ^= 1 << pick(8);
        read(&changed);
        changed[at] = seed[at];
    }
    let long = b"a[{(<>\"`*_|".iter().map(|&c| vec![c; 4096]);
    let odd = [
        b"\xff\x80".to_vec(),
        "文\u{202e}א\u{200b}".into(),
        b"18446744073709551616".to_vec(),
    ];
    for value in long.chain(odd) {
        let at = seed.len() / 2;
        read(&[&seed[..at], &value, &seed[at..]].concat());
    }
    let rows = Deserializer::from_slice(seed).into_iter();
    if let Ok(rows) = rows.collect::<Result<Vec<Value>, _>>() {
        values(rows, read);
    }
}

/// Replace each value in rows of JSON by one that no reader expects there.
fn values(rows: Vec<Value>, mut read: impl FnMut(&[u8])) {
    let mut paths: Vec<_> = (0..rows.len()).map(|i| format!("/{i}")).collect();
    let seed = Value::Array(rows);
    let mut next = 0;
    while let Some(path) = paths.get(next).cloned() {
        next += 1;
        let add = |key: String| format!("{path}/{}", key.replace('~', "~0").replace('/', "~1"));
        match seed.pointer(&path).unwrap() {
            Value::Object(map) => paths.extend(map.keys().cloned().map(add)),
            Value::Array(list) => paths.extend((0..list.len()).map(|i| add(i.to_string()))),
            _ => {}
        }
        for odd in [
            json!(null),
            json!(u64::MAX),
            json!("\n文\u{202e}א\u{200b}"),
            json!([]),
        ] {
            let mut value = seed.clone();
            *value.pointer_mut(&path).unwrap() = odd;
            let rows = value.as_array().unwrap().iter();
            let text: String = rows.map(|row| format!("{row}\n")).collect();
            read(text.as_bytes());
        }
    }
}

pub(crate) fn text(seed: &str, mut read: impl FnMut(&str)) {
    bytes(seed.as_bytes(), |data| read(&String::from_utf8_lossy(data)));
}
