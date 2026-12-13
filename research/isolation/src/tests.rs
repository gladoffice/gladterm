use super::*;
use wasmi::errors::{ErrorKind, InstantiationError, MemoryError};

fn warning() -> Plugin {
    Plugin::enable(&wat::parse_str(WARNING).unwrap()).unwrap()
}

#[test]
fn reader_marks_only_warnings_and_skips_oversize_text_once() {
    let mut plugin = warning();
    assert_eq!(plugin.render(TEXT).0, Style::Warning);
    for text in ["!", "", "！普通中文", "🙂 ! "] {
        assert_eq!(plugin.render(text).0, Style::Plain);
    }
    let full = format!("! {}", "x".repeat(PAGE - 2));
    assert_eq!(plugin.render(&full).0, Style::Warning);
    let (style, error) = plugin.render(&(full + "x"));
    assert_eq!(style, Style::Plain);
    assert!(error.unwrap().to_string().contains("跳过"));
    assert_eq!(plugin.render(TEXT).0, Style::Warning);
}

#[test]
fn next_paragraph_cannot_read_the_previous_suffix() {
    let bytes = fixture("(i32.eq (i32.load8_u (i32.const 5)) (i32.const 33))");
    let mut plugin = Plugin::enable(&bytes).unwrap();
    assert_eq!(plugin.render("12345!").0, Style::Warning);
    let (style, error) = plugin.render("1");
    assert_eq!(style, Style::Plain);
    assert!(error.is_none());
}

#[test]
fn fuel_exhaustion_disables_only_one_plugin_until_reenabled() {
    let mut good = warning();
    let bytes = faulty();
    let mut bad = Plugin::enable(&bytes).unwrap();
    assert_eq!(bad.render(TEXT).0, Style::Warning);
    let (style, error) = bad.render("? 循环");
    assert_eq!(style, Style::Plain);
    assert_eq!(error.unwrap().as_trap_code(), Some(TrapCode::OutOfFuel));
    assert_eq!(good.render(TEXT).0, Style::Warning);
    let (style, error) = bad.render(TEXT);
    assert_eq!(style, Style::Plain);
    assert!(error.is_none());
    bad = Plugin::enable(&bytes).unwrap();
    assert_eq!(bad.render(TEXT).0, Style::Warning);
}

#[test]
fn faults_and_unrecognized_styles_leave_plain_text() {
    let mut good = warning();
    for (body, expected) in [
        ("unreachable", TrapCode::UnreachableCodeReached),
        ("i32.const 65536 i32.load8_u", TrapCode::MemoryOutOfBounds),
        ("i32.const 1 memory.grow", TrapCode::GrowthOperationLimited),
        ("local.get 0 call 0", TrapCode::StackOverflow),
    ] {
        let mut bad = Plugin::enable(&fixture(body)).unwrap();
        let (style, error) = bad.render(TEXT);
        assert_eq!(style, Style::Plain);
        assert_eq!(error.unwrap().as_trap_code(), Some(expected));
        assert_eq!(good.render(TEXT).0, Style::Warning);
    }
    let mut bad = Plugin::enable(&fixture("i32.const 42")).unwrap();
    let (style, error) = bad.render(TEXT);
    assert_eq!(style, Style::Plain);
    assert!(error.unwrap().to_string().contains("未知样式 42"));
    assert!(bad.render(TEXT).1.is_none());
}

#[test]
fn rejects_all_imports_even_if_unused_and_linker_supplies_none() {
    for import in [
        r#""wasi_snapshot_preview1" "clock_time_get" (func (param i32 i64 i32) (result i32))"#,
        r#""host" "memory" (memory 1)"#,
        r#""host" "table" (table 1 funcref)"#,
        r#""host" "global" (global i32)"#,
    ] {
        let bytes = wat::parse_str(format!("(module (import {import}))")).unwrap();
        assert!(
            compile(&bytes)
                .unwrap_err()
                .to_string()
                .contains("外部导入")
        );
        let module = Module::new(&Engine::new(&config()), &bytes).unwrap();
        let error = instantiate(&module, FUEL).err().unwrap();
        assert!(matches!(error.kind(), ErrorKind::Linker(_)));
    }
}

#[test]
fn limits_apply_before_the_first_style_call() {
    let bytes = wat::parse_str("(module (memory 2))").unwrap();
    let module = compile(&bytes).unwrap();
    let error = instantiate(&module, FUEL).err().unwrap();
    assert!(matches!(
        error.kind(),
        ErrorKind::Instantiation(InstantiationError::FailedToInstantiateMemory(
            MemoryError::ResourceLimiterDeniedAllocation
        ))
    ));
    let bytes = wat::parse_str("(module (table 1 funcref))").unwrap();
    let module = compile(&bytes).unwrap();
    let error = instantiate(&module, FUEL).err().unwrap();
    assert!(matches!(
        error.kind(),
        ErrorKind::Instantiation(InstantiationError::TooManyTables)
    ));
}

#[test]
fn no_text_loader_and_byte_limit_precedes_compilation() {
    assert!(matches!(
        compile(WARNING.as_bytes()).unwrap_err().kind(),
        ErrorKind::Wasm(_)
    ));
    let bytes = wat::parse_str(format!(r#"(module (data "{}"))"#, "x".repeat(MAX_MODULE))).unwrap();
    assert!(compile(&bytes).unwrap_err().to_string().contains("32 KiB"));
}

#[test]
fn start_is_rejected_or_charged_at_instantiation_if_allowed() {
    let bytes = wat::parse_str("(module (func (loop (br 0))) (start 0))").unwrap();
    assert!(matches!(
        compile(&bytes).unwrap_err().kind(),
        ErrorKind::Translation(_)
    ));
    let engine = Engine::new(config().allow_start_fn(true));
    let module = Module::new(&engine, bytes).unwrap();
    let error = instantiate(&module, FUEL).err().unwrap();
    assert_eq!(error.as_trap_code(), Some(TrapCode::OutOfFuel));
}

#[test]
fn zero_fuel_still_initializes_data_and_accepts_host_writes() {
    let bytes = wat::parse_str(
        r#"(module (memory (export "memory") 1) (data (i32.const 0) "abc")
            (func (export "style") (param i32) (result i32) (i32.const 1)))"#,
    )
    .unwrap();
    let module = compile(&bytes).unwrap();
    let (mut store, instance) = instantiate(&module, 0).unwrap();
    let mem = instance.get_memory(&store, "memory").unwrap();
    assert_eq!(&mem.data(&store)[..3], b"abc");
    mem.write(&mut store, 0, TEXT.as_bytes()).unwrap();
    assert_eq!(&mem.data(&store)[..TEXT.len()], TEXT.as_bytes());
    let style = instance
        .get_typed_func::<u32, i32>(&store, "style")
        .unwrap();
    let error = style.call(&mut store, TEXT.len() as u32).unwrap_err();
    assert_eq!(error.as_trap_code(), Some(TrapCode::OutOfFuel));
}
