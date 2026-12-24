//! Check what a launcher records against the journals that the desktop replays.
//! Set GLADTERM_UPDATE_REPLAY after a deliberate change to write them again.
use serde_json::{Value, json};
use std::{
    env,
    fs::{self, File},
    io::Write,
    path::Path,
};

pub fn check(program: &str, mut record: impl FnMut(&Path, &Value)) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("native-ui/tests/chat_replay");
    let input = fs::read(folder.join(format!("{program}.json"))).unwrap();
    let input: Value = serde_json::from_slice(&input).unwrap();
    let mut journals = Vec::new();
    for case in input["cases"].as_array().unwrap() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("events.jsonl");
        File::create(&log).unwrap();
        let mut seen = 0;
        let mut steps = Vec::new();
        for step in case["steps"].as_array().unwrap() {
            if step["log"].is_object() {
                let mut file = File::options().append(true).open(&log).unwrap();
                writeln!(file, "{}", step["log"]).unwrap();
            } else {
                record(&log, &step["in"]);
            }
            let text = fs::read_to_string(&log).unwrap();
            let rows = text[seen..].lines().map(|line| {
                let mut row: Value = serde_json::from_str(line).unwrap();
                // Only this ID depends on the time.
                if row["message_id"]
                    .as_str()
                    .is_some_and(|id| id.starts_with("notice-"))
                {
                    row["message_id"] = "notice-status-event-1".into();
                }
                row
            });
            steps.push(format!("  {}", json!(rows.collect::<Vec<_>>())));
            seen = text.len();
        }
        journals.push(format!(" {}: [\n{}\n ]", case["name"], steps.join(",\n")));
    }
    let journals = format!("{{\n{}\n}}\n", journals.join(",\n"));
    assert!(!journals.contains("PRIVATE"), "{journals}");
    let file = folder.join(format!("{program}-journal.json"));
    if env::var_os("GLADTERM_UPDATE_REPLAY").is_some() {
        fs::write(file, journals).unwrap();
    } else {
        assert!(
            fs::read_to_string(&file).unwrap() == journals,
            "{} is out of date.\n{journals}",
            file.display()
        );
    }
}
