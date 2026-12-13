//! A microbenchmark of extension boundaries, not a production plugin host.
use memchr::memmem::Finder;
use mlua::{Lua, StdLib};
use std::hint::black_box;
use std::io::{self, Read, Write};
use std::process::{self, Child, Command, Stdio};
use std::time::Instant;
use wasmi::{Config, Engine, Linker, Module, Store};

const PREFIX: &[u8] = b"https://";
type Scan = Box<dyn FnMut(&str) -> u32>;

fn fixture(row: usize) -> String {
    let mut line = format!("编译 {row:03} \"core\" 🙂 ");
    if row.is_multiple_of(8) {
        line.push_str("https://example.test/x");
    }
    line.push_str(&" ".repeat(119 - line.len()));
    line.push('\n');
    line
}

fn native() -> Scan {
    let finder = Finder::new(PREFIX);
    Box::new(move |s| finder.find_iter(s.as_bytes()).map(|i| i as u32 + 1).sum())
}

fn scalar(s: &str) -> u32 {
    s.as_bytes()
        .windows(8)
        .enumerate()
        .filter_map(|(i, b)| (b == PREFIX).then_some(i as u32 + 1))
        .sum()
}

fn script(prefix: &str) -> Scan {
    let lua = Lua::new_with(StdLib::STRING, Default::default()).unwrap();
    lua.set_memory_limit(2 << 20).unwrap();
    let f: mlua::Function = lua.load(include_str!("../scan.lua")).call(prefix).unwrap();
    Box::new(move |s| {
        let data = lua.create_string(s).unwrap();
        f.call(data).unwrap()
    })
}

fn interpreter(meter: bool, bytes: &[u8]) -> Scan {
    let mut config = Config::default();
    config.consume_fuel(meter);
    let engine = Engine::new(&config);
    let mut store = Store::new(&engine, ());
    let module = Module::new(&engine, bytes).unwrap();
    let instance = Linker::new(&engine)
        .instantiate_and_start(&mut store, &module)
        .unwrap();
    let mem = instance.get_memory(&store, "memory").unwrap();
    let f = instance.get_typed_func::<u32, u32>(&store, "scan").unwrap();
    Box::new(move |s| {
        if meter {
            store.set_fuel(1_000_000).unwrap();
        }
        mem.write(&mut store, 0, s.as_bytes()).unwrap();
        f.call(&mut store, s.len() as u32).unwrap()
    })
}

fn worker(json: bool) {
    let mut scan = native();
    let mut buf = [0; 65536];
    let mut header = [0; 4];
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    while input.read_exact(&mut header).is_ok() {
        let bytes = &mut buf[..u32::from_le_bytes(header) as usize];
        input.read_exact(bytes).unwrap();
        let sum = if json {
            scan(&serde_json::from_slice::<String>(bytes).unwrap())
        } else {
            scan(str::from_utf8(bytes).unwrap())
        };
        output.write_all(&sum.to_le_bytes()).unwrap();
        output.flush().unwrap();
    }
}

fn rpc(mode: &str, wasm: &[u8]) -> (Scan, Child) {
    let json = mode.ends_with("json");
    let mut cmd = if mode.starts_with("rust") {
        let mut c = Command::new(std::env::current_exe().unwrap());
        c.args(["worker", mode]);
        c
    } else {
        let mut c = Command::new("node");
        c.args(["-e", include_str!("../worker.cjs"), mode]);
        if mode == "jit" {
            let code: String = wasm.iter().map(|b| format!("{b:02x}")).collect();
            c.arg(code);
        }
        c
    };
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = child.stdout.take().unwrap();
    let scan = move |s: &str| {
        let encoded;
        let payload = if json {
            encoded = serde_json::to_vec(s).unwrap();
            &encoded[..]
        } else {
            s.as_bytes()
        };
        input
            .write_all(&(payload.len() as u32).to_le_bytes())
            .unwrap();
        input.write_all(payload).unwrap();
        let mut answer = [0; 4];
        output.read_exact(&mut answer).unwrap();
        u32::from_le_bytes(answer)
    };
    (Box::new(scan), child)
}

fn pss(pid: u32) -> u64 {
    let info = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).unwrap();
    let line = info.lines().find(|line| line.starts_with("Pss:")).unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

fn run(mode: &str) {
    let wasm = wat::parse_str(include_str!("../scan.wat")).unwrap();
    let data: String = (0..128).map(fixture).collect();
    let before = pss(process::id());
    let start = Instant::now();
    let mut child = None;
    let mut scan: Scan = match mode {
        "native" => native(),
        "scalar" => Box::new(scalar),
        "lua" => script("https://"),
        "wasmi" | "meter" => interpreter(mode == "meter", &wasm),
        "rust-bin" | "rust-json" | "js-bin" | "js-json" | "jit" => {
            let (f, process) = rpc(mode, &wasm);
            child = Some(process);
            f
        }
        _ => panic!("unknown mode {mode}"),
    };
    let first = scan(&data[..120]);
    let cold = start.elapsed().as_micros();
    assert_eq!(first, scalar(&data[..120]));
    for rows in [1, 16, 128] {
        let blocks: Vec<_> = data
            .as_bytes()
            .chunks(120 * rows)
            .map(|s| {
                let s = str::from_utf8(s).unwrap();
                (s, scalar(s))
            })
            .collect();
        let mut times = Vec::new();
        for n in 0..384 {
            let start = Instant::now();
            for &(s, expected) in &blocks {
                assert_eq!(black_box(scan(black_box(s))), expected);
            }
            if n >= 128 {
                times.push(start.elapsed().as_nanos());
            }
        }
        times.sort_unstable();
        let host_delta = pss(process::id()) as i64 - before as i64;
        let guest = child.as_ref().map(|c| pss(c.id())).unwrap_or(0);
        println!(
            "{mode:10} {rows:3} {:8.2} {:8.2} {cold:6} {host_delta:6} {guest:6}",
            times[127] as f64 / 1000.,
            times[243] as f64 / 1000.
        );
    }
    drop(scan);
    if let Some(mut c) = child {
        assert!(c.wait().unwrap().success());
    }
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    match args[1].as_str() {
        "worker" => worker(args[2].ends_with("json")),
        "fanout" => fanout::compare(),
        m => run(m),
    }
}

mod fanout;
#[cfg(test)]
mod tests;
