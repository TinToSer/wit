use crate::models::{CompareRequest, ComparatorOutput};
use anyhow::{Context, Result, bail};
use std::path::Path;
use wasmi::{Config, Engine, Linker, Module, Store};

/// Runs a sandboxed WebAssembly comparator plugin via `wasmi` with strict fuel limits.
///
/// WASM ABI convention:
/// - Exports linear `memory`
/// - Exports `wit_alloc(len: i32) -> i32`
/// - Exports `wit_compare(left_ptr: i32, left_len: i32, right_ptr: i32, right_len: i32) -> i64`
///   where upper 32 bits = result ptr, lower 32 bits = result len (UTF-8 JSON `ComparatorOutput` or plain HTML).
pub fn run_wasm_comparator(wasm_path: &Path, req: &CompareRequest) -> Result<ComparatorOutput> {
    let wasm_bytes = std::fs::read(wasm_path)
        .with_context(|| format!("Failed to read WASM plugin: {}", wasm_path.display()))?;

    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = Module::new(&engine, &wasm_bytes)?;

    let mut store = Store::new(&engine, ());
    // Strict CPU budget (~50M instructions) so rogue plugins can never hang the server
    store.set_fuel(50_000_000)?;

    let linker = <Linker<()>>::new(&engine);
    let instance = linker.instantiate(&mut store, &module)?.start(&mut store)?;

    let memory = instance
        .get_memory(&store, "memory")
        .context("WASM plugin must export `memory`")?;
    let alloc = instance
        .get_typed_func::<i32, i32>(&store, "wit_alloc")
        .context("WASM plugin must export `wit_alloc(i32) -> i32`")?;
    let compare = instance
        .get_typed_func::<(i32, i32, i32, i32), i64>(&store, "wit_compare")
        .context("WASM plugin must export `wit_compare(i32, i32, i32, i32) -> i64`")?;

    let left_len = req.left_bytes.len() as i32;
    let right_len = req.right_bytes.len() as i32;
    let left_ptr = alloc.call(&mut store, left_len)?;
    let right_ptr = alloc.call(&mut store, right_len)?;

    memory.write(&mut store, left_ptr as usize, &req.left_bytes)?;
    memory.write(&mut store, right_ptr as usize, &req.right_bytes)?;

    let packed = compare.call(&mut store, (left_ptr, left_len, right_ptr, right_len))?;
    let out_ptr = ((packed as u64) >> 32) as usize;
    let out_len = ((packed as u64) & 0xFFFF_FFFF) as usize;

    if out_len > 8 * 1024 * 1024 {
        bail!("WASM plugin output exceeded 8 MB safety cap");
    }

    let mut out_buf = vec![0u8; out_len];
    memory.read(&store, out_ptr, &mut out_buf)?;
    let out_str = String::from_utf8_lossy(&out_buf).to_string();

    if let Ok(parsed) = serde_json::from_str::<ComparatorOutput>(&out_str) {
        Ok(parsed)
    } else if let Ok(json_val) = serde_json::from_str::<serde_json::Value>(&out_str) {
        Ok(ComparatorOutput::StructuredJson {
            summary: format!("WASM comparator output ({} bytes)", out_len),
            data: json_val,
        })
    } else {
        Ok(ComparatorOutput::Html {
            summary: format!("WASM comparator rendered output for {}", req.file_path),
            html: out_str,
        })
    }
}
