//! CLI-driven benchmark harness for fountain codecs.
//!
//! Replaces hardcoded constants in per-crate performance examples with
//! command-line arguments.  Designed to be called from a thin wrapper
//! example in each scheme crate:
//!
//! ```text
//! # Run all default K values with engine-only benchmark
//! cargo run -p raptor_q --example scheme_benchmark --release
//!
//! # Specific K values with real-data test at two packet sizes
//! cargo run -p raptor_q --example scheme_benchmark --release \
//!   -- -s 128 -s 1500 --real-k 5008 10 101 511 1002 2005 5008
//!
//! # Operator-specific, custom output
//! cargo run -p raptor_q --example scheme_benchmark --release \
//!   -- --operator slab --operator simd --output results/ -s 128 5008
//! ```

use std::fmt;
use std::path::PathBuf;
use std::time::SystemTime;

use fountain_engine::CodeScheme;
use fountain_operators::{SimdDataOperator, SlabDataOperator};

use crate::code_testing::{
    TestResult, save_test_results, test_code_scheme_multiple_with_reception,
    test_code_scheme_with_data_vectors_reception,
};
use crate::decode_reception::{DEFAULT_ERASURE_FRACTION, DecodeReception, num_coded_for_reception};
use crate::real_symbol_benchmark::{
    OperatorFactory, RealSymbolBenchConfig, RealSymbolSession, benchmark_deferred,
    benchmark_on_the_fly, make_test_messages, print_real_symbol_benchmark_table,
};
use crate::{TestStatistics, VecDataOperater};

// ---------------------------------------------------------------------------
// CLI args
// ---------------------------------------------------------------------------

/// Parsed command-line arguments for the generic benchmark.
#[derive(Debug, Clone)]
pub struct BenchmarkArgs {
    /// K values to test.  Empty means "use default K list for the scheme".
    pub ks: Vec<usize>,
    /// Overhead ratio numerator (overhead = ks * num / den - ks).
    pub overhead_num: usize,
    /// Overhead ratio denominator.
    pub overhead_den: usize,
    /// Number of engine-only benchmark runs per K.
    pub engine_only_runs: usize,
    /// Packet size (bytes) for the engine-only benchmark.
    pub engine_only_symbol_size: usize,

    /// Packet sizes for the real-data benchmark (empty = skip real-data).
    pub real_symbol_sizes: Vec<usize>,
    /// K value for the real-data benchmark.
    pub real_k: usize,
    /// Number of real-data benchmark runs.
    pub real_runs: usize,
    /// Operators to test in the real-data benchmark (empty = slab + simd).
    pub operators: Vec<BenchOperator>,

    /// Decode reception cases to evaluate (default: shuffle only).
    pub decode_cases: Vec<DecodeReception>,
    /// Erasure fraction for [`DecodeReception::LossInOrder`] (default 0.1).
    pub erasure_fraction: f64,

    /// Output directory for JSONL results.
    pub output_dir: PathBuf,
    /// Optional run tag for output filenames.
    pub tag: Option<String>,
}

/// Operator variant for the benchmark CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BenchOperator {
    Vec,
    Slab,
    Simd,
}

impl BenchOperator {
    pub fn label(self) -> &'static str {
        match self {
            Self::Vec => "VecDataOperater",
            Self::Slab => "SlabDataOperator",
            Self::Simd => "SimdDataOperator",
        }
    }

    pub fn factory(self) -> OperatorFactory {
        match self {
            Self::Vec => |sz| Box::new(VecDataOperater::new(sz)),
            Self::Slab => |sz| Box::new(SlabDataOperator::new(sz)),
            Self::Simd => |sz| Box::new(SimdDataOperator::new(sz)),
        }
    }
}

fn parse_operator_name(s: &str) -> BenchOperator {
    match s.to_lowercase().as_str() {
        "vec" | "vecdataoperater" => BenchOperator::Vec,
        "slab" | "slabdataoperator" => BenchOperator::Slab,
        "simd" | "simddataoperator" => BenchOperator::Simd,
        _ => {
            eprintln!("warning: unknown operator '{s}', using Vec");
            BenchOperator::Vec
        }
    }
}

impl fmt::Display for BenchOperator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

// ---------------------------------------------------------------------------
// Defaults
// ---------------------------------------------------------------------------

const DEFAULT_ENGINE_ONLY_RUNS: usize = 50;
const DEFAULT_ENGINE_ONLY_SYMBOL_SIZE: usize = 4;
const DEFAULT_REAL_RUNS: usize = 5;
const DEFAULT_OVERHEAD_NUM: usize = 3;
const DEFAULT_OVERHEAD_DEN: usize = 2;

// ---------------------------------------------------------------------------
// CLI parser
// ---------------------------------------------------------------------------

