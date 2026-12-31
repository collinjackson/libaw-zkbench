//! Proves one bot turn with the bot's module hidden, on Jolt's unmerged Whiteout branch
//! (a16z/jolt #2657). Experimental. Uses the prover calls of tests/akita_zk_e2e.rs (Jolt,
//! MIT OR Apache-2.0).
//!   PUBLIC=pub.bin HIDDEN=hidden.bin EXPECTED=journal.sha256 [EXEC=1] cargo test ... -- --nocapture
#![cfg(all(feature = "akita", feature = "zk", feature = "prover-fixtures", not(feature = "field-inline")))]
#![expect(clippy::expect_used, reason = "fails at the first error")]

mod support;

use std::{sync::Arc, time::Instant};

use akita_params::zk::AkitaZkConfig;
use common::jolt_device::MemoryConfig;
use jolt_akita::{
    zk::{AkitaZkScheduleArtifacts, AkitaZkVerifierSetup, CompletionMode, DEFAULT_CUT_LEVEL},
    AkitaChunkProfile, AkitaField, AkitaScheduleArtifacts,
};
use jolt_host::JoltProgramSource;
use jolt_host::Program;
use jolt_program::{
    execution::{ExecutionBackend, TraceInputs},
    preprocess::JoltProgramPreprocessing,
};
use jolt_prover::{
    akita::zk::{self, AkitaZkFinalGroup, AkitaZkOpening, AkitaZkSetup},
    ProverConfig,
};
use jolt_verifier::ProofTranscriptConfig;
use jolt_witness::{JoltVmWitnessConfig, JoltVmWitnessInputs, TraceBackend};
use rand_core::OsRng;
use tracer::execution_backend::TracerBackend;

#[test]
fn real_turn_with_hidden_module() {
    support::with_zk_stack(|| {
        let file = |k: &str| std::fs::read(std::env::var(k).expect(k)).expect(k);
        let inputs = postcard::to_stdvec(&file("PUBLIC")).expect("public input");
        let hidden = postcard::to_stdvec(&file("HIDDEN")).expect("hidden input");
        let expected = file("EXPECTED");

        let mut source = Program::new("real-turn-guest");
        source.set_func("real_turn");
        source.set_memory_config(MemoryConfig {
            max_input_size: 65536,
            max_untrusted_advice_size: 131_072,
            stack_size: 1 << 20,
            heap_size: 64 << 20,
            ..MemoryConfig::default()
        });
        let t = Instant::now();
        let (_, rows, _, device) = source.trace(&inputs, &hidden, &[]);
        assert!(!device.panic, "the guest panicked");
        assert_eq!(&device.outputs[..32], &expected[..], "another journal than the native run's");
        let cycles = rows.len();
        drop(rows);
        let padded = ProverConfig::padded_trace_length::<AkitaField>(cycles).expect("padded length");
        println!("traced in {:?}: {cycles} cycles, padded {padded} (2^{}); output matches the native run", t.elapsed(), padded.ilog2());
        if std::env::var("EXEC").is_ok() {
            return;
        }

        let layout = device.memory_layout;
        let program = Arc::new(source.build_jolt_program().expect("program"));
        let preprocessing = JoltProgramPreprocessing::new(
            program.expanded_bytecode.clone(),
            program.memory_init.clone(),
            layout.clone(),
            program.entry_address,
            padded,
            source.instruction_profile(),
        )
        .expect("program preprocessing");
        let trace = TracerBackend::new()
            .trace(&program, TraceInputs::new(inputs, hidden, vec![], support::memory_config(&layout)))
            .expect("trace");
        let config = ProverConfig::derive_from_dimensions::<AkitaField>(
            trace.dimensions,
            &preprocessing.memory_layout,
            preprocessing.ram.min_bytecode_address,
            preprocessing.ram.bytecode_words.len(),
            preprocessing.max_padded_trace_length,
        )
        .expect("config");
        let group = match config.one_hot_config.committed_chunk_bits() {
            4 => AkitaZkFinalGroup::OneHotK16,
            _ => AkitaZkFinalGroup::OneHotK256,
        };
        let artifacts = AkitaZkScheduleArtifacts::shared_from_default_directory(
            AkitaZkConfig::new(DEFAULT_CUT_LEVEL, 7, 256).expect("zk configuration"),
            CompletionMode::Direct,
        )
        .expect("zk schedules");
        let setup = AkitaZkSetup::from_zk_schedule_artifacts(group, artifacts.clone());
        let verifier_setup = AkitaZkVerifierSetup::from_zk_schedule_artifacts(group, artifacts);
        let clear = AkitaScheduleArtifacts::shared_from_default_directory(AkitaChunkProfile::new(8, 2));
        let t = Instant::now();
        let prep = zk::preprocess_full(&clear, &setup, preprocessing, &config, true, false).expect("preprocessing");
        println!("preprocessing {:?}, trace length {}, RAM {}", t.elapsed(), config.trace_length, config.ram_K);

        let mut io = trace.device.clone();
        let full = prep.program_arc().expect("full program");
        let witness = TraceBackend::new(
            JoltVmWitnessConfig::new(config.trace_length.ilog2() as usize, config.ram_K, config.one_hot_config)
                .include_untrusted_advice(true)
                .include_trusted_advice(false),
            JoltVmWitnessInputs::new(&program, &full, trace),
        );
        let t = Instant::now();
        let proof = zk::prove(witness, &prep, &setup, &config, None, &io, &mut OsRng).expect("prove");
        let bytes = postcard::to_stdvec(&proof).expect("serialize");
        println!("proved in {:?}, proof {} bytes", t.elapsed(), bytes.len());
        if let Ok(out) = std::env::var("PROOF") {
            std::fs::write(out, &bytes).expect("write the proof");
        }

        // The verifier has neither the module nor the salt.
        io.untrusted_advice.clear();
        let t = Instant::now();
        let _ = zk::prepare_verifier(
            &prep.verifier,
            &verifier_setup,
            ProofTranscriptConfig {
                rw_config: config.rw_config,
                one_hot_config: config.one_hot_config,
                trace_polynomial_order: config.trace_polynomial_order,
            },
            config.trace_length,
            config.ram_K,
            (true, false),
        )
        .expect("prepare the verifier");
        println!("verifier prepared in {:?}", t.elapsed());
        let proof = postcard::from_bytes(&bytes).expect("deserialize");
        let verify = |io: &_| zk::verify_akita_zk::<_, _, AkitaZkOpening>(&prep.verifier, &verifier_setup, &proof, io, None);
        let t = Instant::now();
        verify(&io).expect("verify");
        println!("verified in {:?} without the module", t.elapsed());
        let mut other = io.clone();
        other.outputs[0] ^= 1;
        assert!(verify(&other).is_err());
        println!("refused: another output");
        let mut other = io.clone();
        let n = other.inputs.len() - 1;
        other.inputs[n] ^= 1;
        assert!(verify(&other).is_err());
        println!("refused: another position");
    });
}
