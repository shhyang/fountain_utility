# fountain_utility

Data operators, encoding-plan replay, and testing utilities for fountain code
libraries built on `fountain_engine` **2.2**.

RQ / R10 scheme math lives in **`fountain_scheme`** (`rfc::rq` / `rfc::r10`).

## What's new in 2.2

- `PaddedEncoder` / `PaddedDecoder` delegates for engine 2.2 id-centric APIs:
  `encode_into`, `operator_mut`, `alloc_data_id`, `add_coded_resident`,
  `mark_systematic_resident`, and related helpers
- Depends on `fountain_engine` **2.2.0**

## Data Operators

- **`VecDataOperater`**: In-memory `DataOperator` that stores vectors in a `Vec<Vec<u8>>`. Suitable for testing and small-scale encoding/decoding.
- **`IoDataOperator`**: Logs all operations to a configurable `Write` destination. Useful for debugging and tracing.
- The in-memory operator and operation metrics support the batched range and
  N-vector operations introduced by `fountain_engine` 2.1+.

## Encoding Plans

**`EncodingPlan`** captures a systematic encoder's precoding operations so they
can be replayed later on another `DataOperator` without retaining the encoder:

```rust
use fountain_utility::EncodingPlan;

let plan = EncodingPlan::new(source_k, block_k, field_pp, precoding_ops);
plan.replay(&mut operator);
```

This is useful for deferred encoding pipelines that process many same-size
blocks. The plan records the application source count, the internal block size,
the finite-field polynomial, and the precoding operation log.

## Testing Utilities

- **`test_code_scheme_with_data_vectors`**: End-to-end encode/decode test for any `CodeScheme` with actual data verification.
- **`test_code_scheme_multiple`**: Run multiple trials and collect statistics.
- **`DecodeReception`**: Select systematic, loss-in-order,
  repair-loss-in-order, or shuffled packet reception.
- **`test_code_scheme_with_data_vectors_reception`**: Full data verification
  under a selected reception case.
- **`RealSymbolBenchConfig`**: Build matching encode/decode packet lists for
  real-symbol benchmarks and operation replay.
- **`TestStatistics`**: Compute success rates, overhead statistics, and more.

The optional `profile` feature enables the portable benchmark CLI helpers
(`scheme_profile`) and `fountain_operators` backends:

```toml
[dependencies]
fountain_utility = { git = "https://github.com/shhyang/fountain_utility.git", tag = "v2.2.0", features = ["profile"] }
```

## Dependency

Requires **`fountain_engine` 2.2.0** (GitHub tag until crates.io catches up):

```toml
[dependencies]
fountain_utility = { git = "https://github.com/shhyang/fountain_utility.git", tag = "v2.2.0" }
fountain_engine = { git = "https://github.com/shhyang/fountain_engine.git", tag = "v2.2.0" }
```

The optional `profile` feature uses `fountain_operators` **2.2.0**.

## License

MIT License. See [LICENSE-MIT](LICENSE-MIT).

Additional terms for AI / machine-learning training are in [NOTICE](NOTICE).

Copyright (c) 2025, 2026 Shenghao Yang. All rights reserved.
