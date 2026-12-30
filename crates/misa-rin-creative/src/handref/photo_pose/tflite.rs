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

mod flatbuffer;
#[cfg(not(target_family = "wasm"))]
mod gpu;
mod ops;
#[cfg(test)]
mod tests;

pub use flatbuffer::f16_to_f32;
use flatbuffer::{FbReader, expand_sparse_values, parse_op_kind, parse_sparsity_params};
#[cfg(test)]
use flatbuffer::{SparseDimFormat, SparseDimMeta, SparsityParams};
use ops::{
    exec_add, exec_concat, exec_conv2d, exec_depth_to_space, exec_depthwise_conv2d,
    exec_fully_connected, exec_max_pool2d, exec_mean, exec_pad, exec_prelu, exec_resize_bilinear,
};

/// Keep the regular TFLite API (including pruned inference) CPU-only. Only the
/// two hand detector stages opt into native acceleration, after model validation.
#[derive(Debug, Clone)]
pub(super) struct HandModel {
    cpu: TfliteModel,
    #[cfg(not(target_family = "wasm"))]
    graph: std::sync::Arc<std::sync::OnceLock<Option<std::sync::Mutex<gpu::Graph>>>>,
}

impl From<TfliteModel> for HandModel {
    fn from(cpu: TfliteModel) -> Self {
        Self {
            cpu,
            #[cfg(not(target_family = "wasm"))]
            graph: Default::default(),
        }
    }
}

impl HandModel {
    pub(super) fn invoke(&self, input: &[f32]) -> Result<Vec<Vec<f32>>, String> {
        #[cfg(not(target_family = "wasm"))]
        if let Some(graph) = self
            .graph
            .get_or_init(|| gpu::Graph::new(&self.cpu).map(std::sync::Mutex::new))
            && let Ok(mut graph) = graph.lock()
            && let Some(result) = graph.run(&self.cpu, input)
        {
            return Ok(result);
        }
        self.cpu.invoke(input)
    }
}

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
