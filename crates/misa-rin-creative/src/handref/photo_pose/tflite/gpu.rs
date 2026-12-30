//! BlazePalm / hand landmark inference. Each stage is one command buffer and
//! one readback. Weights and scratch buffers outlive individual photos.
use super::{Activation, OpKind, OpNode, TfliteModel, ops::compute_pad_before};
use crate::gpu_compute::{Compute, shared};
use wgpu::{BindGroup, Buffer, ComputePipeline};

#[derive(Debug)]
pub(super) struct Graph {
    pipeline: ComputePipeline,
    input: Buffer,
    passes: Vec<(BindGroup, u32)>,
    boundary: Vec<(usize, Buffer)>,
    staging: Buffer,
    cpu_tail: Vec<usize>,
}

fn cpu_tail(op: &OpKind) -> bool {
    matches!(
        op,
        OpKind::Reshape
            | OpKind::Concatenation { .. }
            | OpKind::Mean
            | OpKind::FullyConnected { .. }
            | OpKind::Logistic
    )
}

fn nhwc(shape: &[usize]) -> Option<[usize; 3]> {
    match *shape {
        [1, h, w, c] if h > 0 && w > 0 && c > 0 && h.max(w).max(c) <= 4096 => Some([w, h, c]),
        _ => None,
    }
}

fn activation_code(a: Activation) -> Option<u32> {
    Some(match a {
        Activation::None => 0,
        Activation::Relu => 1,
        Activation::ReluN1To1 => 2,
        Activation::Relu6 => 3,
        Activation::Tanh => return None,
    })
}

fn tensor_size(shape: &[usize]) -> Option<u64> {
    shape
        .iter()
        .try_fold(4u64, |size, &dim| size.checked_mul(dim as u64))
}

fn constant(g: &Compute, m: &TfliteModel, id: i32) -> Option<Buffer> {
    let t = m.tensors.get(id as usize)?;
    let values = t.const_f32.as_deref()?;
    if tensor_size(&t.shape)? != std::mem::size_of_val(values) as u64 {
        return None;
    }
    g.storage(bytemuck::cast_slice(values))
}

// Only the exact layouts recognized by hand.wgsl are accepted. Other models
// (including a convolution after an unsupported node) stay on the CPU in full.
fn prepare(
    g: &Compute,
    m: &TfliteModel,
    op: &OpNode,
    live: &[Option<Buffer>],
    zero: &Buffer,
) -> Option<([u32; 16], Buffer, Buffer)> {
    let ix = *op.inputs.first()? as usize;
    let t = m.tensors.get(ix)?;
    let [iw, ih, ic] = nhwc(&t.shape)?;
    let [ow, oh, oc] = nhwc(&m.tensors.get(*op.outputs.first()? as usize)?.shape)?;
    let mut p = [
        iw as u32, ih as u32, ic as u32, 0, ow as u32, oh as u32, oc as u32, 0, 0, 0, 0, 0, 0, 0,
        1, 0,
    ];
    let mut weights = zero.clone();
    let mut bias = zero.clone();
    match op.kind {
        OpKind::Add { activation } => {
            let other = *op.inputs.get(1)? as usize;
            if [iw, ih, ic] != [ow, oh, oc] || m.tensors.get(other)?.shape != t.shape {
                return None;
            }
            weights = live.get(other)?.as_ref()?.clone();
            p[3] = activation_code(activation)?;
        }
        OpKind::Prelu => {
            weights = constant(g, m, *op.inputs.get(1)?)?;
            if [iw, ih, ic] != [ow, oh, oc] || weights.size() != ic as u64 * 4 {
                return None;
            }
            p[7] = 54;
        }
        OpKind::Pad => {
            let a = m.tensor_i32(*op.inputs.get(1)?).ok()?;
            if a.len() != 8
                || a.iter().any(|&v| v < 0)
                || a[0] != 0
                || a[1] != 0
                || ih + a[2] as usize + a[3] as usize != oh
                || iw + a[4] as usize + a[5] as usize != ow
                || ic + a[6] as usize + a[7] as usize != oc
            {
                return None;
            }
            p[7] = 34;
            p[12] = a[4] as u32;
            p[13] = a[2] as u32;
            p[15] = a[6] as u32;
        }
        OpKind::ResizeBilinear {
            align_corners,
            half_pixel_centers,
        } if ic == oc => {
            p[7] = 23;
            p[12] = align_corners as u32;
            p[13] = half_pixel_centers as u32;
        }
        OpKind::Conv2D {
            padding,
            stride_w,
            stride_h,
            activation,
            dilation_h: 1,
            dilation_w: 1,
        }
        | OpKind::DepthwiseConv2D {
            padding,
            stride_w,
            stride_h,
            activation,
            dilation_h: 1,
            dilation_w: 1,
            ..
        }
        | OpKind::MaxPool2D {
            padding,
            stride_w,
            stride_h,
            activation,
            ..
        } => {
            let (kw, kh) = if let OpKind::MaxPool2D {
                filter_w, filter_h, ..
            } = op.kind
            {
                if ic != oc {
                    return None;
                }
                p[7] = 17;
                (filter_w, filter_h)
            } else {
                let wi = *op.inputs.get(1)?;
                let &[wc, kh, kw, channels] = m.tensors.get(wi as usize)?.shape.as_slice() else {
                    return None;
                };
                if let OpKind::DepthwiseConv2D {
                    depth_multiplier, ..
                } = op.kind
                {
                    if wc != 1 || channels != oc || ic.checked_mul(depth_multiplier)? != oc {
                        return None;
                    }
                    p[7] = 4;
                    p[14] = depth_multiplier as u32;
                } else {
                    if wc != oc || channels != ic {
                        return None;
                    }
                    p[7] = 3;
                }
                weights = constant(g, m, wi)?;
                bias = constant(g, m, *op.inputs.get(2)?)?;
                if bias.size() != oc as u64 * 4 {
                    return None;
                }
                (kw, kh)
            };
            if [kw, kh, stride_w, stride_h]
                .iter()
                .any(|n| !(1..=16).contains(n))
            {
                return None;
            }
            p[3] = activation_code(activation)?;
            p[8..12].copy_from_slice(&[kw as u32, kh as u32, stride_w as u32, stride_h as u32]);
            p[12] = compute_pad_before(padding, iw, kw, stride_w, 1, ow) as u32;
            p[13] = compute_pad_before(padding, ih, kh, stride_h, 1, oh) as u32;
            if kw == 1
                && kh == 1
                && (p[12] != 0
                    || p[13] != 0
                    || (ow - 1) * stride_w >= iw
                    || (oh - 1) * stride_h >= ih)
            {
                return None;
            }
        }
        _ => return None,
    }
    Some((p, weights, bias))
}