/// Parse CLI args for the generic benchmark.
///
/// Supports:
/// - Positional `K` values (trailing integers)
/// - `--runs N`, `--engine-only-size N` (alias: `--abstract-size`)
/// - `--overhead NUM/DEN`
/// - `-s N` / `--symbol-size N` (repeatable; packet size in bytes)
/// - `--real-k N`, `--real-runs N`
/// - `--operator NAME` (repeatable: vec/slab/simd)
/// - `--decode-case CASE` (repeatable: systematic / loss-in-order / repair-loss-in-order / shuffle;
///   `--decode-case all` expands to all three)
/// - `--erasure-fraction F` (for loss-in-order; default 0.1)
/// - `--output DIR`, `--tag TAG`
/// - `--all-k` (delegated to caller — sets ks to empty + caller fills default)
pub fn parse_benchmark_args() -> BenchmarkArgs {
    let mut ks = Vec::new();
    let mut overhead_num = DEFAULT_OVERHEAD_NUM;
    let mut overhead_den = DEFAULT_OVERHEAD_DEN;
    let mut engine_only_runs = DEFAULT_ENGINE_ONLY_RUNS;
    let mut engine_only_symbol_size = DEFAULT_ENGINE_ONLY_SYMBOL_SIZE;
    let mut real_symbol_sizes = Vec::new();
    let mut real_k = 5008;
    let mut real_runs = DEFAULT_REAL_RUNS;
    let mut operators = Vec::new();
    let mut decode_cases = Vec::new();
    let mut erasure_fraction = DEFAULT_ERASURE_FRACTION;
    let mut output_dir = PathBuf::from("results");
    let mut tag = None;
    let mut all_k = false;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--runs" => {
                if let Some(v) = args.next().and_then(|s| s.parse().ok()) {
                    engine_only_runs = v;
                }
            }
            "--engine-only-size" | "--abstract-size" => {
                if arg == "--abstract-size" {
                    eprintln!("warning: --abstract-size is deprecated; use --engine-only-size");
                }
                if let Some(v) = args.next().and_then(|s| s.parse().ok()) {
                    engine_only_symbol_size = v;
                }
            }
            "--overhead" => {
                if let Some(v) = args.next()
                    && let Some((n, d)) = v.split_once('/')
                {
                    overhead_num = n.parse().unwrap_or(DEFAULT_OVERHEAD_NUM);
                    overhead_den = d.parse().unwrap_or(DEFAULT_OVERHEAD_DEN);
                }
            }
            "--symbol-size" | "-s" => {
                if let Some(v) = args.next().and_then(|s| s.parse().ok()) {
                    real_symbol_sizes.push(v);
                }
            }
            "--real-k" => {
                if let Some(v) = args.next().and_then(|s| s.parse().ok()) {
                    real_k = v;
                }
            }
            "--real-runs" => {
                if let Some(v) = args.next().and_then(|s| s.parse().ok()) {
                    real_runs = v;
                }
            }
            "--operator" => {
                if let Some(name) = args.next() {
                    operators.push(parse_operator_name(&name));
                }
            }
            "--decode-case" => {
                if let Some(name) = args.next() {
                    push_decode_cases(&mut decode_cases, &name);
                }
            }
            "--erasure-fraction" => {
                if let Some(v) = args.next().and_then(|s| s.parse().ok()) {
                    erasure_fraction = v;
                }
            }
            "--output" => {
                if let Some(dir) = args.next() {
                    output_dir = PathBuf::from(dir);
                }
            }
            "--tag" => {
                if let Some(t) = args.next() {
                    tag = Some(t);
                }
            }
            "--all-k" => all_k = true,
            other => {
                // positional: K values
                if let Ok(k) = other.parse::<usize>() {
                    ks.push(k);
                } else {
                    eprintln!("warning: ignoring unknown argument '{other}'");
                }
            }
        }
    }

    if all_k {
        ks.clear(); // caller fills defaults
    }

    if operators.is_empty() {
        operators = vec![BenchOperator::Slab, BenchOperator::Simd];
    }

    if decode_cases.is_empty() {
        // Preserve historical engine-only default (shuffle the coded pool).
        decode_cases = vec![DecodeReception::Shuffle];
    }

    BenchmarkArgs {
        ks,
        overhead_num,
        overhead_den,
        engine_only_runs,
        engine_only_symbol_size,
        real_symbol_sizes,
        real_k,
        real_runs,
        operators,
        decode_cases,
        erasure_fraction,
        output_dir,
        tag,
    }
}

