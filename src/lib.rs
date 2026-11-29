// Copyright (c) 2025 Shenghao Yang. All rights reserved.
// Licensed under the MIT License. See LICENSE-MIT for details.

//! Fountain Utility Library
//!
//! Glue and harness helpers on top of `fountain_engine` / `fountain_scheme`:
//! scheme testing, reception harnesses, real-symbol benches, and profile runners.
//!
//! **2.3:** Padding codecs and [`EncodingPlan`] live in `fountain_scheme`.
//! The golden [`VecDataOperater`] lives in `fountain_operators` and is re-exported here.
//! Prefer `fountain_utility::io_data_operator::IoDataOperator` (module path).

#![allow(clippy::needless_range_loop)]

pub mod code_testing;
pub mod decode_reception;
pub mod io_data_operator;
pub mod operation_counter;
pub mod real_symbol_benchmark;
#[cfg(feature = "profile")]
pub mod scheme_profile;
pub mod testing_statistics;

pub use code_testing::*;
pub use decode_reception::*;
pub use operation_counter::*;
pub use real_symbol_benchmark::*;
#[cfg(feature = "profile")]
pub use scheme_profile::*;
pub use testing_statistics::*;
/// Golden reference operator (owned by `fountain_operators`).
pub use fountain_operators::VecDataOperater;