impl Graph {
    pub(super) fn new(m: &TfliteModel) -> Option<Self> {
        let &[input_id] = m.input_indices.as_slice() else {
            return None;
        };
        let g = shared()?;
        if g.limits.max_storage_buffers_per_shader_stage < 4 {
            return None;
        }
        let pipeline = g.pipeline(include_str!("hand.wgsl"), "hand")?;
        let input = g.empty(tensor_size(&m.tensors[input_id].shape)?)?;
        let zero = g.empty(4)?;
        let mut live = vec![None; m.tensors.len()];
        live[input_id] = Some(input.clone());
        let mut last = vec![0; m.tensors.len()];
        let mut tail = Vec::new();
        let mut boundary = Vec::new();
        let mut pool: Vec<Buffer> = Vec::new();
        let mut passes = Vec::new();
        // The small CPU output heads can occur between independent GPU branches.
        // Keep their inputs alive through the end of the single GPU submission.
        for (i, op) in m.ops.iter().enumerate() {
            let at = if cpu_tail(&op.kind) { usize::MAX } else { i };
            for &id in op.inputs.iter().filter(|&&id| id >= 0) {
                let entry = last.get_mut(id as usize)?;
                *entry = (*entry).max(at);
            }
        }
        for &id in &m.output_indices {
            last[id] = usize::MAX;
        }
        let mut bytes = 0;
        for (i, op) in m.ops.iter().enumerate() {
            if cpu_tail(&op.kind) {
                tail.push(i);
                continue;
            }
            let &[out] = op.outputs.as_slice() else {
                return None;
            };
            let out = out as usize;
            let (p, weights, bias) = prepare(g, m, op, &live, &zero)?;
            let size = tensor_size(&m.tensors[out].shape)?;
            let count = u32::try_from(size / 4).ok()?.div_ceil(128);
            if count == 0 || count > g.limits.max_compute_workgroups_per_dimension {
                return None;
            }
            let dst = match pool.iter().position(|b| b.size() == size) {
                Some(index) => pool.swap_remove(index),
                None => g.empty(size)?,
            };
            let params = g.uniform(bytemuck::cast_slice(&p))?;
            let src = live.get(op.inputs[0] as usize)?.as_ref()?;
            let binds = g.bind(&pipeline, &[&params, src, &weights, &bias, &dst])?;
            passes.push((binds, count));
            if last[out] == usize::MAX {
                bytes += size;
                boundary.push((out, dst.clone()));
            }
            live[out] = Some(dst);
            for &id in op.inputs.iter().filter(|&&id| id >= 0) {
                if last[id as usize] == i
                    && let Some(b) = live[id as usize].take()
                {
                    pool.push(b);
                }
            }
        }
        if boundary.is_empty() {
            return None;
        }
        let staging = g.readback(bytes)?;
        Some(Self {
            pipeline,
            input,
            passes,
            boundary,
            staging,
            cpu_tail: tail,
        })
    }