fn push_decode_cases(out: &mut Vec<DecodeReception>, raw: &str) {
    let lower = raw.trim().to_ascii_lowercase();
    if lower == "all" {
        for case in DecodeReception::all() {
            if !out.contains(&case) {
                out.push(case);
            }
        }
        return;
    }
    for part in lower.split(|c: char| c == ',' || c.is_whitespace()) {
        if part.is_empty() {
            continue;
        }
        match DecodeReception::parse(part) {
            Some(case) if !out.contains(&case) => out.push(case),
            Some(_) => {}
            None => eprintln!(
                "warning: unknown decode case '{part}' (use systematic|loss-in-order|repair-loss-in-order|shuffle|all)"
            ),
        }
    }
}

// ---------------------------------------------------------------------------
/// Aggregated statistics for one K value.
#[derive(Debug, Clone)]
pub struct EngineOnlyStats {
    pub k: usize,
    pub num_coded: usize,
    pub success_rate: f64,
    pub overhead_mean: f64,
    pub avg_precoding_us: f64,
    pub avg_encoding_us: f64,
    pub avg_decoding_us: f64,
    pub enc_ops: f64,
    pub dec_ops: f64,
}

/// Run the engine-only benchmark for a list of K values.
///
/// Returns a list of stats and all raw TestResults (appended).
pub fn run_engine_only_benchmark<C: CodeScheme + Clone>(
    code_new: &dyn Fn(usize) -> C,
    ks: &[usize],
    args: &BenchmarkArgs,
) -> (Vec<EngineOnlyStats>, Vec<TestResult>) {
    let num_coded_for_k = |k: usize| k * args.overhead_num / args.overhead_den;
    let mut all_results = Vec::new();
    let mut stats = Vec::new();

    let header = format!(
        "{:<14} {:<8} {:<8} {:<12} {:<12} {:<12} {:<12} {:<12} {:<10} {:<10}",
        "Case",
        "K",
        "Coded",
        "Success%",
        "Overhead",
        "Prec(us)",
        "Enc(us)",
        "Dec(us)",
        "Enc+add",
        "Dec+add"
    );
    println!("\n{header}");
    println!("{}", "-".repeat(124));

    for &case in &args.decode_cases {
        for &k in ks {
            let num_coded =
                num_coded_for_reception(k, num_coded_for_k(k), case, args.erasure_fraction);
            let code = code_new(k);

            let verify_ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let result = test_code_scheme_with_data_vectors_reception(
                    &code,
                    k,
                    args.engine_only_symbol_size,
                    num_coded,
                    case,
                    args.erasure_fraction,
                );
                if result.num_mismatches == 0 {
                    Ok(())
                } else {
                    Err(format!("{} mismatches", result.num_mismatches))
                }
            }));
            match verify_ok {
                Ok(Ok(())) => {}
                Ok(Err(msg)) => {
                    println!(
                        "{:<14} {:<8} {:<8} {:<12} {:<12} {:<12} {:<12} {:<12} {:<10} {:<10}",
                        case, k, num_coded, "VERIFY_FAIL", "N/A", "N/A", "N/A", "N/A", "N/A", "N/A"
                    );
                    eprintln!("  case={case} k={k}: {msg}");
                    continue;
                }
                Err(_) => {
                    println!(
                        "{:<14} {:<8} {:<8} {:<12} {:<12} {:<12} {:<12} {:<12} {:<10} {:<10}",
                        case,
                        k,
                        num_coded,
                        "VERIFY_PANIC",
                        "N/A",
                        "N/A",
                        "N/A",
                        "N/A",
                        "N/A",
                        "N/A"
                    );
                    continue;
                }
            }

            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                test_code_scheme_multiple_with_reception(
                    args.engine_only_runs,
                    &code,
                    k,
                    num_coded,
                    case,
                    args.erasure_fraction,
                )
            }));
            match result {
                Ok(results) => {
                    let (_, _, success_rate) = TestStatistics::success_rate(&results);
                    let overhead_stats = TestStatistics::overhead_stats(k, &results);
                    let (prec_avg, enc_avg, dec_avg) =
                        TestStatistics::avg_computation_costs(k, &results);
                    let time_stats = TestStatistics::avg_time_costs(&results);

                    let s = EngineOnlyStats {
                        k,
                        num_coded,
                        success_rate: success_rate * 100.0,
                        overhead_mean: overhead_stats.mean,
                        avg_precoding_us: time_stats.precoding * 1000.0,
                        avg_encoding_us: time_stats.encoding * 1000.0,
                        avg_decoding_us: time_stats.decoding * 1000.0,
                        enc_ops: enc_avg.vector_add + prec_avg.vector_add,
                        dec_ops: dec_avg.vector_add,
                    };

                    println!(
                        "{:<14} {:<8} {:<8} {:<12.1} {:<12.4} {:<12.4} {:<12.4} {:<12.4} {:<10.2} {:<10.2}",
                        case,
                        s.k,
                        s.num_coded,
                        s.success_rate,
                        s.overhead_mean,
                        s.avg_precoding_us,
                        s.avg_encoding_us,
                        s.avg_decoding_us,
                        s.enc_ops,
                        s.dec_ops
                    );
                    stats.push(s);
                    all_results.extend(results);
                }
                Err(_) => {
                    println!(
                        "{:<14} {:<8} {:<8} {:<12} {:<12} {:<12} {:<12} {:<12} {:<10} {:<10}",
                        case, k, num_coded, "FAILED", "N/A", "N/A", "N/A", "N/A", "N/A", "N/A"
                    );
                }
            }
        }
    }

    (stats, all_results)
}

