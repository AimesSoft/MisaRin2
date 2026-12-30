//! TFLite FlatBuffer (`TFL3`) reader, builtin op decoder, FP16 decoder, and CSR sparse expander.

use super::{Activation, OpKind, Padding};

pub(super) fn parse_op_kind(
    fb: &FbReader<'_>,
    code: i32,
    bopt: Option<usize>,
) -> Result<OpKind, String> {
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
// TFLite SparsityParameters (DENSE + SPARSE_CSR) multi-dimensional expander
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SparseDimFormat {
    Dense,
    SparseCsr,
}

#[derive(Debug, Clone)]
pub(super) struct SparseDimMeta {
    pub(super) format: SparseDimFormat,
    pub(super) dense_size: usize,
    pub(super) array_segments: Vec<usize>,
    pub(super) array_indices: Vec<usize>,
}

#[derive(Debug, Clone)]
pub(super) struct SparsityParams {
    pub(super) traversal_order: Vec<usize>,
    pub(super) block_map: Vec<usize>,
    pub(super) dim_metadata: Vec<SparseDimMeta>,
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

pub(super) fn parse_sparsity_params(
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

pub(super) fn expand_sparse_values<T: Copy>(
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

pub(super) struct FbReader<'a> {
    buf: &'a [u8],
}

impl<'a> FbReader<'a> {
    pub(super) fn new(buf: &'a [u8]) -> Self {
        Self { buf }
    }

    pub(super) fn u8(&self, pos: usize) -> Result<u8, String> {
        self.buf
            .get(pos)
            .copied()
            .ok_or_else(|| format!("FlatBuffer u8 OOB at {pos}"))
    }

    pub(super) fn i8(&self, pos: usize) -> Result<i8, String> {
        Ok(self.u8(pos)? as i8)
    }

    pub(super) fn u16(&self, pos: usize) -> Result<u16, String> {
        let s = self
            .buf
            .get(pos..pos + 2)
            .ok_or_else(|| format!("FlatBuffer u16 OOB at {pos}"))?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }

    pub(super) fn u32(&self, pos: usize) -> Result<u32, String> {
        let s = self
            .buf
            .get(pos..pos + 4)
            .ok_or_else(|| format!("FlatBuffer u32 OOB at {pos}"))?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    pub(super) fn i32(&self, pos: usize) -> Result<i32, String> {
        let s = self
            .buf
            .get(pos..pos + 4)
            .ok_or_else(|| format!("FlatBuffer i32 OOB at {pos}"))?;
        Ok(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    pub(super) fn field_offset(
        &self,
        table: usize,
        field_idx: usize,
    ) -> Result<Option<usize>, String> {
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

    pub(super) fn u8_field(&self, table: usize, idx: usize) -> Result<Option<u8>, String> {
        match self.field_offset(table, idx)? {
            Some(off) => Ok(Some(self.u8(off)?)),
            None => Ok(None),
        }
    }

    pub(super) fn i8_field(&self, table: usize, idx: usize) -> Result<Option<i8>, String> {
        match self.field_offset(table, idx)? {
            Some(off) => Ok(Some(self.i8(off)?)),
            None => Ok(None),
        }
    }

    pub(super) fn u32_field(&self, table: usize, idx: usize) -> Result<Option<u32>, String> {
        match self.field_offset(table, idx)? {
            Some(off) => Ok(Some(self.u32(off)?)),
            None => Ok(None),
        }
    }

    pub(super) fn i32_field(&self, table: usize, idx: usize) -> Result<Option<i32>, String> {
        match self.field_offset(table, idx)? {
            Some(off) => Ok(Some(self.i32(off)?)),
            None => Ok(None),
        }
    }

    pub(super) fn table_field(&self, table: usize, idx: usize) -> Result<Option<usize>, String> {
        match self.field_offset(table, idx)? {
            Some(off) => {
                let rel = self.u32(off)? as usize;
                Ok(Some(off + rel))
            }
            None => Ok(None),
        }
    }

    pub(super) fn vec_field(&self, table: usize, idx: usize) -> Result<(usize, usize), String> {
        match self.field_offset(table, idx)? {
            Some(off) => {
                let vpos = off + self.u32(off)? as usize;
                let len = self.u32(vpos)? as usize;
                Ok((vpos + 4, len))
            }
            None => Ok((0, 0)),
        }
    }

    pub(super) fn vec_table_at(&self, vec_base: usize, index: usize) -> Result<usize, String> {
        let elem = vec_base + index * 4;
        let rel = self.u32(elem)? as usize;
        Ok(elem + rel)
    }

    pub(super) fn bytes_field(&self, table: usize, idx: usize) -> Result<&'a [u8], String> {
        let (base, len) = self.vec_field(table, idx)?;
        if len == 0 {
            return Ok(&[]);
        }
        self.buf
            .get(base..base + len)
            .ok_or_else(|| format!("FlatBuffer byte vec OOB: {base}..{}", base + len))
    }

    pub(super) fn str_field(&self, table: usize, idx: usize) -> Result<Option<String>, String> {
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