    pub(super) fn run(&mut self, m: &TfliteModel, input: &[f32]) -> Option<Vec<Vec<f32>>> {
        if std::mem::size_of_val(input) as u64 != self.input.size() {
            return None;
        }
        let g = shared()?;
        g.write(&self.input, bytemuck::cast_slice(input))?;
        let mut encoder = g.encoder();
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            for (bind, n) in &self.passes {
                pass.set_bind_group(0, bind, &[]);
                pass.dispatch_workgroups(*n, 1, 1);
            }
        }
        let mut off = 0;
        for (_, b) in &self.boundary {
            encoder.copy_buffer_to_buffer(b, 0, &self.staging, off, b.size());
            off += b.size();
        }
        let mut runtime = vec![None; m.tensors.len()];
        g.submit_read(encoder, &self.staging, |raw| {
            let mut vals: &[f32] = bytemuck::try_cast_slice(raw).ok()?;
            if !vals.iter().all(|v| v.is_finite()) {
                return None;
            }
            for (id, b) in &self.boundary {
                let (head, tail) = vals.split_at(b.size() as usize / 4);
                runtime[*id] = Some(head.to_vec());
                vals = tail;
            }
            Some(())
        })??;
        for &i in &self.cpu_tail {
            m.exec_op(&m.ops[i], &mut runtime).ok()?;
        }
        m.output_indices
            .iter()
            .map(|&id| runtime[id].take())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{HandModel, Padding, TensorInfo, TensorType};
    use super::*;

    fn tensor(shape: &[usize], data: Option<Vec<f32>>) -> TensorInfo {
        TensorInfo {
            name: String::new(),
            shape: shape.to_vec(),
            tensor_type: TensorType::Float32,
            const_f32: data,
            const_i32: None,
        }
    }

    #[test]
    fn gpu_hand_graph_convolutions_residual_and_cpu_fallback() {
        let shape = [1, 17, 13, 3];
        let mut m = TfliteModel {
            input_indices: vec![0],
            output_indices: vec![7],
            tensors: vec![
                tensor(&shape, None),
                tensor(
                    &[3, 1, 1, 3],
                    Some(vec![1.0, -0.5, 0.5, 0.3, 0.4, -0.1, 0.7, 1.5, -0.2]),
                ),
                tensor(&[3], Some(vec![0.2, -0.5, 1.2])),
                tensor(&shape, None),
                tensor(
                    &[1, 3, 3, 3],
                    Some((0..27).map(|k| (k as f32 - 10.0) * 0.04).collect()),
                ),
                tensor(&shape, None),
                tensor(&shape, None),
                tensor(&[1, 17 * 13 * 3], None),
            ],
            ops: vec![
                OpNode {
                    kind: OpKind::Conv2D {
                        padding: Padding::Same,
                        stride_h: 1,
                        stride_w: 1,
                        dilation_h: 1,
                        dilation_w: 1,
                        activation: Activation::Relu6,
                    },
                    inputs: vec![0, 1, 2],
                    outputs: vec![3],
                },
                OpNode {
                    kind: OpKind::DepthwiseConv2D {
                        padding: Padding::Same,
                        stride_h: 1,
                        stride_w: 1,
                        depth_multiplier: 1,
                        dilation_h: 1,
                        dilation_w: 1,
                        activation: Activation::None,
                    },
                    inputs: vec![3, 4, 2],
                    outputs: vec![5],
                },
                OpNode {
                    kind: OpKind::Add {
                        activation: Activation::ReluN1To1,
                    },
                    inputs: vec![0, 5],
                    outputs: vec![6],
                },
                OpNode {
                    kind: OpKind::Reshape,
                    inputs: vec![6],
                    outputs: vec![7],
                },
            ],
        };
        let mut input = vec![0.0; 17 * 13 * 3];
        if shared().is_some_and(|g| g.limits.max_storage_buffers_per_shader_stage >= 4) {
            let mut graph = Graph::new(&m).expect("GPU inference graph");
            assert_eq!(graph.passes.len(), 3);
            assert_eq!(graph.boundary.len(), 1);
            for phase in [0.1, 0.9] {
                for (i, v) in input.iter_mut().enumerate() {
                    *v = (phase + i as f32 * 0.71).sin();
                }
                let cpu = m.invoke(&input).unwrap();
                let gpu = graph.run(&m, &input).expect("GPU convolution");
                assert_eq!(cpu[0].len(), gpu[0].len());
                for (x, y) in cpu[0].iter().zip(&gpu[0]) {
                    assert!((x - y).abs() < 2e-6);
                }
            }
        }
        // Unsupported activation must run the existing CPU model, with no partial graph output.
        if let OpKind::Add { activation } = &mut m.ops[2].kind {
            *activation = Activation::Tanh;
        }
        let expected = m.invoke(&input).unwrap();
        let h = HandModel::from(m);
        assert_eq!(h.invoke(&input).unwrap(), expected);
        assert!(h.graph.get().unwrap().is_none());
        assert!(h.invoke(&[]).is_err());
    }
}
