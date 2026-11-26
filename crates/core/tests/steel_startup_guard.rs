//! Steel startup regression guard (M0 `≤ 5 ms` snapshot restore + config image cache).
//!
//! Run in release mode to enforce the 5 ms snapshot restore budget:
//!   `cargo test --offline --locked --release --features steel --test steel_startup_guard -- --nocapture`

#![cfg(feature = "steel")]

use std::time::Instant;

use steel::steel_vm::engine::{Engine, NonInteractiveProgramImage};
use steel::steel_vm::primitives::{ALL_MODULES, register_builtin_modules};

fn base_engine() -> Engine {
    let mut engine = Engine::new_raw_no_kernel();
    register_builtin_modules(&mut engine, false);
    engine
}

struct SnapshotArtifact {
    all_modules_bytes: Vec<u8>,
    prelude_bytes: Vec<u8>,
    macro_env: Vec<u8>,
    fn_id: usize,
    syn_id: usize,
}

fn build_snapshot() -> SnapshotArtifact {
    let mut writer = base_engine();
    let all_img = writer
        .emit_program_image(ALL_MODULES, None)
        .expect("emit ALL_MODULES image");
    let all_modules_bytes = all_img.as_bytes();
    writer
        .run_program_image(all_img)
        .expect("run ALL_MODULES image");

    let prelude_img = writer
        .emit_program_image(steel::PRELUDE, None)
        .expect("emit PRELUDE image");
    let prelude_bytes = prelude_img.as_bytes();
    writer
        .run_program_image(prelude_img)
        .expect("run PRELUDE image");

    let macro_env = writer.macro_env_bytes();
    let (fn_id, syn_id) = Engine::id_counters();
    SnapshotArtifact {
        all_modules_bytes,
        prelude_bytes,
        macro_env,
        fn_id,
        syn_id,
    }
}

fn restore_from_snapshot(snap: &SnapshotArtifact) -> Engine {
    let mut engine = base_engine();
    let all_img = NonInteractiveProgramImage::from_bytes(&snap.all_modules_bytes);
    engine
        .run_program_image(all_img)
        .expect("restore ALL_MODULES");
    let prelude_img = NonInteractiveProgramImage::from_bytes(&snap.prelude_bytes);
    engine
        .run_program_image(prelude_img)
        .expect("restore PRELUDE");
    engine
        .install_macro_env_bytes(&snap.macro_env)
        .expect("restore macro env");
    Engine::bump_id_counters(snap.fn_id, snap.syn_id);
    engine
}

fn median_ms(samples: &mut [f64]) -> f64 {
    samples.sort_by(|a, b| a.total_cmp(b));
    samples[samples.len() / 2]
}

#[test]
fn snapshot_restore_stays_within_5ms_budget_and_runs_prelude() {
    let snap = build_snapshot();

    // Warmup once so allocator/caches settle, then measure 7 fresh restores.
    let mut warm = restore_from_snapshot(&snap);
    let check = warm
        .compile_and_run_raw_program(
            r#"
            (define acc (box 0))
            (when #t
              (for-each (lambda (x) (set-box! acc (+ (unbox acc) (* x x)))) '(1 2 3 4)))
            (unbox acc)
            "#,
        )
        .expect("prelude eval after snapshot restore");
    assert_eq!(format!("{:?}", check.last().unwrap()), "30");

    let mut samples_ms = Vec::with_capacity(7);
    for _ in 0..7 {
        let t0 = Instant::now();
        let mut eng = restore_from_snapshot(&snap);
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        // Verify restored engine is live and usable.
        let out = eng
            .compile_and_run_raw_program("(+ 20 22)")
            .expect("eval on restored engine");
        assert_eq!(format!("{:?}", out.last().unwrap()), "42");
        samples_ms.push(elapsed_ms);
    }

    let med = median_ms(&mut samples_ms);
    eprintln!(
        "steel_startup_guard: snapshot bytes={}B (all={}B, prelude={}B, macros={}B), median restore={:.3}ms (samples={:.3?})",
        snap.all_modules_bytes.len() + snap.prelude_bytes.len() + snap.macro_env.len(),
        snap.all_modules_bytes.len(),
        snap.prelude_bytes.len(),
        snap.macro_env.len(),
        med,
        samples_ms
    );

    #[cfg(not(debug_assertions))]
    assert!(
        med <= 5.0,
        "Steel snapshot restore regressed above 5.0 ms budget: median={med:.3}ms ({samples_ms:.3?})"
    );
    #[cfg(debug_assertions)]
    assert!(
        med <= 250.0,
        "Steel snapshot restore debug sanity ceiling exceeded: median={med:.3}ms"
    );
}

#[test]
fn config_program_image_cache_matches_cold_eval_and_is_faster() {
    let snap = build_snapshot();

    // Build a realistic user config script (~40 definitions + hash tables).
    let mut config_src = String::new();
    for i in 0..40 {
        config_src.push_str(&format!(
            "(define (cfg-fn-{i} x) (hash \"id\" {i} \"val\" (+ x {i}) \"tag\" \"k{i}\"))\n"
        ));
    }
    config_src.push_str(
        "(foldl (lambda (h acc) (+ acc (hash-ref h \"val\"))) 0 (list (cfg-fn-0 1) (cfg-fn-19 2) (cfg-fn-39 3)))",
    );

    // Emit cached config image once.
    let mut emitter = restore_from_snapshot(&snap);
    let cfg_img = emitter
        .emit_program_image(config_src.clone(), None)
        .expect("emit config image");
    let cfg_bytes = cfg_img.as_bytes();
    assert!(!cfg_bytes.is_empty());

    // Measure cold compile+run vs cached image load+run over 5 runs each.
    let mut cold_ms = Vec::with_capacity(5);
    let mut warm_ms = Vec::with_capacity(5);
    let mut cold_result = String::new();
    let mut warm_result = String::new();

    for _ in 0..5 {
        let mut e_cold = restore_from_snapshot(&snap);
        let t0 = Instant::now();
        let res = e_cold
            .compile_and_run_raw_program(config_src.clone())
            .expect("cold config eval");
        cold_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
        cold_result = format!("{:?}", res.last().unwrap());

        let mut e_warm = restore_from_snapshot(&snap);
        let t1 = Instant::now();
        let img = NonInteractiveProgramImage::from_bytes(&cfg_bytes);
        let res2 = e_warm.run_program_image(img).expect("cached config eval");
        warm_ms.push(t1.elapsed().as_secs_f64() * 1000.0);
        warm_result = format!("{:?}", res2.last().unwrap());
    }

    assert_eq!(cold_result, "64");
    assert_eq!(warm_result, cold_result);

    let med_cold = median_ms(&mut cold_ms);
    let med_warm = median_ms(&mut warm_ms);
    eprintln!(
        "steel_startup_guard: config image={}B, cold={:.3}ms, cached={:.3}ms (speedup={:.2}x)",
        cfg_bytes.len(),
        med_cold,
        med_warm,
        med_cold / med_warm.max(0.001)
    );
    assert!(
        med_warm < med_cold,
        "cached config image ({med_warm:.3}ms) must be faster than cold compile ({med_cold:.3}ms)"
    );
}
