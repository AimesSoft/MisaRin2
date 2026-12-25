//! Pure-Rust, zero-C++ TFLite FlatBuffer (`TFL3`) parser and F32 inference engine.
//!
//! Designed for MediaPipe `hand_detector.tflite`, `hand_landmarks_detector.tflite`,
//! `pose_detector.tflite`, and `pose_landmarks_detector.tflite` across all targets
//! (desktop, mobile, and WebAssembly).
//!
//! - Pre-decodes all constant `FLOAT16` / `FLOAT32` / `INT32` weights (including
//!   multi-dimensional `SparsityParameters` CSR sparse tensors) and folds constant
//!   `DENSIFY` / `DEQUANTIZE` chains into `f32` once at model load time.
//! - Supports demand-driven subgraph pruning via [`TfliteModel::run_selected_outputs`].
//! - Uses `rayon` row-parallelism on non-WASM targets for `CONV_2D` and `DEPTHWISE_CONV_2D`.

#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

/// Supported TFLite tensor data types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TensorType {
    Float32,
    Float16,
    Int32,
    Uint8,
    Int64,
    Bool,
    Int16,
    Int8,
    Other(i8),
}

impl TensorType {
    fn from_code(code: i8) -> Self {
        match code {
            0 => Self::Float32,
            1 => Self::Float16,
            2 => Self::Int32,
            3 => Self::Uint8,
            4 => Self::Int64,
            6 => Self::Bool,
            7 => Self::Int16,
            9 => Self::Int8,
            other => Self::Other(other),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Padding {
    Same,
    Valid,
}

impl Padding {
    fn from_code(code: i8) -> Self {
        if code == 1 { Self::Valid } else { Self::Same }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Activation {
    None,
    Relu,
    ReluN1To1,
    Relu6,
    Tanh,
}

impl Activation {
    fn from_code(code: i8) -> Self {
        match code {
            1 => Self::Relu,
            2 => Self::ReluN1To1,
            3 => Self::Relu6,
            4 => Self::Tanh,
            _ => Self::None,
        }
    }

    #[inline(always)]
    fn apply(self, x: f32) -> f32 {
        match self {
            Self::None => x,
            Self::Relu => x.max(0.0),
            Self::ReluN1To1 => x.clamp(-1.0, 1.0),
            Self::Relu6 => x.clamp(0.0, 6.0),
            Self::Tanh => x.tanh(),
        }
    }
}

/// Parsed tensor metadata (constant tensors hold pre-decoded data).
#[derive(Debug, Clone)]
pub struct TensorInfo {
    pub name: String,
    pub shape: Vec<usize>,
    pub tensor_type: TensorType,
    pub const_f32: Option<Vec<f32>>,
    pub const_i32: Option<Vec<i32>>,
}

impl TensorInfo {
    pub fn num_elements(&self) -> usize {
        self.shape.iter().copied().product::<usize>().max(1)
    }
}

#[derive(Debug, Clone)]
enum OpKind {
    Conv2D {
        padding: Padding,
        stride_w: usize,
        stride_h: usize,
        dilation_w: usize,
        dilation_h: usize,
        activation: Activation,
    },
    DepthwiseConv2D {
        padding: Padding,
        stride_w: usize,
        stride_h: usize,
        depth_multiplier: usize,
        dilation_w: usize,
        dilation_h: usize,
        activation: Activation,
    },
    MaxPool2D {
        padding: Padding,
        stride_w: usize,
        stride_h: usize,
        filter_w: usize,
        filter_h: usize,
        activation: Activation,
    },
    Add {
        activation: Activation,
    },
    Prelu,
    Pad,
    ResizeBilinear {
        align_corners: bool,
        half_pixel_centers: bool,
    },
    Reshape,
    Concatenation {
        axis: i32,
        activation: Activation,
    },
    Mean,
    FullyConnected {
        activation: Activation,
    },
    DepthToSpace {
        block_size: usize,
    },
    Logistic,
    Dequantize,
    Densify,
}

#[derive(Debug, Clone)]
struct OpNode {
    kind: OpKind,
    inputs: Vec<i32>,
    outputs: Vec<i32>,
}

/// Immutable, `Send + Sync` parsed TFLite model ready for concurrent inference.
#[derive(Debug, Clone)]
pub struct TfliteModel {
    tensors: Vec<TensorInfo>,
    input_indices: Vec<usize>,
    output_indices: Vec<usize>,
    ops: Vec<OpNode>,
}

impl TfliteModel {
    /// Parse a TFLite FlatBuffer (`TFL3`) and pre-decode all constant F16/F32/I32 weights.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 16 {
            return Err("TFLite buffer too small".to_string());
        }
        if &bytes[4..8] != b"TFL3" {
            return Err(format!(
                "Invalid TFLite magic bytes (expected 'TFL3', got {:?})",
                &bytes[4..8]
            ));
        }

        let fb = FbReader::new(bytes);
        let root = fb.u32(0)? as usize;

        // 1. Parse operator_codes (field 1)
        let (oc_base, oc_len) = fb.vec_field(root, 1)?;
        let mut opcodes = Vec::with_capacity(oc_len);
        for i in 0..oc_len {
            let t = fb.vec_table_at(oc_base, i)?;
            let dep_code = fb.i8_field(t, 0)?.unwrap_or(0) as u8 as i32;
            let builtin_code = fb.i32_field(t, 3)?.unwrap_or(0);
            let code = if builtin_code != 0 {
                builtin_code
            } else {
                dep_code
            };
            opcodes.push(code);
        }

        // 2. Parse raw buffer byte ranges (field 4)
        let (buf_base, buf_len) = fb.vec_field(root, 4)?;
        let mut buffer_slices: Vec<&[u8]> = Vec::with_capacity(buf_len);
        for i in 0..buf_len {
            let t = fb.vec_table_at(buf_base, i)?;
            let slice = fb.bytes_field(t, 0)?;
            buffer_slices.push(slice);
        }

        // 3. Parse subgraph 0 (field 2)
        let (sg_base, sg_len) = fb.vec_field(root, 2)?;
        if sg_len == 0 {
            return Err("TFLite model contains no subgraphs".to_string());
        }
        let sg = fb.vec_table_at(sg_base, 0)?;

        // SubGraph tensors (field 0)
        let (t_base, t_len) = fb.vec_field(sg, 0)?;
        let mut tensors = Vec::with_capacity(t_len);
        for i in 0..t_len {
            let t = fb.vec_table_at(t_base, i)?;
            let (sh_base, sh_len) = fb.vec_field(t, 0)?;
            let mut shape = Vec::with_capacity(sh_len);
            for k in 0..sh_len {
                let d = fb.i32(sh_base + k * 4)?;
                if d < 0 {
                    return Err(format!("Unsupported dynamic tensor dim {d} in tensor {i}"));
                }
                shape.push(d as usize);
            }
            let ttype = TensorType::from_code(fb.i8_field(t, 1)?.unwrap_or(0));
            let buf_idx = fb.u32_field(t, 2)?.unwrap_or(0) as usize;
            let name = fb.str_field(t, 3)?.unwrap_or_default();
            let sparsity = match fb.table_field(t, 6)? {
                Some(sp_tbl) => parse_sparsity_params(&fb, sp_tbl)?,
                None => None,
            };

            let raw = buffer_slices.get(buf_idx).copied().unwrap_or(&[]);
            let (const_f32, const_i32) = if raw.is_empty() {
                (None, None)
            } else {
                match ttype {
                    TensorType::Float32 => {
                        if raw.len() % 4 != 0 {
                            return Err(format!("Tensor {i} FLOAT32 buffer misaligned"));
                        }
                        let vals: Vec<f32> = raw
                            .chunks_exact(4)
                            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                            .collect();
                        let vals = if let Some(ref sp) = sparsity {
                            expand_sparse_values(&vals, &shape, sp, 0.0f32).map_err(|e| {
                                format!("Tensor {i} ({name}) sparse expand failed: {e}")
                            })?
                        } else {
                            vals
                        };
                        (Some(vals), None)
                    }
                    TensorType::Float16 => {
                        if raw.len() % 2 != 0 {
                            return Err(format!("Tensor {i} FLOAT16 buffer misaligned"));
                        }
                        let vals: Vec<f32> = raw
                            .chunks_exact(2)
                            .map(|c| f16_to_f32(u16::from_le_bytes([c[0], c[1]])))
                            .collect();
                        let vals = if let Some(ref sp) = sparsity {
                            expand_sparse_values(&vals, &shape, sp, 0.0f32).map_err(|e| {
                                format!("Tensor {i} ({name}) sparse expand failed: {e}")
                            })?
                        } else {
                            vals
                        };
                        (Some(vals), None)
                    }
                    TensorType::Int32 => {
                        if raw.len() % 4 != 0 {
                            return Err(format!("Tensor {i} INT32 buffer misaligned"));
                        }
                        let vals: Vec<i32> = raw
                            .chunks_exact(4)
                            .map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                            .collect();
                        let vals = if let Some(ref sp) = sparsity {
                            expand_sparse_values(&vals, &shape, sp, 0i32).map_err(|e| {
                                format!("Tensor {i} ({name}) sparse expand failed: {e}")
                            })?
                        } else {
                            vals
                        };
                        (None, Some(vals))
                    }
                    _ => (None, None),
                }
            };

            tensors.push(TensorInfo {
                name,
                shape,
                tensor_type: ttype,
                const_f32,
                const_i32,
            });
        }

        // Inputs (field 1) & outputs (field 2)
        let (in_base, in_len) = fb.vec_field(sg, 1)?;
        let mut input_indices = Vec::with_capacity(in_len);
        for k in 0..in_len {
            let idx = fb.i32(in_base + k * 4)?;
            if idx < 0 || idx as usize >= tensors.len() {
                return Err(format!("Invalid subgraph input tensor index {idx}"));
            }
            input_indices.push(idx as usize);
        }

        let (out_base, out_len) = fb.vec_field(sg, 2)?;
        let mut output_indices = Vec::with_capacity(out_len);
        for k in 0..out_len {
            let idx = fb.i32(out_base + k * 4)?;
            if idx < 0 || idx as usize >= tensors.len() {
                return Err(format!("Invalid subgraph output tensor index {idx}"));
            }
            output_indices.push(idx as usize);
        }

        // Operators (field 3)
        let (op_base, op_len) = fb.vec_field(sg, 3)?;
        let mut raw_ops = Vec::with_capacity(op_len);
        for oi in 0..op_len {
            let op = fb.vec_table_at(op_base, oi)?;
            let opcode_idx = fb.u32_field(op, 0)?.unwrap_or(0) as usize;
            let code = *opcodes
                .get(opcode_idx)
                .ok_or_else(|| format!("Invalid opcode index {opcode_idx}"))?;

            let (ib, il) = fb.vec_field(op, 1)?;
            let mut inputs = Vec::with_capacity(il);
            for k in 0..il {
                inputs.push(fb.i32(ib + k * 4)?);
            }

            let (ob, ol) = fb.vec_field(op, 2)?;
            let mut outputs = Vec::with_capacity(ol);
            for k in 0..ol {
                outputs.push(fb.i32(ob + k * 4)?);
            }

            let bopt = fb.table_field(op, 4)?;
            let kind = parse_op_kind(&fb, code, bopt)?;
            raw_ops.push(OpNode {
                kind,
                inputs,
                outputs,
            });
        }

        // Fixed-point topological constant folding for DENSIFY (124) and DEQUANTIZE (6) chains
        // (e.g. Constant(Sparse F16) -> DENSIFY -> DEQUANTIZE -> Conv2D), eliminating runtime cost.
        let mut folded = vec![false; raw_ops.len()];
        loop {
            let mut changed = false;
            for (oi, op) in raw_ops.iter().enumerate() {
                if folded[oi] {
                    continue;
                }
                if matches!(op.kind, OpKind::Densify | OpKind::Dequantize) {
                    if let (Some(&in_idx), Some(&out_idx)) = (op.inputs.first(), op.outputs.first())
                    {
                        if in_idx >= 0
                            && out_idx >= 0
                            && (in_idx as usize) < tensors.len()
                            && (out_idx as usize) < tensors.len()
                        {
                            let iu = in_idx as usize;
                            let ou = out_idx as usize;
                            if let Some(decoded) = tensors[iu].const_f32.clone() {
                                tensors[ou].const_f32 = Some(decoded);
                                folded[oi] = true;
                                changed = true;
                            } else if matches!(op.kind, OpKind::Densify) {
                                if let Some(decoded_i32) = tensors[iu].const_i32.clone() {
                                    tensors[ou].const_i32 = Some(decoded_i32);
                                    folded[oi] = true;
                                    changed = true;
                                }
                            }
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }

        let ops: Vec<OpNode> = raw_ops
            .into_iter()
            .enumerate()
            .filter_map(|(oi, op)| (!folded[oi]).then_some(op))
            .collect();

        Ok(Self {
            tensors,
            input_indices,
            output_indices,
            ops,
        })
    }

    /// Input tensor shapes.
    pub fn input_shapes(&self) -> Vec<&[usize]> {
        self.input_indices
            .iter()
            .map(|&i| self.tensors[i].shape.as_slice())
            .collect()
    }

    /// Output tensor shapes.
    pub fn output_shapes(&self) -> Vec<&[usize]> {
        self.output_indices
            .iter()
            .map(|&i| self.tensors[i].shape.as_slice())
            .collect()
    }

    /// Output tensor names.
    pub fn output_names(&self) -> Vec<&str> {
        self.output_indices
            .iter()
            .map(|&i| self.tensors[i].name.as_str())
            .collect()
    }

    /// Run single-input F32 inference and return all output tensors in subgraph output order.
    pub fn invoke(&self, input: &[f32]) -> Result<Vec<Vec<f32>>, String> {
        if self.input_indices.is_empty() {
            return Err("Model has no input tensor".to_string());
        }
        self.run(&[input])
    }

    /// Run multi-input F32 inference and return all output tensors in subgraph output order.
    pub fn run(&self, inputs: &[&[f32]]) -> Result<Vec<Vec<f32>>, String> {
        let all_slots: Vec<usize> = (0..self.output_indices.len()).collect();
        self.run_selected_outputs(inputs, &all_slots)
    }

    /// Run F32 inference while pruning any subgraph branches not needed by `selected_output_slots`.
    ///
    /// `selected_output_slots` contains indices into `0..self.output_shapes().len()`.
    /// Returns output buffers corresponding 1-to-1 with `selected_output_slots`.
    pub fn run_selected_outputs(
        &self,
        inputs: &[&[f32]],
        selected_output_slots: &[usize],
    ) -> Result<Vec<Vec<f32>>, String> {
        if inputs.len() != self.input_indices.len() {
            return Err(format!(
                "Input tensor count mismatch: model expects {}, got {}",
                self.input_indices.len(),
                inputs.len()
            ));
        }

        let mut runtime: Vec<Option<Vec<f32>>> = vec![None; self.tensors.len()];
        for (slot, &in_idx) in self.input_indices.iter().enumerate() {
            let expected = self.tensors[in_idx].num_elements();
            let provided = inputs[slot];
            if provided.len() != expected {
                return Err(format!(
                    "Input #{slot} size mismatch: expected {expected} floats (shape {:?}), got {}",
                    self.tensors[in_idx].shape,
                    provided.len()
                ));
            }
            runtime[in_idx] = Some(provided.to_vec());
        }

        for &out_slot in selected_output_slots {
            if out_slot >= self.output_indices.len() {
                return Err(format!(
                    "Selected output slot {out_slot} out of bounds (num outputs = {})",
                    self.output_indices.len()
                ));
            }
        }

        if selected_output_slots.is_empty() {
            return Ok(Vec::new());
        }

        // Backward dependency pass over topologically ordered ops to skip unused branches.
        let mut needed_tensors = vec![false; self.tensors.len()];
        for &out_slot in selected_output_slots {
            needed_tensors[self.output_indices[out_slot]] = true;
        }

        let mut needed_ops = vec![false; self.ops.len()];
        for (op_i, op) in self.ops.iter().enumerate().rev() {
            let produces_needed = op.outputs.iter().any(|&o| {
                o >= 0 && (o as usize) < self.tensors.len() && needed_tensors[o as usize]
            });
            if produces_needed {
                needed_ops[op_i] = true;
                for &inp in &op.inputs {
                    if inp >= 0 && (inp as usize) < self.tensors.len() {
                        needed_tensors[inp as usize] = true;
                    }
                }
            }
        }

        for (op_i, op) in self.ops.iter().enumerate() {
            if !needed_ops[op_i] {
                continue;
            }
            if let Err(err) = self.exec_op(op, &mut runtime) {
                return Err(format!("Op #{op_i} ({:?}) failed: {err}", op.kind));
            }
        }

        let mut outs = Vec::with_capacity(selected_output_slots.len());
        for (pos, &out_slot) in selected_output_slots.iter().enumerate() {
            let oi = self.output_indices[out_slot];
            let used_again = selected_output_slots[pos + 1..]
                .iter()
                .any(|&later_slot| self.output_indices[later_slot] == oi);
            let data = if used_again {
                runtime[oi]
                    .clone()
                    .or_else(|| self.tensors[oi].const_f32.clone())
            } else {
                runtime[oi]
                    .take()
                    .or_else(|| self.tensors[oi].const_f32.clone())
            }
            .ok_or_else(|| format!("Output tensor {oi} (slot {out_slot}) was not produced"))?;
            outs.push(data);
        }
        Ok(outs)
    }

    #[inline]
    fn tensor_f32<'a>(
        &'a self,
        runtime: &'a [Option<Vec<f32>>],
        idx: i32,
    ) -> Result<&'a [f32], String> {
        if idx < 0 || idx as usize >= self.tensors.len() {
            return Err(format!("Invalid tensor index {idx}"));
        }
        let u = idx as usize;
        if let Some(ref v) = runtime[u] {
            return Ok(v.as_slice());
        }
        if let Some(ref v) = self.tensors[u].const_f32 {
            return Ok(v.as_slice());
        }
        Err(format!(
            "Tensor {u} ({}) has no f32 data",
            self.tensors[u].name
        ))
    }

    #[inline]
    fn tensor_i32(&self, idx: i32) -> Result<&[i32], String> {
        if idx < 0 || idx as usize >= self.tensors.len() {
            return Err(format!("Invalid i32 tensor index {idx}"));
        }
        self.tensors[idx as usize]
            .const_i32
            .as_deref()
            .ok_or_else(|| format!("Tensor {idx} has no constant i32 data"))
    }

    fn exec_op(&self, op: &OpNode, runtime: &mut [Option<Vec<f32>>]) -> Result<(), String> {
        let out_idx = *op
            .outputs
            .first()
            .ok_or_else(|| "Operator has no output".to_string())? as usize;
        let out_shape = &self.tensors[out_idx].shape;

        let out_data = match op.kind {
            OpKind::Conv2D {
                padding,
                stride_w,
                stride_h,
                dilation_w,
                dilation_h,
                activation,
            } => {
                let inp_idx = op.inputs[0] as usize;
                let w_idx = op.inputs[1] as usize;
                let inp = self.tensor_f32(runtime, op.inputs[0])?;
                let weight = self.tensor_f32(runtime, op.inputs[1])?;
                let bias = if op.inputs.len() > 2 && op.inputs[2] >= 0 {
                    Some(self.tensor_f32(runtime, op.inputs[2])?)
                } else {
                    None
                };
                exec_conv2d(
                    inp,
                    &self.tensors[inp_idx].shape,
                    weight,
                    &self.tensors[w_idx].shape,
                    bias,
                    out_shape,
                    padding,
                    stride_h,
                    stride_w,
                    dilation_h,
                    dilation_w,
                    activation,
                )?
            }
            OpKind::DepthwiseConv2D {
                padding,
                stride_w,
                stride_h,
                depth_multiplier,
                dilation_w,
                dilation_h,
                activation,
            } => {
                let inp_idx = op.inputs[0] as usize;
                let w_idx = op.inputs[1] as usize;
                let inp = self.tensor_f32(runtime, op.inputs[0])?;
                let weight = self.tensor_f32(runtime, op.inputs[1])?;
                let bias = if op.inputs.len() > 2 && op.inputs[2] >= 0 {
                    Some(self.tensor_f32(runtime, op.inputs[2])?)
                } else {
                    None
                };
                exec_depthwise_conv2d(
                    inp,
                    &self.tensors[inp_idx].shape,
                    weight,
                    &self.tensors[w_idx].shape,
                    bias,
                    out_shape,
                    padding,
                    stride_h,
                    stride_w,
                    depth_multiplier,
                    dilation_h,
                    dilation_w,
                    activation,
                )?
            }
            OpKind::MaxPool2D {
                padding,
                stride_w,
                stride_h,
                filter_w,
                filter_h,
                activation,
            } => {
                let inp_idx = op.inputs[0] as usize;
                let inp = self.tensor_f32(runtime, op.inputs[0])?;
                exec_max_pool2d(
                    inp,
                    &self.tensors[inp_idx].shape,
                    out_shape,
                    padding,
                    stride_h,
                    stride_w,
                    filter_h,
                    filter_w,
                    activation,
                )?
            }
            OpKind::Add { activation } => {
                let a_idx = op.inputs[0] as usize;
                let b_idx = op.inputs[1] as usize;
                let a = self.tensor_f32(runtime, op.inputs[0])?;
                let b = self.tensor_f32(runtime, op.inputs[1])?;
                exec_add(
                    a,
                    &self.tensors[a_idx].shape,
                    b,
                    &self.tensors[b_idx].shape,
                    out_shape,
                    activation,
                )?
            }
            OpKind::Prelu => {
                let a_idx = op.inputs[0] as usize;
                let al_idx = op.inputs[1] as usize;
                let a = self.tensor_f32(runtime, op.inputs[0])?;
                let alpha = self.tensor_f32(runtime, op.inputs[1])?;
                exec_prelu(
                    a,
                    &self.tensors[a_idx].shape,
                    alpha,
                    &self.tensors[al_idx].shape,
                )?
            }
            OpKind::Pad => {
                let inp_idx = op.inputs[0] as usize;
                let inp = self.tensor_f32(runtime, op.inputs[0])?;
                let paddings = self.tensor_i32(op.inputs[1])?;
                exec_pad(inp, &self.tensors[inp_idx].shape, paddings, out_shape)?
            }
            OpKind::ResizeBilinear {
                align_corners,
                half_pixel_centers,
            } => {
                let inp_idx = op.inputs[0] as usize;
                let inp = self.tensor_f32(runtime, op.inputs[0])?;
                exec_resize_bilinear(
                    inp,
                    &self.tensors[inp_idx].shape,
                    out_shape,
                    align_corners,
                    half_pixel_centers,
                )?
            }
            OpKind::Reshape => {
                let inp = self.tensor_f32(runtime, op.inputs[0])?;
                let expected = self.tensors[out_idx].num_elements();
                if inp.len() != expected {
                    return Err(format!(
                        "RESHAPE element count mismatch: {} vs {}",
                        inp.len(),
                        expected
                    ));
                }
                inp.to_vec()
            }
            OpKind::Concatenation { axis, activation } => {
                let mut inputs = Vec::with_capacity(op.inputs.len());
                for &idx in &op.inputs {
                    let data = self.tensor_f32(runtime, idx)?;
                    inputs.push((data, self.tensors[idx as usize].shape.as_slice()));
                }
                exec_concat(&inputs, out_shape, axis, activation)?
            }
            OpKind::Mean => {
                let inp_idx = op.inputs[0] as usize;
                let inp = self.tensor_f32(runtime, op.inputs[0])?;
                let axes = self.tensor_i32(op.inputs[1])?;
                exec_mean(inp, &self.tensors[inp_idx].shape, axes, out_shape)?
            }
            OpKind::FullyConnected { activation } => {
                let inp_idx = op.inputs[0] as usize;
                let w_idx = op.inputs[1] as usize;
                let inp = self.tensor_f32(runtime, op.inputs[0])?;
                let weight = self.tensor_f32(runtime, op.inputs[1])?;
                let bias = if op.inputs.len() > 2 && op.inputs[2] >= 0 {
                    Some(self.tensor_f32(runtime, op.inputs[2])?)
                } else {
                    None
                };
                exec_fully_connected(
                    inp,
                    &self.tensors[inp_idx].shape,
                    weight,
                    &self.tensors[w_idx].shape,
                    bias,
                    activation,
                )?
            }
            OpKind::DepthToSpace { block_size } => {
                let inp_idx = op.inputs[0] as usize;
                let inp = self.tensor_f32(runtime, op.inputs[0])?;
                exec_depth_to_space(inp, &self.tensors[inp_idx].shape, out_shape, block_size)?
            }
            OpKind::Logistic => {
                let inp = self.tensor_f32(runtime, op.inputs[0])?;
                inp.iter().map(|&x| 1.0 / (1.0 + (-x).exp())).collect()
            }
            OpKind::Dequantize | OpKind::Densify => {
                self.tensor_f32(runtime, op.inputs[0])?.to_vec()
            }
        };

        runtime[out_idx] = Some(out_data);
        Ok(())
    }
}

fn parse_op_kind(fb: &FbReader<'_>, code: i32, bopt: Option<usize>) -> Result<OpKind, String> {
    let opt = bopt.unwrap_or(0);
    let has_opt = bopt.is_some();
    match code {
        0 => {
            // ADD
            let act = if has_opt {
                fb.i8_field(opt, 0)?.unwrap_or(0)
            } else {
                0
            };
            Ok(OpKind::Add {
                activation: Activation::from_code(act),
            })
        }
        2 => {
            // CONCATENATION
            let axis = if has_opt {
                fb.i32_field(opt, 0)?.unwrap_or(0)
            } else {
                0
            };
            let act = if has_opt {
                fb.i8_field(opt, 1)?.unwrap_or(0)
            } else {
                0
            };
            Ok(OpKind::Concatenation {
                axis,
                activation: Activation::from_code(act),
            })
        }
        3 => {
            // CONV_2D
            let padding = Padding::from_code(if has_opt {
                fb.i8_field(opt, 0)?.unwrap_or(0)
            } else {
                0
            });
            let stride_w = if has_opt {
                fb.i32_field(opt, 1)?.unwrap_or(1).max(1) as usize
            } else {
                1
            };
            let stride_h = if has_opt {
                fb.i32_field(opt, 2)?.unwrap_or(1).max(1) as usize
            } else {
                1
            };
            let act = Activation::from_code(if has_opt {
                fb.i8_field(opt, 3)?.unwrap_or(0)
            } else {
                0
            });
            let dilation_w = if has_opt {
                fb.i32_field(opt, 4)?.unwrap_or(1).max(1) as usize
            } else {
                1
            };
            let dilation_h = if has_opt {
                fb.i32_field(opt, 5)?.unwrap_or(1).max(1) as usize
            } else {
                1
            };
            Ok(OpKind::Conv2D {
                padding,
                stride_w,
                stride_h,
                dilation_w,
                dilation_h,
                activation: act,
            })
        }
        4 => {
            // DEPTHWISE_CONV_2D
            let padding = Padding::from_code(if has_opt {
                fb.i8_field(opt, 0)?.unwrap_or(0)
            } else {
                0
            });
            let stride_w = if has_opt {
                fb.i32_field(opt, 1)?.unwrap_or(1).max(1) as usize
            } else {
                1
            };
            let stride_h = if has_opt {
                fb.i32_field(opt, 2)?.unwrap_or(1).max(1) as usize
            } else {
                1
            };
            let depth_multiplier = if has_opt {
                fb.i32_field(opt, 3)?.unwrap_or(1).max(1) as usize
            } else {
                1
            };
            let act = Activation::from_code(if has_opt {
                fb.i8_field(opt, 4)?.unwrap_or(0)
            } else {
                0
            });
            let dilation_w = if has_opt {
                fb.i32_field(opt, 5)?.unwrap_or(1).max(1) as usize
            } else {
                1
            };
            let dilation_h = if has_opt {
                fb.i32_field(opt, 6)?.unwrap_or(1).max(1) as usize
            } else {
                1
            };
            Ok(OpKind::DepthwiseConv2D {
                padding,
                stride_w,
                stride_h,
                depth_multiplier,
                dilation_w,
                dilation_h,
                activation: act,
            })
        }
        5 => {
            // DEPTH_TO_SPACE
            let block_size = if has_opt {
                fb.i32_field(opt, 0)?.unwrap_or(2)
            } else {
                2
            };
            if block_size < 1 {
                return Err(format!("Invalid DEPTH_TO_SPACE block_size {block_size}"));
            }
            Ok(OpKind::DepthToSpace {
                block_size: block_size as usize,
            })
        }
        6 => Ok(OpKind::Dequantize),
        9 => {
            // FULLY_CONNECTED
            let act = Activation::from_code(if has_opt {
                fb.i8_field(opt, 0)?.unwrap_or(0)
            } else {
                0
            });
            Ok(OpKind::FullyConnected { activation: act })
        }
        14 => Ok(OpKind::Logistic),
        17 => {
            // MAX_POOL_2D
            let padding = Padding::from_code(if has_opt {
                fb.i8_field(opt, 0)?.unwrap_or(0)
            } else {
                0
            });
            let stride_w = if has_opt {
                fb.i32_field(opt, 1)?.unwrap_or(1).max(1) as usize
            } else {
                1
            };
            let stride_h = if has_opt {
                fb.i32_field(opt, 2)?.unwrap_or(1).max(1) as usize
            } else {
                1
            };
            let filter_w = if has_opt {
                fb.i32_field(opt, 3)?.unwrap_or(1).max(1) as usize
            } else {
                1
            };
            let filter_h = if has_opt {
                fb.i32_field(opt, 4)?.unwrap_or(1).max(1) as usize
            } else {
                1
            };
            let act = Activation::from_code(if has_opt {
                fb.i8_field(opt, 5)?.unwrap_or(0)
            } else {
                0
            });
            Ok(OpKind::MaxPool2D {
                padding,
                stride_w,
                stride_h,
                filter_w,
                filter_h,
                activation: act,
            })
        }
        22 => Ok(OpKind::Reshape),
        23 => {
            // RESIZE_BILINEAR
            let align_corners = if has_opt {
                fb.u8_field(opt, 2)?.unwrap_or(0) != 0
            } else {
                false
            };
            let half_pixel_centers = if has_opt {
                fb.u8_field(opt, 3)?.unwrap_or(0) != 0
            } else {
                false
            };
            Ok(OpKind::ResizeBilinear {
                align_corners,
                half_pixel_centers,
            })
        }
        34 => Ok(OpKind::Pad),
        40 => Ok(OpKind::Mean),
        54 => Ok(OpKind::Prelu),
        124 => Ok(OpKind::Densify),
        other => Err(format!("Unsupported TFLite BuiltinOperator code {other}")),
    }
}

// ---------------------------------------------------------------------------
// Operator implementations
// ---------------------------------------------------------------------------

#[inline]
fn compute_pad_before(
    padding: Padding,
    in_size: usize,
    filter_size: usize,
    stride: usize,
    dilation: usize,
    out_size: usize,
) -> isize {
    match padding {
        Padding::Valid => 0,
        Padding::Same => {
            let eff = (filter_size - 1) * dilation + 1;
            let needed = (out_size.saturating_sub(1)) * stride + eff;
            (needed.saturating_sub(in_size) / 2) as isize
        }
    }
}

#[inline(always)]
fn dot_f32(a: &[f32], b: &[f32]) -> f32 {
    debug_assert_eq!(a.len(), b.len());
    let mut s0 = 0.0f32;
    let mut s1 = 0.0f32;
    let mut s2 = 0.0f32;
    let mut s3 = 0.0f32;
    let chunks_a = a.chunks_exact(4);
    let chunks_b = b.chunks_exact(4);
    let rem_a = chunks_a.remainder();
    let rem_b = chunks_b.remainder();
    for (ca, cb) in chunks_a.zip(chunks_b) {
        s0 += ca[0] * cb[0];
        s1 += ca[1] * cb[1];
        s2 += ca[2] * cb[2];
        s3 += ca[3] * cb[3];
    }
    let mut sum = (s0 + s1) + (s2 + s3);
    for (&xa, &xb) in rem_a.iter().zip(rem_b.iter()) {
        sum += xa * xb;
    }
    sum
}

#[allow(clippy::too_many_arguments)]
fn exec_conv2d(
    inp: &[f32],
    inp_shape: &[usize],
    weight: &[f32],
    w_shape: &[usize],
    bias: Option<&[f32]>,
    out_shape: &[usize],
    padding: Padding,
    stride_h: usize,
    stride_w: usize,
    dilation_h: usize,
    dilation_w: usize,
    activation: Activation,
) -> Result<Vec<f32>, String> {
    if inp_shape.len() != 4 || w_shape.len() != 4 || out_shape.len() != 4 {
        return Err("CONV_2D expects 4D NHWC tensors".to_string());
    }
    let (batch, ih, iw, ic) = (inp_shape[0], inp_shape[1], inp_shape[2], inp_shape[3]);
    let (oc, kh, kw, w_ic) = (w_shape[0], w_shape[1], w_shape[2], w_shape[3]);
    let (ob, oh, ow, o_oc) = (out_shape[0], out_shape[1], out_shape[2], out_shape[3]);
    if batch != 1 || ob != 1 || ic != w_ic || oc != o_oc {
        return Err(format!(
            "CONV_2D shape mismatch: in={inp_shape:?}, w={w_shape:?}, out={out_shape:?}"
        ));
    }

    let mut out = vec![0.0f32; oh * ow * oc];
    let pad_top = compute_pad_before(padding, ih, kh, stride_h, dilation_h, oh);
    let pad_left = compute_pad_before(padding, iw, kw, stride_w, dilation_w, ow);
    let row_stride_out = ow * oc;

    if kh == 1 && kw == 1 && dilation_h == 1 && dilation_w == 1 && pad_top == 0 && pad_left == 0 {
        // Fast path for 1x1 pointwise convolutions (dominant in MobileNet/BlazePalm).
        let process_row = |(oy, out_row): (usize, &mut [f32])| {
            let iy = oy * stride_h;
            for ox in 0..ow {
                let ix = ox * stride_w;
                let x = &inp[(iy * iw + ix) * ic..(iy * iw + ix + 1) * ic];
                let out_px = &mut out_row[ox * oc..(ox + 1) * oc];

                let mut c = 0;
                while c + 4 <= oc {
                    let w0 = &weight[c * ic..(c + 1) * ic];
                    let w1 = &weight[(c + 1) * ic..(c + 2) * ic];
                    let w2 = &weight[(c + 2) * ic..(c + 3) * ic];
                    let w3 = &weight[(c + 3) * ic..(c + 4) * ic];
                    let mut a0 = bias.map_or(0.0, |b| b[c]);
                    let mut a1 = bias.map_or(0.0, |b| b[c + 1]);
                    let mut a2 = bias.map_or(0.0, |b| b[c + 2]);
                    let mut a3 = bias.map_or(0.0, |b| b[c + 3]);
                    for k in 0..ic {
                        let xv = x[k];
                        a0 += xv * w0[k];
                        a1 += xv * w1[k];
                        a2 += xv * w2[k];
                        a3 += xv * w3[k];
                    }
                    out_px[c] = activation.apply(a0);
                    out_px[c + 1] = activation.apply(a1);
                    out_px[c + 2] = activation.apply(a2);
                    out_px[c + 3] = activation.apply(a3);
                    c += 4;
                }
                while c < oc {
                    let w = &weight[c * ic..(c + 1) * ic];
                    let acc = bias.map_or(0.0, |b| b[c]) + dot_f32(x, w);
                    out_px[c] = activation.apply(acc);
                    c += 1;
                }
            }
        };

        #[cfg(not(target_family = "wasm"))]
        out.par_chunks_mut(row_stride_out)
            .enumerate()
            .for_each(process_row);
        #[cfg(target_family = "wasm")]
        out.chunks_mut(row_stride_out)
            .enumerate()
            .for_each(process_row);
    } else {
        // General KxK convolution using a per-pixel im2col patch so dot products are contiguous.
        let patch_len = kh * kw * ic;
        let process_row = |(oy, out_row): (usize, &mut [f32])| {
            let mut patch = vec![0.0f32; patch_len];
            for ox in 0..ow {
                patch.fill(0.0);
                for ky in 0..kh {
                    let iy = (oy * stride_h) as isize + (ky * dilation_h) as isize - pad_top;
                    if iy < 0 || iy >= ih as isize {
                        continue;
                    }
                    let iy_u = iy as usize;
                    for kx in 0..kw {
                        let ix = (ox * stride_w) as isize + (kx * dilation_w) as isize - pad_left;
                        if ix < 0 || ix >= iw as isize {
                            continue;
                        }
                        let ix_u = ix as usize;
                        let src = &inp[(iy_u * iw + ix_u) * ic..(iy_u * iw + ix_u + 1) * ic];
                        let dst_off = (ky * kw + kx) * ic;
                        patch[dst_off..dst_off + ic].copy_from_slice(src);
                    }
                }
                let out_px = &mut out_row[ox * oc..(ox + 1) * oc];
                for c in 0..oc {
                    let w = &weight[c * patch_len..(c + 1) * patch_len];
                    let acc = bias.map_or(0.0, |b| b[c]) + dot_f32(&patch, w);
                    out_px[c] = activation.apply(acc);
                }
            }
        };

        #[cfg(not(target_family = "wasm"))]
        out.par_chunks_mut(row_stride_out)
            .enumerate()
            .for_each(process_row);
        #[cfg(target_family = "wasm")]
        out.chunks_mut(row_stride_out)
            .enumerate()
            .for_each(process_row);
    }

    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn exec_depthwise_conv2d(
    inp: &[f32],
    inp_shape: &[usize],
    weight: &[f32],
    w_shape: &[usize],
    bias: Option<&[f32]>,
    out_shape: &[usize],
    padding: Padding,
    stride_h: usize,
    stride_w: usize,
    depth_multiplier: usize,
    dilation_h: usize,
    dilation_w: usize,
    activation: Activation,
) -> Result<Vec<f32>, String> {
    if inp_shape.len() != 4 || w_shape.len() != 4 || out_shape.len() != 4 {
        return Err("DEPTHWISE_CONV_2D expects 4D NHWC tensors".to_string());
    }
    let (batch, ih, iw, ic) = (inp_shape[0], inp_shape[1], inp_shape[2], inp_shape[3]);
    let (kh, kw, oc) = (w_shape[1], w_shape[2], w_shape[3]);
    let (ob, oh, ow, o_oc) = (out_shape[0], out_shape[1], out_shape[2], out_shape[3]);
    if batch != 1 || ob != 1 || oc != o_oc || ic * depth_multiplier != oc {
        return Err(format!(
            "DEPTHWISE_CONV_2D shape mismatch: in={inp_shape:?}, w={w_shape:?}, out={out_shape:?}, dm={depth_multiplier}"
        ));
    }

    let mut out = vec![0.0f32; oh * ow * oc];
    let pad_top = compute_pad_before(padding, ih, kh, stride_h, dilation_h, oh);
    let pad_left = compute_pad_before(padding, iw, kw, stride_w, dilation_w, ow);
    let row_stride_out = ow * oc;

    let process_row = |(oy, out_row): (usize, &mut [f32])| {
        if depth_multiplier == 1 {
            for ox in 0..ow {
                let out_px = &mut out_row[ox * oc..(ox + 1) * oc];
                if let Some(b) = bias {
                    out_px.copy_from_slice(b);
                } else {
                    out_px.fill(0.0);
                }
                for ky in 0..kh {
                    let iy = (oy * stride_h) as isize + (ky * dilation_h) as isize - pad_top;
                    if iy < 0 || iy >= ih as isize {
                        continue;
                    }
                    let iy_u = iy as usize;
                    for kx in 0..kw {
                        let ix = (ox * stride_w) as isize + (kx * dilation_w) as isize - pad_left;
                        if ix < 0 || ix >= iw as isize {
                            continue;
                        }
                        let ix_u = ix as usize;
                        let inp_px = &inp[(iy_u * iw + ix_u) * ic..(iy_u * iw + ix_u + 1) * ic];
                        let w_px = &weight[(ky * kw + kx) * oc..(ky * kw + kx + 1) * oc];
                        for ch in 0..oc {
                            out_px[ch] += inp_px[ch] * w_px[ch];
                        }
                    }
                }
                if activation != Activation::None {
                    for v in out_px.iter_mut() {
                        *v = activation.apply(*v);
                    }
                }
            }
        } else {
            for ox in 0..ow {
                let out_px = &mut out_row[ox * oc..(ox + 1) * oc];
                if let Some(b) = bias {
                    out_px.copy_from_slice(b);
                } else {
                    out_px.fill(0.0);
                }
                for ky in 0..kh {
                    let iy = (oy * stride_h) as isize + (ky * dilation_h) as isize - pad_top;
                    if iy < 0 || iy >= ih as isize {
                        continue;
                    }
                    let iy_u = iy as usize;
                    for kx in 0..kw {
                        let ix = (ox * stride_w) as isize + (kx * dilation_w) as isize - pad_left;
                        if ix < 0 || ix >= iw as isize {
                            continue;
                        }
                        let ix_u = ix as usize;
                        let inp_px = &inp[(iy_u * iw + ix_u) * ic..(iy_u * iw + ix_u + 1) * ic];
                        let w_px = &weight[(ky * kw + kx) * oc..(ky * kw + kx + 1) * oc];
                        for c_in in 0..ic {
                            let x = inp_px[c_in];
                            let base = c_in * depth_multiplier;
                            for m in 0..depth_multiplier {
                                out_px[base + m] += x * w_px[base + m];
                            }
                        }
                    }
                }
                if activation != Activation::None {
                    for v in out_px.iter_mut() {
                        *v = activation.apply(*v);
                    }
                }
            }
        }
    };

    #[cfg(not(target_family = "wasm"))]
    out.par_chunks_mut(row_stride_out)
        .enumerate()
        .for_each(process_row);
    #[cfg(target_family = "wasm")]
    out.chunks_mut(row_stride_out)
        .enumerate()
        .for_each(process_row);

    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn exec_max_pool2d(
    inp: &[f32],
    inp_shape: &[usize],
    out_shape: &[usize],
    padding: Padding,
    stride_h: usize,
    stride_w: usize,
    filter_h: usize,
    filter_w: usize,
    activation: Activation,
) -> Result<Vec<f32>, String> {
    if inp_shape.len() != 4 || out_shape.len() != 4 {
        return Err("MAX_POOL_2D expects 4D NHWC tensors".to_string());
    }
    let (_, ih, iw, c) = (inp_shape[0], inp_shape[1], inp_shape[2], inp_shape[3]);
    let (_, oh, ow, oc) = (out_shape[0], out_shape[1], out_shape[2], out_shape[3]);
    if c != oc {
        return Err("MAX_POOL_2D channel mismatch".to_string());
    }
    let pad_top = compute_pad_before(padding, ih, filter_h, stride_h, 1, oh);
    let pad_left = compute_pad_before(padding, iw, filter_w, stride_w, 1, ow);
    let mut out = vec![f32::NEG_INFINITY; oh * ow * c];

    for oy in 0..oh {
        for ox in 0..ow {
            let out_px = &mut out[(oy * ow + ox) * c..(oy * ow + ox + 1) * c];
            for fy in 0..filter_h {
                let iy = (oy * stride_h) as isize + fy as isize - pad_top;
                if iy < 0 || iy >= ih as isize {
                    continue;
                }
                let iy_u = iy as usize;
                for fx in 0..filter_w {
                    let ix = (ox * stride_w) as isize + fx as isize - pad_left;
                    if ix < 0 || ix >= iw as isize {
                        continue;
                    }
                    let ix_u = ix as usize;
                    let inp_px = &inp[(iy_u * iw + ix_u) * c..(iy_u * iw + ix_u + 1) * c];
                    for ch in 0..c {
                        if inp_px[ch] > out_px[ch] {
                            out_px[ch] = inp_px[ch];
                        }
                    }
                }
            }
            if activation != Activation::None {
                for v in out_px.iter_mut() {
                    *v = activation.apply(*v);
                }
            }
        }
    }
    Ok(out)
}

fn broadcast_strides(shape: &[usize], out_rank: usize) -> Vec<usize> {
    let mut strides = vec![0usize; out_rank];
    let pad = out_rank.saturating_sub(shape.len());
    let mut s = 1usize;
    for i in (0..shape.len()).rev() {
        let dim = shape[i];
        strides[pad + i] = if dim == 1 { 0 } else { s };
        s *= dim;
    }
    strides
}

fn exec_add(
    a: &[f32],
    a_shape: &[usize],
    b: &[f32],
    b_shape: &[usize],
    out_shape: &[usize],
    activation: Activation,
) -> Result<Vec<f32>, String> {
    if a_shape == b_shape && a.len() == b.len() {
        let mut out = vec![0.0f32; a.len()];
        for i in 0..a.len() {
            out[i] = activation.apply(a[i] + b[i]);
        }
        return Ok(out);
    }

    let rank = out_shape.len();
    let total: usize = out_shape.iter().product();
    let sa = broadcast_strides(a_shape, rank);
    let sb = broadcast_strides(b_shape, rank);
    let mut out = vec![0.0f32; total];
    let mut coord = vec![0usize; rank];

    for val in &mut out {
        let mut ia = 0usize;
        let mut ib = 0usize;
        for d in 0..rank {
            ia += coord[d] * sa[d];
            ib += coord[d] * sb[d];
        }
        *val = activation.apply(a[ia] + b[ib]);
        for d in (0..rank).rev() {
            coord[d] += 1;
            if coord[d] < out_shape[d] {
                break;
            }
            coord[d] = 0;
        }
    }
    Ok(out)
}

fn exec_prelu(
    inp: &[f32],
    inp_shape: &[usize],
    alpha: &[f32],
    alpha_shape: &[usize],
) -> Result<Vec<f32>, String> {
    let mut out = vec![0.0f32; inp.len()];
    if let Some(&c) = inp_shape.last() {
        if alpha.len() == c {
            // Common BlazePalm case: input [1, H, W, C], alpha [1, 1, C]
            for (dst_px, src_px) in out.chunks_exact_mut(c).zip(inp.chunks_exact(c)) {
                for ch in 0..c {
                    let x = src_px[ch];
                    dst_px[ch] = if x >= 0.0 { x } else { x * alpha[ch] };
                }
            }
            return Ok(out);
        }
    }

    let rank = inp_shape.len();
    let s_alpha = broadcast_strides(alpha_shape, rank);
    let mut coord = vec![0usize; rank];
    for (idx, &x) in inp.iter().enumerate() {
        let mut ia = 0usize;
        for d in 0..rank {
            ia += coord[d] * s_alpha[d];
        }
        out[idx] = if x >= 0.0 { x } else { x * alpha[ia] };
        for d in (0..rank).rev() {
            coord[d] += 1;
            if coord[d] < inp_shape[d] {
                break;
            }
            coord[d] = 0;
        }
    }
    Ok(out)
}

fn exec_pad(
    inp: &[f32],
    inp_shape: &[usize],
    paddings: &[i32],
    out_shape: &[usize],
) -> Result<Vec<f32>, String> {
    let rank = inp_shape.len();
    if paddings.len() != rank * 2 || out_shape.len() != rank {
        return Err(format!(
            "PAD rank mismatch: in={inp_shape:?}, pad_len={}, out={out_shape:?}",
            paddings.len()
        ));
    }
    let total: usize = out_shape.iter().product();
    let mut out = vec![0.0f32; total];

    if rank == 4 {
        let (in_n, in_h, in_w, in_c) = (inp_shape[0], inp_shape[1], inp_shape[2], inp_shape[3]);
        let (_on, oh, ow, oc) = (out_shape[0], out_shape[1], out_shape[2], out_shape[3]);
        let (pn, ph, pw, pc) = (
            paddings[0] as usize,
            paddings[2] as usize,
            paddings[4] as usize,
            paddings[6] as usize,
        );
        for n in 0..in_n {
            for y in 0..in_h {
                for x in 0..in_w {
                    let src_off = ((n * in_h + y) * in_w + x) * in_c;
                    let dst_off = (((n + pn) * oh + (y + ph)) * ow + (x + pw)) * oc + pc;
                    out[dst_off..dst_off + in_c].copy_from_slice(&inp[src_off..src_off + in_c]);
                }
            }
        }
        return Ok(out);
    }

    // Generic N-D zero padding
    let mut out_strides = vec![1usize; rank];
    for d in (0..rank.saturating_sub(1)).rev() {
        out_strides[d] = out_strides[d + 1] * out_shape[d + 1];
    }
    let mut coord = vec![0usize; rank];
    for &v in inp {
        let mut dst = 0usize;
        for d in 0..rank {
            dst += (coord[d] + paddings[d * 2] as usize) * out_strides[d];
        }
        out[dst] = v;
        for d in (0..rank).rev() {
            coord[d] += 1;
            if coord[d] < inp_shape[d] {
                break;
            }
            coord[d] = 0;
        }
    }
    Ok(out)
}

fn exec_resize_bilinear(
    inp: &[f32],
    inp_shape: &[usize],
    out_shape: &[usize],
    align_corners: bool,
    half_pixel_centers: bool,
) -> Result<Vec<f32>, String> {
    if inp_shape.len() != 4 || out_shape.len() != 4 {
        return Err("RESIZE_BILINEAR expects 4D NHWC tensors".to_string());
    }
    let (_, ih, iw, c) = (inp_shape[0], inp_shape[1], inp_shape[2], inp_shape[3]);
    let (_, oh, ow, oc) = (out_shape[0], out_shape[1], out_shape[2], out_shape[3]);
    if c != oc {
        return Err("RESIZE_BILINEAR channel mismatch".to_string());
    }

    let scale_h = if align_corners && oh > 1 {
        (ih - 1) as f32 / (oh - 1) as f32
    } else {
        ih as f32 / oh as f32
    };
    let scale_w = if align_corners && ow > 1 {
        (iw - 1) as f32 / (ow - 1) as f32
    } else {
        iw as f32 / ow as f32
    };

    let mut out = vec![0.0f32; oh * ow * c];
    let max_y = (ih - 1) as isize;
    let max_x = (iw - 1) as isize;

    for oy in 0..oh {
        let in_y = if half_pixel_centers {
            (oy as f32 + 0.5) * scale_h - 0.5
        } else {
            oy as f32 * scale_h
        };
        let yf = in_y.floor();
        let y0 = (yf as isize).clamp(0, max_y) as usize;
        let y1 = (in_y.ceil() as isize).clamp(0, max_y) as usize;
        let ly = in_y - yf;
        let wy0 = 1.0 - ly;
        let wy1 = ly;

        for ox in 0..ow {
            let in_x = if half_pixel_centers {
                (ox as f32 + 0.5) * scale_w - 0.5
            } else {
                ox as f32 * scale_w
            };
            let xf = in_x.floor();
            let x0 = (xf as isize).clamp(0, max_x) as usize;
            let x1 = (in_x.ceil() as isize).clamp(0, max_x) as usize;
            let lx = in_x - xf;
            let wx0 = 1.0 - lx;
            let wx1 = lx;

            let p00 = &inp[(y0 * iw + x0) * c..(y0 * iw + x0 + 1) * c];
            let p01 = &inp[(y0 * iw + x1) * c..(y0 * iw + x1 + 1) * c];
            let p10 = &inp[(y1 * iw + x0) * c..(y1 * iw + x0 + 1) * c];
            let p11 = &inp[(y1 * iw + x1) * c..(y1 * iw + x1 + 1) * c];
            let dst = &mut out[(oy * ow + ox) * c..(oy * ow + ox + 1) * c];
            for ch in 0..c {
                let top = p00[ch] * wx0 + p01[ch] * wx1;
                let bot = p10[ch] * wx0 + p11[ch] * wx1;
                dst[ch] = top * wy0 + bot * wy1;
            }
        }
    }
    Ok(out)
}

fn exec_concat(
    inputs: &[(&[f32], &[usize])],
    out_shape: &[usize],
    axis: i32,
    activation: Activation,
) -> Result<Vec<f32>, String> {
    let rank = out_shape.len();
    let ax = if axis < 0 {
        (rank as i32 + axis) as usize
    } else {
        axis as usize
    };
    if ax >= rank {
        return Err(format!(
            "CONCATENATION axis {axis} out of range for rank {rank}"
        ));
    }
    let outer: usize = out_shape[..ax].iter().product();
    let inner: usize = out_shape[ax + 1..].iter().product();
    let out_ax = out_shape[ax];
    let mut out = vec![0.0f32; outer * out_ax * inner];

    let mut ax_offset = 0usize;
    for &(data, shape) in inputs {
        let in_ax = shape[ax];
        let chunk = in_ax * inner;
        for o in 0..outer {
            let src = &data[o * chunk..(o + 1) * chunk];
            let dst_start = (o * out_ax + ax_offset) * inner;
            let dst = &mut out[dst_start..dst_start + chunk];
            if activation == Activation::None {
                dst.copy_from_slice(src);
            } else {
                for (d, &s) in dst.iter_mut().zip(src.iter()) {
                    *d = activation.apply(s);
                }
            }
        }
        ax_offset += in_ax;
    }
    Ok(out)
}

fn exec_mean(
    inp: &[f32],
    inp_shape: &[usize],
    axes: &[i32],
    out_shape: &[usize],
) -> Result<Vec<f32>, String> {
    let rank = inp_shape.len();
    let mut reduced = vec![false; rank];
    for &a in axes {
        let ax = if a < 0 {
            (rank as i32 + a) as usize
        } else {
            a as usize
        };
        if ax >= rank {
            return Err(format!("MEAN axis {a} out of bounds for rank {rank}"));
        }
        reduced[ax] = true;
    }

    // Fast path for global spatial average pooling [1, H, W, C] over axes [1, 2]
    if rank == 4 && inp_shape[0] == 1 && !reduced[0] && reduced[1] && reduced[2] && !reduced[3] {
        let spatial = inp_shape[1] * inp_shape[2];
        let c = inp_shape[3];
        let mut out = vec![0.0f32; c];
        for px in inp.chunks_exact(c) {
            for ch in 0..c {
                out[ch] += px[ch];
            }
        }
        let inv = 1.0 / spatial as f32;
        for v in &mut out {
            *v *= inv;
        }
        return Ok(out);
    }

    let out_total: usize = out_shape.iter().product();
    let mut out = vec![0.0f32; out_total];
    let mut reduce_count = 1usize;
    let mut kept_dims = Vec::new();
    for (d, &sz) in inp_shape.iter().enumerate() {
        if reduced[d] {
            reduce_count *= sz;
        } else {
            kept_dims.push((d, sz));
        }
    }
    let mut out_strides = vec![1usize; kept_dims.len()];
    for i in (0..kept_dims.len().saturating_sub(1)).rev() {
        out_strides[i] = out_strides[i + 1] * kept_dims[i + 1].1;
    }
    let mut coord = vec![0usize; rank];
    for &v in inp {
        let mut oi = 0usize;
        for (k, &(d, _)) in kept_dims.iter().enumerate() {
            oi += coord[d] * out_strides[k];
        }
        out[oi] += v;
        for d in (0..rank).rev() {
            coord[d] += 1;
            if coord[d] < inp_shape[d] {
                break;
            }
            coord[d] = 0;
        }
    }
    let inv = 1.0 / reduce_count as f32;
    for v in &mut out {
        *v *= inv;
    }
    Ok(out)
}

fn exec_fully_connected(
    inp: &[f32],
    _inp_shape: &[usize],
    weight: &[f32],
    w_shape: &[usize],
    bias: Option<&[f32]>,
    activation: Activation,
) -> Result<Vec<f32>, String> {
    if w_shape.len() != 2 {
        return Err(format!(
            "FULLY_CONNECTED weight must be 2D, got {w_shape:?}"
        ));
    }
    let out_dim = w_shape[0];
    let in_dim = w_shape[1];
    if inp.len() % in_dim != 0 {
        return Err(format!(
            "FULLY_CONNECTED input len {} not divisible by in_dim {in_dim}",
            inp.len()
        ));
    }
    let batches = inp.len() / in_dim;
    let mut out = vec![0.0f32; batches * out_dim];
    for b in 0..batches {
        let x = &inp[b * in_dim..(b + 1) * in_dim];
        for o in 0..out_dim {
            let w = &weight[o * in_dim..(o + 1) * in_dim];
            let acc = bias.map_or(0.0, |bs| bs[o]) + dot_f32(x, w);
            out[b * out_dim + o] = activation.apply(acc);
        }
    }
    Ok(out)
}

fn exec_depth_to_space(
    inp: &[f32],
    inp_shape: &[usize],
    out_shape: &[usize],
    block_size: usize,
) -> Result<Vec<f32>, String> {
    if inp_shape.len() != 4 || out_shape.len() != 4 {
        return Err("DEPTH_TO_SPACE expects 4D NHWC tensors".to_string());
    }
    if block_size == 0 {
        return Err("DEPTH_TO_SPACE block_size must be >= 1".to_string());
    }
    let (batch, in_h, in_w, in_c) = (inp_shape[0], inp_shape[1], inp_shape[2], inp_shape[3]);
    let b2 = block_size * block_size;
    if in_c % b2 != 0 {
        return Err(format!(
            "DEPTH_TO_SPACE input channels {in_c} not divisible by block_size^2 ({b2})"
        ));
    }
    let out_c = in_c / b2;
    let out_h = in_h * block_size;
    let out_w = in_w * block_size;
    if out_shape != [batch, out_h, out_w, out_c] {
        return Err(format!(
            "DEPTH_TO_SPACE output shape mismatch: expected {:?}, got {out_shape:?}",
            [batch, out_h, out_w, out_c]
        ));
    }

    let mut out = vec![0.0f32; batch * out_h * out_w * out_c];
    for n in 0..batch {
        for y in 0..in_h {
            for x in 0..in_w {
                let in_px_base = ((n * in_h + y) * in_w + x) * in_c;
                for by in 0..block_size {
                    let oy = y * block_size + by;
                    for bx in 0..block_size {
                        let ox = x * block_size + bx;
                        let src_off = in_px_base + (by * block_size + bx) * out_c;
                        let dst_off = ((n * out_h + oy) * out_w + ox) * out_c;
                        out[dst_off..dst_off + out_c]
                            .copy_from_slice(&inp[src_off..src_off + out_c]);
                    }
                }
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// TFLite SparsityParameters (DENSE + SPARSE_CSR) multi-dimensional expander
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SparseDimFormat {
    Dense,
    SparseCsr,
}

#[derive(Debug, Clone)]
struct SparseDimMeta {
    format: SparseDimFormat,
    dense_size: usize,
    array_segments: Vec<usize>,
    array_indices: Vec<usize>,
}

#[derive(Debug, Clone)]
struct SparsityParams {
    traversal_order: Vec<usize>,
    block_map: Vec<usize>,
    dim_metadata: Vec<SparseDimMeta>,
}

fn parse_sparse_index_vector(
    fb: &FbReader<'_>,
    union_type: u8,
    table_opt: Option<usize>,
) -> Result<Vec<usize>, String> {
    let Some(tbl) = table_opt else {
        return Ok(Vec::new());
    };
    match union_type {
        0 => Ok(Vec::new()),
        1 => {
            // Int32Vector
            let (base, len) = fb.vec_field(tbl, 0)?;
            let mut out = Vec::with_capacity(len);
            for k in 0..len {
                let v = fb.i32(base + k * 4)?;
                if v < 0 {
                    return Err(format!("Negative sparse index {v} in Int32Vector"));
                }
                out.push(v as usize);
            }
            Ok(out)
        }
        2 => {
            // Uint16Vector
            let (base, len) = fb.vec_field(tbl, 0)?;
            let mut out = Vec::with_capacity(len);
            for k in 0..len {
                out.push(fb.u16(base + k * 2)? as usize);
            }
            Ok(out)
        }
        3 => {
            // Uint8Vector
            let (base, len) = fb.vec_field(tbl, 0)?;
            let mut out = Vec::with_capacity(len);
            for k in 0..len {
                out.push(fb.u8(base + k)? as usize);
            }
            Ok(out)
        }
        other => Err(format!("Unsupported SparseIndexVector union type {other}")),
    }
}

fn parse_sparsity_params(
    fb: &FbReader<'_>,
    sp_table: usize,
) -> Result<Option<SparsityParams>, String> {
    let (dm_base, dm_len) = fb.vec_field(sp_table, 2)?;
    if dm_len == 0 {
        return Ok(None);
    }

    let (to_base, to_len) = fb.vec_field(sp_table, 0)?;
    let mut traversal_order = Vec::with_capacity(to_len);
    for k in 0..to_len {
        let v = fb.i32(to_base + k * 4)?;
        if v < 0 {
            return Err(format!("Negative traversal_order entry {v}"));
        }
        traversal_order.push(v as usize);
    }

    let (bm_base, bm_len) = fb.vec_field(sp_table, 1)?;
    let mut block_map = Vec::with_capacity(bm_len);
    for k in 0..bm_len {
        let v = fb.i32(bm_base + k * 4)?;
        if v < 0 {
            return Err(format!("Negative block_map entry {v}"));
        }
        block_map.push(v as usize);
    }

    let mut dim_metadata = Vec::with_capacity(dm_len);
    for k in 0..dm_len {
        let dm = fb.vec_table_at(dm_base, k)?;
        let format = match fb.i8_field(dm, 0)?.unwrap_or(0) {
            0 => SparseDimFormat::Dense,
            1 => SparseDimFormat::SparseCsr,
            other => return Err(format!("Unsupported sparsity DimensionType {other}")),
        };
        let dense_size_i32 = fb.i32_field(dm, 1)?.unwrap_or(0);
        if dense_size_i32 < 0 {
            return Err(format!("Negative sparsity dense_size {dense_size_i32}"));
        }
        let seg_type = fb.u8_field(dm, 2)?.unwrap_or(0);
        let seg_tbl = fb.table_field(dm, 3)?;
        let idx_type = fb.u8_field(dm, 4)?.unwrap_or(0);
        let idx_tbl = fb.table_field(dm, 5)?;

        dim_metadata.push(SparseDimMeta {
            format,
            dense_size: dense_size_i32 as usize,
            array_segments: parse_sparse_index_vector(fb, seg_type, seg_tbl)?,
            array_indices: parse_sparse_index_vector(fb, idx_type, idx_tbl)?,
        });
    }

    Ok(Some(SparsityParams {
        traversal_order,
        block_map,
        dim_metadata,
    }))
}

fn expand_sparse_values<T: Copy>(
    sparse_vals: &[T],
    shape: &[usize],
    sp: &SparsityParams,
    zero: T,
) -> Result<Vec<T>, String> {
    let rank = shape.len();
    let block_rank = sp.block_map.len();
    let expanded_rank = sp.dim_metadata.len();
    if sp.traversal_order.len() != expanded_rank || rank + block_rank != expanded_rank {
        return Err(format!(
            "Sparsity rank mismatch: shape_rank={rank}, block_rank={block_rank}, traversal_len={}, meta_len={expanded_rank}",
            sp.traversal_order.len()
        ));
    }
    if shape.contains(&0) {
        return Ok(Vec::new());
    }

    let total_elems = shape.iter().copied().product::<usize>().max(1);
    let mut dense_strides = vec![1usize; rank];
    for d in (0..rank.saturating_sub(1)).rev() {
        dense_strides[d] = dense_strides[d + 1] * shape[d + 1];
    }

    let mut block_sizes = vec![1usize; rank];
    for &orig_d in &sp.block_map {
        if orig_d >= rank {
            return Err(format!("block_map dimension {orig_d} >= rank {rank}"));
        }
    }
    for (lvl, &t_dim) in sp.traversal_order.iter().enumerate() {
        if t_dim >= expanded_rank {
            return Err(format!(
                "traversal_order entry {t_dim} >= expanded_rank {expanded_rank}"
            ));
        }
        if t_dim >= rank {
            let orig_d = sp.block_map[t_dim - rank];
            block_sizes[orig_d] = sp.dim_metadata[lvl].dense_size.max(1);
        }
    }

    let mut dense = vec![zero; total_elems];
    let mut outer_coords = vec![0usize; rank];
    let mut block_coords = vec![0usize; rank];

    #[allow(clippy::too_many_arguments)]
    fn populate_level<T: Copy>(
        lvl: usize,
        tree_pos: usize,
        rank: usize,
        block_rank: usize,
        shape: &[usize],
        dense_strides: &[usize],
        block_sizes: &[usize],
        sp: &SparsityParams,
        sparse_vals: &[T],
        outer_coords: &mut [usize],
        block_coords: &mut [usize],
        dense: &mut [T],
    ) -> Result<(), String> {
        let expanded_rank = sp.dim_metadata.len();
        if lvl == expanded_rank {
            if tree_pos >= sparse_vals.len() {
                return Err(format!(
                    "Sparse value index {tree_pos} out of bounds (len={})",
                    sparse_vals.len()
                ));
            }
            let mut linear = 0usize;
            for d in 0..rank {
                let c = outer_coords[d] * block_sizes[d] + block_coords[d];
                if c >= shape[d] {
                    if block_rank > 0 {
                        // Ignore padded tail elements inside a sparse block.
                        return Ok(());
                    }
                    return Err(format!(
                        "Sparse coordinate {c} out of bounds for dim {d} (size {})",
                        shape[d]
                    ));
                }
                linear += c * dense_strides[d];
            }
            dense[linear] = sparse_vals[tree_pos];
            return Ok(());
        }

        let dm = &sp.dim_metadata[lvl];
        let t_dim = sp.traversal_order[lvl];
        match dm.format {
            SparseDimFormat::Dense => {
                for i in 0..dm.dense_size {
                    if t_dim < rank {
                        outer_coords[t_dim] = i;
                    } else {
                        block_coords[sp.block_map[t_dim - rank]] = i;
                    }
                    let child_pos = tree_pos * dm.dense_size + i;
                    populate_level(
                        lvl + 1,
                        child_pos,
                        rank,
                        block_rank,
                        shape,
                        dense_strides,
                        block_sizes,
                        sp,
                        sparse_vals,
                        outer_coords,
                        block_coords,
                        dense,
                    )?;
                }
            }
            SparseDimFormat::SparseCsr => {
                if tree_pos + 1 >= dm.array_segments.len() {
                    return Err(format!(
                        "CSR segment index {} out of bounds (segments_len={})",
                        tree_pos + 1,
                        dm.array_segments.len()
                    ));
                }
                let start = dm.array_segments[tree_pos];
                let end = dm.array_segments[tree_pos + 1];
                if start > end || end > dm.array_indices.len() {
                    return Err(format!(
                        "Invalid CSR segment range {start}..{end} (indices_len={})",
                        dm.array_indices.len()
                    ));
                }
                for (child_pos, &i) in dm.array_indices.iter().enumerate().take(end).skip(start) {
                    if t_dim < rank {
                        outer_coords[t_dim] = i;
                    } else {
                        block_coords[sp.block_map[t_dim - rank]] = i;
                    }
                    populate_level(
                        lvl + 1,
                        child_pos,
                        rank,
                        block_rank,
                        shape,
                        dense_strides,
                        block_sizes,
                        sp,
                        sparse_vals,
                        outer_coords,
                        block_coords,
                        dense,
                    )?;
                }
            }
        }
        Ok(())
    }

    populate_level(
        0,
        0,
        rank,
        block_rank,
        shape,
        &dense_strides,
        &block_sizes,
        sp,
        sparse_vals,
        &mut outer_coords,
        &mut block_coords,
        &mut dense,
    )?;

    Ok(dense)
}

// ---------------------------------------------------------------------------
// IEEE-754 binary16 -> f32 conversion
// ---------------------------------------------------------------------------

#[inline]
pub fn f16_to_f32(bits: u16) -> f32 {
    let sign = ((bits & 0x8000) as u32) << 16;
    let exp = ((bits >> 10) & 0x1f) as u32;
    let frac = (bits & 0x03ff) as u32;

    if exp == 0 {
        if frac == 0 {
            f32::from_bits(sign)
        } else {
            // Subnormal binary16 -> normal binary32
            let mut e: u32 = 127 - 14;
            let mut f = frac;
            while (f & 0x0400) == 0 {
                f <<= 1;
                e -= 1;
            }
            f &= 0x03ff;
            f32::from_bits(sign | (e << 23) | (f << 13))
        }
    } else if exp == 31 {
        // Inf or NaN
        f32::from_bits(sign | (0xff << 23) | (frac << 13))
    } else {
        f32::from_bits(sign | ((exp + (127 - 15)) << 23) | (frac << 13))
    }
}

// ---------------------------------------------------------------------------
// Minimal bounds-checked FlatBuffer reader
// ---------------------------------------------------------------------------

struct FbReader<'a> {
    buf: &'a [u8],
}

impl<'a> FbReader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf }
    }

    fn u8(&self, pos: usize) -> Result<u8, String> {
        self.buf
            .get(pos)
            .copied()
            .ok_or_else(|| format!("FlatBuffer u8 OOB at {pos}"))
    }

    fn i8(&self, pos: usize) -> Result<i8, String> {
        Ok(self.u8(pos)? as i8)
    }

    fn u16(&self, pos: usize) -> Result<u16, String> {
        let s = self
            .buf
            .get(pos..pos + 2)
            .ok_or_else(|| format!("FlatBuffer u16 OOB at {pos}"))?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }

    fn u32(&self, pos: usize) -> Result<u32, String> {
        let s = self
            .buf
            .get(pos..pos + 4)
            .ok_or_else(|| format!("FlatBuffer u32 OOB at {pos}"))?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn i32(&self, pos: usize) -> Result<i32, String> {
        let s = self
            .buf
            .get(pos..pos + 4)
            .ok_or_else(|| format!("FlatBuffer i32 OOB at {pos}"))?;
        Ok(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn field_offset(&self, table: usize, field_idx: usize) -> Result<Option<usize>, String> {
        let vt_rel = self.i32(table)? as isize;
        let vt = (table as isize)
            .checked_sub(vt_rel)
            .ok_or_else(|| "FlatBuffer vtable underflow".to_string())?;
        if vt < 0 || vt as usize >= self.buf.len() {
            return Err(format!("FlatBuffer invalid vtable pos {vt}"));
        }
        let vt_u = vt as usize;
        let vt_len = self.u16(vt_u)? as usize;
        let slot = 4 + 2 * field_idx;
        if slot + 2 > vt_len {
            return Ok(None);
        }
        let rel = self.u16(vt_u + slot)? as usize;
        if rel == 0 {
            Ok(None)
        } else {
            Ok(Some(table + rel))
        }
    }

    fn u8_field(&self, table: usize, idx: usize) -> Result<Option<u8>, String> {
        match self.field_offset(table, idx)? {
            Some(off) => Ok(Some(self.u8(off)?)),
            None => Ok(None),
        }
    }

    fn i8_field(&self, table: usize, idx: usize) -> Result<Option<i8>, String> {
        match self.field_offset(table, idx)? {
            Some(off) => Ok(Some(self.i8(off)?)),
            None => Ok(None),
        }
    }

    fn u32_field(&self, table: usize, idx: usize) -> Result<Option<u32>, String> {
        match self.field_offset(table, idx)? {
            Some(off) => Ok(Some(self.u32(off)?)),
            None => Ok(None),
        }
    }

    fn i32_field(&self, table: usize, idx: usize) -> Result<Option<i32>, String> {
        match self.field_offset(table, idx)? {
            Some(off) => Ok(Some(self.i32(off)?)),
            None => Ok(None),
        }
    }

    fn table_field(&self, table: usize, idx: usize) -> Result<Option<usize>, String> {
        match self.field_offset(table, idx)? {
            Some(off) => {
                let rel = self.u32(off)? as usize;
                Ok(Some(off + rel))
            }
            None => Ok(None),
        }
    }

    fn vec_field(&self, table: usize, idx: usize) -> Result<(usize, usize), String> {
        match self.field_offset(table, idx)? {
            Some(off) => {
                let vpos = off + self.u32(off)? as usize;
                let len = self.u32(vpos)? as usize;
                Ok((vpos + 4, len))
            }
            None => Ok((0, 0)),
        }
    }

    fn vec_table_at(&self, vec_base: usize, index: usize) -> Result<usize, String> {
        let elem = vec_base + index * 4;
        let rel = self.u32(elem)? as usize;
        Ok(elem + rel)
    }

    fn bytes_field(&self, table: usize, idx: usize) -> Result<&'a [u8], String> {
        let (base, len) = self.vec_field(table, idx)?;
        if len == 0 {
            return Ok(&[]);
        }
        self.buf
            .get(base..base + len)
            .ok_or_else(|| format!("FlatBuffer byte vec OOB: {base}..{}", base + len))
    }

    fn str_field(&self, table: usize, idx: usize) -> Result<Option<String>, String> {
        match self.field_offset(table, idx)? {
            Some(off) => {
                let spos = off + self.u32(off)? as usize;
                let len = self.u32(spos)? as usize;
                let raw = self
                    .buf
                    .get(spos + 4..spos + 4 + len)
                    .ok_or_else(|| "FlatBuffer string OOB".to_string())?;
                Ok(Some(String::from_utf8_lossy(raw).into_owned()))
            }
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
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
}
