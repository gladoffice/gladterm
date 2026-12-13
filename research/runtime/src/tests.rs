use super::*;
use mlua::HookTriggers;
use wasmi::{StoreLimitsBuilder, TrapCode};

#[test]
fn same_byte_positions_for_unicode_and_adjacent_prefixes() {
    let code = wat::parse_str(include_str!("../scan.wat")).unwrap();
    for mut plugin in [native(), script("https://"), interpreter(true, &code)] {
        assert_eq!(plugin("中🙂https://https://"), 8 + 16);
        assert_eq!(plugin("https:/"), 0);
        // Chunk-local rules miss a match across two reads.
        assert_eq!(plugin("https:") + plugin("//example"), 0);
        assert_eq!(plugin("https://example"), 1);
    }
}

#[test]
fn lua_hook_error_is_catchable_by_script() {
    let lua = Lua::new_with(StdLib::STRING, Default::default()).unwrap();
    lua.set_hook(HookTriggers::new().every_nth_instruction(100), |_, _| {
        Err(mlua::Error::RuntimeError("budget".into()))
    })
    .unwrap();
    let code = r#"
        local ok = pcall(function() for i=1,10000 do end end)
        return ok, "still executing"
    "#;
    let (ok, result): (bool, String) = lua.load(code).eval().unwrap();
    assert!(!ok);
    assert_eq!(result, "still executing");
}

#[test]
fn lua_string_library_and_base_are_not_a_sandbox() {
    let lua = Lua::new_with(StdLib::STRING, Default::default()).unwrap();
    let can_load: bool = lua
        .load("return type(loadfile) == 'function'")
        .eval()
        .unwrap();
    assert!(can_load);
    lua.set_memory_limit(128 * 1024).unwrap();
    let allocated = lua.load("return string.rep('x', 1048576)").eval::<String>();
    assert!(matches!(allocated, Err(mlua::Error::MemoryError(_))));
}

#[test]
fn wasm_trap_does_not_roll_back_guest_state() {
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let plugin = r#"(module
        (memory (export "memory") 1)
        (func (export "grow") (result i32) (memory.grow (i32.const 1)))
        (func (export "bad")
            (i32.store (i32.const 0) (i32.const 42))
            (loop $again (br $again))))"#;
    let module = Module::new(&engine, plugin).unwrap();
    for _ in 0..2 {
        let limits = StoreLimitsBuilder::new().memory_size(65536).build();
        let mut store = Store::new(&engine, limits);
        store.limiter(|l| l);
        store.set_fuel(100_000).unwrap();
        let instance = Linker::new(&engine)
            .instantiate_and_start(&mut store, &module)
            .unwrap();
        let mem = instance.get_memory(&store, "memory").unwrap();
        assert_eq!(mem.data(&store)[0], 0);
        let grow = instance.get_typed_func::<(), i32>(&store, "grow").unwrap();
        assert_eq!(grow.call(&mut store, ()).unwrap(), -1);
        let bad = instance.get_typed_func::<(), ()>(&store, "bad").unwrap();
        let error = bad.call(&mut store, ()).unwrap_err();
        assert_eq!(error.as_trap_code(), Some(TrapCode::OutOfFuel));
        assert_eq!(mem.data(&store)[0], 42);
    }
}
