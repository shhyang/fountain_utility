// Copyright (c) 2025 Shenghao Yang. All rights reserved.
// Licensed under the MIT License. See LICENSE-MIT for details.

//! Reusable deferred-operations plan for encoding same-size source blocks.
//!
//! An [`EncodingPlan`] is produced from a systematic encoder's precoding
//! operation log. It is scheme-free: callers provide source symbols to a fresh
//! [`DataOperator`], configure the same finite field, and replay the plan.

use crate::replay_operations;
use fountain_engine::traits::DataOperator;
use fountain_engine::types::Operation;

/// Recorded operations needed to derive the encoder's intermediate symbols.
#[derive(Clone, Debug)]
pub struct EncodingPlan {
    source_k: usize,
    block_k: usize,
    field_pp: u16,
    precoding_ops: Vec<Operation>,
}

impl EncodingPlan {
    /// Creates a plan for `source_k` payload symbols in an internal `block_k` code.
    #[must_use]
    pub fn new(
        source_k: usize,
        block_k: usize,
        field_pp: u16,
        precoding_ops: Vec<Operation>,
    ) -> Self {
        assert!(
            source_k <= block_k,
            "source_k ({source_k}) must be <= block_k ({block_k})"
        );
        Self {
            source_k,
            block_k,
            field_pp,
            precoding_ops,
        }
    }

    /// Application source-symbol count.
    #[must_use]
    pub fn source_k(&self) -> usize {
        self.source_k
    }

    /// Internal block-symbol count (RaptorQ K′).
    #[must_use]
    pub fn block_k(&self) -> usize {
        self.block_k
    }

    /// Number of implicit zero-padding symbols.
    #[must_use]
    pub fn num_padding(&self) -> usize {
        self.block_k.saturating_sub(self.source_k)
    }

    /// Primitive polynomial used by the encoder's finite-field operations.
    #[must_use]
    pub fn field_pp(&self) -> u16 {
        self.field_pp
    }

    /// Recorded systematic-precoding operations.
    #[must_use]
    pub fn ops(&self) -> &[Operation] {
        &self.precoding_ops
    }

    /// Replays the plan onto an operator with source symbols installed at IDs `0..source_k`.
    pub fn replay(&self, operator: &mut dyn DataOperator) {
        operator.config_finite_field(self.field_pp);
        replay_operations(operator, &self.precoding_ops);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::VecDataOperater;

    #[test]
    fn replay_reconstructs_simple_vectors() {
        let plan = EncodingPlan::new(
            1,
            1,
            0x11D,
            vec![
                Operation::EnsureZeroOne { id: 1 },
                Operation::CopyTo {
                    src_id: 0,
                    target_id: 1,
                },
                Operation::EnsureZeroOne { id: 2 },
                Operation::AddOneToVector {
                    src_id: 0,
                    target_id: 2,
                },
            ],
        );

        let mut operator = VecDataOperater::new(3);
        operator.insert_vector(&[1, 2, 3], 0);
        plan.replay(&mut operator);

        assert_eq!(operator.get_vector(1), [1, 2, 3]);
        assert_eq!(operator.get_vector(2), [1, 2, 3]);
    }
}
