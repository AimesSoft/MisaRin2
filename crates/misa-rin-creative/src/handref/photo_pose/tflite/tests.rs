use super::*;

#[test]
fn f16_decode_exact_cases() {
    assert_eq!(f16_to_f32(0x0000), 0.0);
    assert_eq!(f16_to_f32(0x3c00), 1.0);
    assert_eq!(f16_to_f32(0xbc00), -1.0);
    assert_eq!(f16_to_f32(0x4000), 2.0);
    assert_eq!(f16_to_f32(0x3800), 0.5);
    assert!((f16_to_f32(0x0001) - 5.960_464_5e-8).abs() < 1e-12);
    assert!(f16_to_f32(0x7c00).is_infinite());
}

#[test]
fn sparse_csr_expansion_standard_and_permuted_traversal() {
    // 1. Standard BlazePose-like [2, 1, 1, 4] with [DENSE, DENSE, DENSE, SPARSE_CSR]
    let sp_standard = SparsityParams {
        traversal_order: vec![0, 1, 2, 3],
        block_map: vec![],
        dim_metadata: vec![
            SparseDimMeta {
                format: SparseDimFormat::Dense,
                dense_size: 2,
                array_segments: vec![],
                array_indices: vec![],
            },
            SparseDimMeta {
                format: SparseDimFormat::Dense,
                dense_size: 1,
                array_segments: vec![],
                array_indices: vec![],
            },
            SparseDimMeta {
                format: SparseDimFormat::Dense,
                dense_size: 1,
                array_segments: vec![],
                array_indices: vec![],
            },
            SparseDimMeta {
                format: SparseDimFormat::SparseCsr,
                dense_size: 0,
                array_segments: vec![0, 2, 3],
                array_indices: vec![1, 3, 2],
            },
        ],
    };
    let dense = expand_sparse_values(&[10.0f32, 20.0, 30.0], &[2, 1, 1, 4], &sp_standard, 0.0)
        .expect("expand standard CSR");
    assert_eq!(dense, vec![0.0, 10.0, 0.0, 20.0, 0.0, 0.0, 30.0, 0.0]);

    // 2. Permuted traversal_order = [1, 0] (column-major CSR over 2x3 matrix):
    // Matrix:
    // [ 5.0, 0.0, 9.0 ]
    // [ 0.0, 7.0, 8.0 ]
    // Column 0 -> row 0 (5.0); Column 1 -> row 1 (7.0); Column 2 -> rows 0, 1 (9.0, 8.0).
    let sp_permuted = SparsityParams {
        traversal_order: vec![1, 0],
        block_map: vec![],
        dim_metadata: vec![
            SparseDimMeta {
                format: SparseDimFormat::Dense,
                dense_size: 3,
                array_segments: vec![],
                array_indices: vec![],
            },
            SparseDimMeta {
                format: SparseDimFormat::SparseCsr,
                dense_size: 0,
                array_segments: vec![0, 1, 2, 4],
                array_indices: vec![0, 1, 0, 1],
            },
        ],
    };
    let dense_perm = expand_sparse_values(&[5.0f32, 7.0, 9.0, 8.0], &[2, 3], &sp_permuted, 0.0)
        .expect("expand permuted CSR");
    assert_eq!(dense_perm, vec![5.0, 0.0, 9.0, 0.0, 7.0, 8.0]);
}

#[test]
fn depth_to_space_nhwc_exact_layout() {
    // Input: [1, 1, 2, 8], block_size = 2 -> Output: [1, 2, 4, 2]
    // Pixel (0, 0) channels: [0,1 (by=0,bx=0), 2,3 (by=0,bx=1), 4,5 (by=1,bx=0), 6,7 (by=1,bx=1)]
    // Pixel (0, 1) channels: [10,11, 12,13, 14,15, 16,17]
    let inp = vec![
        0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, // (y=0, x=0)
        10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0, 17.0, // (y=0, x=1)
    ];
    let out = exec_depth_to_space(&inp, &[1, 1, 2, 8], &[1, 2, 4, 2], 2)
        .expect("exec_depth_to_space");
    assert_eq!(
        out,
        vec![
            // oy = 0: (x=0,bx=0), (x=0,bx=1), (x=1,bx=0), (x=1,bx=1)
            0.0, 1.0, 2.0, 3.0, 10.0, 11.0, 12.0, 13.0,
            // oy = 1: (x=0,bx=0), (x=0,bx=1), (x=1,bx=0), (x=1,bx=1)
            4.0, 5.0, 6.0, 7.0, 14.0, 15.0, 16.0, 17.0,
        ]
    );
}