// ---------------------------------------------------------------------------
// Real-data benchmark
// ---------------------------------------------------------------------------

/// Run the real-data (on-the-fly + deferred) benchmark.
pub fn run_real_symbol_benchmark<C, S>(code: &C, session: &S, args: &BenchmarkArgs)
where
    C: CodeScheme + Clone,
    S: RealSymbolSession<C>,
{
    if args.real_symbol_sizes.is_empty() {
        return;
    }

    let source_k = args.real_k;
    let base_num_coded = source_k * args.overhead_num / args.overhead_den;
    let operator_specs: Vec<(&str, OperatorFactory)> = args
        .operators
        .iter()
        .map(|op| (op.label(), op.factory()))
        .collect();

    for &case in &args.decode_cases {
        let num_coded =
            num_coded_for_reception(source_k, base_num_coded, case, args.erasure_fraction);
        let label = format!(
            "Real-data benchmark (K={source_k}, case={case}, padded codec, overhead={}/{}, erasure={})",
            args.overhead_num, args.overhead_den, args.erasure_fraction
        );

        let bench_on_the_fly = |symbol_size: usize, factory: OperatorFactory| {
            let config = RealSymbolBenchConfig::from_scheme_reception(
                code,
                source_k,
                symbol_size,
                num_coded,
                case,
                args.erasure_fraction,
            );
            let messages = make_test_messages(source_k, symbol_size);
            benchmark_on_the_fly(code, session, &config, &messages, factory)
        };

        let bench_deferred = |symbol_size: usize, factory: OperatorFactory| {
            let config = RealSymbolBenchConfig::from_scheme_reception(
                code,
                source_k,
                symbol_size,
                num_coded,
                case,
                args.erasure_fraction,
            );
            let messages = make_test_messages(source_k, symbol_size);
            benchmark_deferred(code, session, &config, &messages, factory)
        };

        print_real_symbol_benchmark_table(
            &label,
            args.real_runs,
            &args.real_symbol_sizes,
            &operator_specs,
            &bench_on_the_fly,
            &bench_deferred,
        );
    }
}

// ---------------------------------------------------------------------------
// Full benchmark (engine-only + real)
// ---------------------------------------------------------------------------

/// Run the full benchmark: engine-only, then real-data if requested.
///
/// Saves JSONL results to `args.output_dir`.  Returns the list of K values
/// that were actually tested.
pub fn run_full_benchmark<C, S>(
    code_new: &dyn Fn(usize) -> C,
    session: &S,
    args: &BenchmarkArgs,
    default_ks: &[usize],
) where
    C: CodeScheme + Clone,
    S: RealSymbolSession<C>,
{
    // Determine K values
    let ks = if args.ks.is_empty() {
        default_ks.to_vec()
    } else {
        args.ks.clone()
    };

    let tag = args.tag.clone().unwrap_or_else(|| {
        format!(
            "bench_{}",
            SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs()
        )
    });

    std::fs::create_dir_all(&args.output_dir).ok();

    // --- Engine-only ---
    println!("\n=== Engine-only benchmark ===");
    println!(
        "Runs per K: {}, overhead: {}/{}, decode cases: {}, erasure: {}",
        args.engine_only_runs,
        args.overhead_num,
        args.overhead_den,
        args.decode_cases
            .iter()
            .map(|c| c.as_str())
            .collect::<Vec<_>>()
            .join(","),
        args.erasure_fraction
    );
    let (_, all_results) = run_engine_only_benchmark(code_new, &ks, args);

    // Save engine-only results
    if !all_results.is_empty() {
        let path = args.output_dir.join(format!("{tag}.jsonl"));
        save_test_results(&all_results, path.to_str().unwrap()).expect("save JSONL results");
        println!("\nResults: {}", path.display());
    }

    // --- Real-data ---
    if !args.real_symbol_sizes.is_empty() {
        println!("\n=== Real-data benchmark ===");
        let code = code_new(args.real_k);
        run_real_symbol_benchmark(&code, session, args);
    }
}
