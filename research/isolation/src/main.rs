//! A local experiment. All fixtures are built here and no external plugin is loaded.
use std::time::Instant;
use wasmi::{
    CompilationMode, Config, EnforcedLimits, Engine, Error, Instance, Linker, Module, Store,
    StoreLimits, StoreLimitsBuilder, TrapCode,
};

const PAGE: usize = 65_536;
const MAX_MODULE: usize = 32 * 1024;
const FUEL: u64 = 10_000;
const WARNING: &str = include_str!("../warning.wat");
const TEXT: &str = "! 磁盘空间不足 🙂";

fn config() -> Config {
    let mut config = Config::default();
    config
        .consume_fuel(true)
        .compilation_mode(CompilationMode::Eager)
        .enforced_limits(EnforcedLimits::strict())
        .allow_start_fn(false)
        .set_max_recursion_depth(64)
        .set_max_stack_height(64 * 1024);
    config
}

fn compile(bytes: &[u8]) -> Result<Module, Error> {
    if bytes.len() > MAX_MODULE {
        return Err(Error::new("请将模块缩小到 32 KiB 以内"));
    }
    let module = Module::new(&Engine::new(&config()), bytes)?;
    if module.imports().next().is_some() {
        return Err(Error::new("请移除全部外部导入"));
    }
    Ok(module)
}

fn instantiate(module: &Module, fuel: u64) -> Result<(Store<StoreLimits>, Instance), Error> {
    let limits = StoreLimitsBuilder::new()
        .instances(1)
        .memories(1)
        .memory_size(PAGE)
        .tables(0)
        .trap_on_grow_failure(true)
        .build();
    let mut store = Store::new(module.engine(), limits);
    store.limiter(|limits| limits);
    store.set_fuel(fuel)?;
    let instance = Linker::new(module.engine()).instantiate_and_start(&mut store, module)?;
    Ok((store, instance))
}

#[derive(Debug, PartialEq)]
enum Style {
    Plain,
    Warning,
}

// Keep only compiled code between paragraphs. Even a successful guest may retain bytes.
fn evaluate(module: &Module, text: &str) -> Result<(Style, u64), Error> {
    let (mut store, instance) = instantiate(module, FUEL)?;
    let memory = instance
        .get_memory(&store, "memory")
        .ok_or_else(|| Error::new("请导出 memory"))?;
    let style = instance.get_typed_func::<u32, i32>(&store, "style")?;
    memory.write(&mut store, 0, text.as_bytes())?;
    let result = match style.call(&mut store, text.len() as u32)? {
        0 => Style::Plain,
        1 => Style::Warning,
        other => return Err(Error::new(format!("未知样式 {other}，请返回 0 或 1"))),
    };
    Ok((result, FUEL - store.get_fuel()?))
}

struct Plugin(Option<Module>);

impl Plugin {
    fn enable(bytes: &[u8]) -> Result<Self, Error> {
        Ok(Self(Some(compile(bytes)?)))
    }

    fn render(&mut self, text: &str) -> (Style, Option<Error>) {
        let Some(module) = &self.0 else {
            return (Style::Plain, None);
        };
        if text.len() > PAGE {
            return (
                Style::Plain,
                Some(Error::new("段落超过 64 KiB，已跳过样式")),
            );
        }
        match evaluate(module, text) {
            Ok((style, _)) => (style, None),
            Err(error) => {
                self.0 = None;
                (Style::Plain, Some(error))
            }
        }
    }
}

fn fixture(body: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module (memory (export "memory") 1)
            (func (export "style") (param i32) (result i32) {body}))"#
    ))
    .unwrap()
}

fn faulty() -> Vec<u8> {
    fixture(
        "(if (i32.eq (i32.load8_u (i32.const 0)) (i32.const 63))
           (then (i32.store8 (i32.const 4096) (i32.const 1))
                 (loop $again (br $again))))
         (i32.eqz (i32.load8_u (i32.const 4096)))",
    )
}

fn main() -> Result<(), Error> {
    let bytes = wat::parse_str(WARNING).unwrap();
    let faulty_bytes = faulty();
    let mut healthy = Plugin::enable(&bytes)?;
    let mut broken = Plugin::enable(&faulty_bytes)?;
    for (name, plugin, text) in [
        ("异常插件", &mut broken, "? 触发循环"),
        ("独立插件", &mut healthy, TEXT),
    ] {
        let (style, error) = plugin.render(text);
        println!("{name} [{style:?}] {text}");
        if let Some(error) = error {
            println!("样式插件已停用，请修复后重新启用（{error}）");
        }
    }
    println!("停用后 [{:?}] {TEXT}", broken.render(TEXT).0);
    broken = Plugin::enable(&faulty_bytes)?;
    println!("重新启用 [{:?}] {TEXT}", broken.render(TEXT).0);

    println!("warning.wasm {} B，调用前均建立新 Store", bytes.len());
    for mode in [CompilationMode::Eager, CompilationMode::LazyTranslation] {
        let module = Module::new(&Engine::new(config().compilation_mode(mode)), &bytes)?;
        let first = evaluate(&module, TEXT)?;
        let second = evaluate(&module, TEXT)?;
        println!("{mode:?} 首次 / 再次 fuel = {} / {}", first.1, second.1);
    }

    // Measure the cost imposed on a healthy neighbour by a synchronous failure.
    let mut samples = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    for i in 0..110 {
        let mut bad = Plugin::enable(&faulty_bytes)?;
        let start = Instant::now();
        let mut good = Plugin::enable(&bytes)?;
        let compiled = Instant::now();
        let first = good.render(TEXT);
        let rendered = Instant::now();
        let failure = bad.render("? 触发循环");
        let failed = Instant::now();
        let next = good.render(TEXT);
        let done = Instant::now();
        assert_eq!(first.0, Style::Warning);
        assert_eq!(failure.1.unwrap().as_trap_code(), Some(TrapCode::OutOfFuel));
        assert_eq!(next.0, Style::Warning);
        if i >= 10 {
            samples[0].push(compiled - start);
            samples[1].push(rendered - compiled);
            samples[2].push(failed - rendered);
            samples[3].push(done - failed);
        }
    }
    for (label, mut times) in ["启用", "正常首段", "耗尽并停用", "另一插件下一段"]
        .into_iter()
        .zip(samples)
    {
        times.sort_unstable();
        println!("{label} p50 / p95 = {:?} / {:?}", times[49], times[94]);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