#[test]
fn densify_folding_and_run_selected_outputs_pruning() {
    // Build an in-memory TfliteModel with two branches from input tensor 0 ([1, 2]):
    //   const tensor 1 ([1, 2]) -> DENSIFY -> tensor 2 -> DEQUANTIZE -> tensor 3
    //   Branch A (output slot 0, tensor 4): ADD(tensor 0, tensor 3)
    //   Branch B (output slot 1, tensor 5): invalid/poisoned RESHAPE(tensor 0 -> wrong shape [1, 99])
    // Verify:
    // 1. Two-stage constant chain (DENSIFY -> DEQUANTIZE) folds into tensor 3.
    // 2. Runtime Densify executes cleanly on dynamic tensor input.
    // 3. `run_selected_outputs(&[input], &[0])` skips Branch B completely (so it does NOT hit the bad Reshape),
    //    whereas `run(&[input])` executes Branch B and returns an error.
    let mut tensors = vec![
        TensorInfo {
            name: "in".to_string(),
            shape: vec![1, 2],
            tensor_type: TensorType::Float32,
            const_f32: None,
            const_i32: None,
        },
        TensorInfo {
            name: "w_sparse_f16".to_string(),
            shape: vec![1, 2],
            tensor_type: TensorType::Float16,
            const_f32: Some(vec![3.5, -1.5]),
            const_i32: None,
        },
        TensorInfo {
            name: "w_densified".to_string(),
            shape: vec![1, 2],
            tensor_type: TensorType::Float16,
            const_f32: None,
            const_i32: None,
        },
        TensorInfo {
            name: "w_dequant".to_string(),
            shape: vec![1, 2],
            tensor_type: TensorType::Float32,
            const_f32: None,
            const_i32: None,
        },
        TensorInfo {
            name: "dyn_densified".to_string(),
            shape: vec![1, 2],
            tensor_type: TensorType::Float32,
            const_f32: None,
            const_i32: None,
        },
        TensorInfo {
            name: "out_keep".to_string(),
            shape: vec![1, 2],
            tensor_type: TensorType::Float32,
            const_f32: None,
            const_i32: None,
        },
        TensorInfo {
            name: "out_pruned_bad".to_string(),
            shape: vec![1, 99],
            tensor_type: TensorType::Float32,
            const_f32: None,
            const_i32: None,
        },
    ];

    // Simulate the load-time constant folding loop on DENSIFY -> DEQUANTIZE
    let raw_ops = vec![
        OpNode {
            kind: OpKind::Densify,
            inputs: vec![1],
            outputs: vec![2],
        },
        OpNode {
            kind: OpKind::Dequantize,
            inputs: vec![2],
            outputs: vec![3],
        },
        OpNode {
            kind: OpKind::Densify,
            inputs: vec![0],
            outputs: vec![4],
        },
        OpNode {
            kind: OpKind::Add {
                activation: Activation::None,
            },
            inputs: vec![4, 3],
            outputs: vec![5],
        },
        OpNode {
            kind: OpKind::Reshape,
            inputs: vec![0],
            outputs: vec![6],
        },
    ];

    let mut folded = vec![false; raw_ops.len()];
    loop {
        let mut changed = false;
        for (oi, op) in raw_ops.iter().enumerate() {
            if folded[oi] {
                continue;
            }
            if matches!(op.kind, OpKind::Densify | OpKind::Dequantize) {
                let iu = op.inputs[0] as usize;
                let ou = op.outputs[0] as usize;
                if let Some(decoded) = tensors[iu].const_f32.clone() {
                    tensors[ou].const_f32 = Some(decoded);
                    folded[oi] = true;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    assert_eq!(folded, vec![true, true, false, false, false]);
    assert_eq!(tensors[3].const_f32.as_deref(), Some(&[3.5, -1.5][..]));

    let ops: Vec<OpNode> = raw_ops
        .into_iter()
        .enumerate()
        .filter_map(|(oi, op)| (!folded[oi]).then_some(op))
        .collect();

    let model = TfliteModel {
        tensors,
        input_indices: vec![0],
        output_indices: vec![5, 6],
        ops,
    };

    // Pruned execution on slot 0 succeeds and skips the poisoned slot 1 branch!
    let selected = model
        .run_selected_outputs(&[&[2.0f32, 4.0]], &[0])
        .expect("run_selected_outputs slot 0");
    assert_eq!(selected, vec![vec![5.5, 2.5]]);

    // Full execution runs slot 1 and triggers the expected RESHAPE mismatch.
    assert!(model.run(&[&[2.0f32, 4.0]]).is_err());
}
