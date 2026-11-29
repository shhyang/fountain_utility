# fountain_utility

Testing and profiling utilities for fountain libraries on `fountain_engine` **2.3**.

RQ / R10 scheme math and padding wrappers live in **`fountain_scheme`**.
Golden `VecDataOperater` lives in **`fountain_operators`** (re-exported here).

## What's new in 2.3.0

- Padding / `EncodingPlan` removed (use `fountain_scheme`)
- `VecDataOperater` owned by `fountain_operators` (re-exported)
- `IoDataOperator` via `fountain_utility::io_data_operator::IoDataOperator`
- `PaddedRealSymbolSession` in this crate’s real-symbol harness

## Testing Utilities

- `test_code_scheme_*`, `DecodeReception`, `RealSymbolBenchConfig`, `TestStatistics`
- Optional `profile` feature enables SIMD operators for benches

## Dependency

```toml
[dependencies]
fountain_utility = "2.3.0"
fountain_engine = "2.3.0"
fountain_scheme = "2.3.0"
fountain_operators = "2.3.0"
```

## License

MIT License. See [LICENSE-MIT](LICENSE-MIT) and [NOTICE](NOTICE).
