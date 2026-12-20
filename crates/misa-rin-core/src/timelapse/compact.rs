//! Rebuild a bounded prefix without borrowing the live canvas. The original
//! streams remain readable until the new pair contains every committed sample.
use super::*;
use misa_rin_formats::timelapse::{
    TIMELAPSE_FRAME_HEADER_SIZE, TIMELAPSE_HEADER_SIZE, decode_frame_region,
};
use std::io::{self, Write};

#[derive(Clone)]
pub(super) struct Summary {
    pub history: TimelapseHistory,
    pub bytes: u64,
    pub since_key: u32,
}

#[derive(Clone, Copy)]
struct Target {
    index: u32,
    flags: u8,
    timestamp_ms: u64,
    history_rev: u64,
}

struct Rewrite {
    header: TimelapseStreamHeader,
    // Only this immutable prefix is sampled. Newer frames are copied verbatim
    // with fresh indices, against its last (always retained) picture.
    prefix: usize,
    targets: Vec<Option<Target>>,
    current: Vec<u8>,
    previous: Vec<u8>,
    dirty: Option<(u32, u32, u32, u32)>,
    summary: Summary,
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

impl Rewrite {
    fn new(header: &[u8], prefix: usize, dst: &mut impl Write) -> io::Result<Self> {
        let header = TimelapseStreamHeader::decode(header).map_err(io::Error::other)?;
        let max_edge = TimelapseResolutionPreset::K2.max_long_edge();
        if header.frame_width.max(header.frame_height) > max_edge {
            return Err(invalid("录像分辨率超出范围"));
        }
        let n = header.frame_width as usize * header.frame_height as usize * 4;
        dst.write_all(&header.encode())?;
        Ok(Self {
            header,
            prefix,
            targets: Vec::with_capacity(prefix),
            current: vec![0; n],
            previous: vec![0; n],
            dirty: None,
            summary: Summary {
                history: TimelapseHistory::default(),
                bytes: TIMELAPSE_HEADER_SIZE as u64,
                since_key: 0,
            },
        })
    }

    fn frame(
        &mut self,
        entry: TimelapseFrameIndexEntry,
        payload: &[u8],
        dst: &mut impl Write,
    ) -> io::Result<()> {
        let i = self.targets.len();
        if entry.frame_index as usize != i
            || payload.len() != entry.payload_len as usize
            || (i == 0 && entry.encoding != TimelapseFrameEncoding::FullZlibRgba)
        {
            return Err(invalid("录像帧序号或长度不连续"));
        }
        let index = self.summary.history.frame_count(false) as u32;
        let (w, h) = (self.header.frame_width, self.header.frame_height);
        let encoded;
        let (encoding, payload) = if i < self.prefix {
            if let Some((x, y, z, t)) =
                decode_frame_region(entry.encoding, payload, w, h, &mut self.current)
                    .map_err(io::Error::other)?
            {
                self.dirty = Some(match self.dirty {
                    Some((a, b, c, d)) => (a.min(x), b.min(y), c.max(z), d.max(t)),
                    None => (x, y, z, t),
                });
            }
            let last = i + 1 == self.prefix;
            let mid = entry.flags & TL_FLAG_MID_STROKE != 0;
            if !last && !i.is_multiple_of(4) && (mid || !i.is_multiple_of(2)) {
                self.targets.push(None);
                return Ok(());
            }
            // Re-anchor the last picture so the unchanged suffix never has a
            // longer seek distance than the source (even on a second pass).
            let key = index == 0 || last || self.summary.since_key >= KEYFRAME_INTERVAL;
            let result = if key && entry.encoding == TimelapseFrameEncoding::FullZlibRgba {
                (entry.encoding, payload)
            } else if key {
                encoded = encode_full_frame_zlib(&self.current).map_err(io::Error::other)?;
                (TimelapseFrameEncoding::FullZlibRgba, encoded.as_slice())
            } else {
                encoded = match self.dirty {
                    Some(rect) => {
                        collect_delta_tiles(&self.previous, &self.current, w, h, Some(rect))
                    }
                    None => Ok(TimelapseTileDelta::default()),
                }
                .and_then(|delta| delta.encode_zlib())
                .map_err(io::Error::other)?;
                (TimelapseFrameEncoding::DeltaTilesZlib, encoded.as_slice())
            };
            if let Some(rect) = self.dirty.take() {
                advance_reference(&self.current, &mut self.previous, w, Some(rect));
            }
            result
        } else {
            (entry.encoding, payload)
        };
        let key = encoding == TimelapseFrameEncoding::FullZlibRgba;
        let flags = if key {
            entry.flags | TL_FLAG_KEYFRAME
        } else {
            entry.flags & !TL_FLAG_KEYFRAME
        };
        append_encoded_frame(
            dst,
            index,
            entry.timestamp_ms,
            entry.history_rev,
            flags,
            encoding,
            payload,
        )
        .map_err(io::Error::other)?;
        self.summary.history.push(entry.history_rev, flags);
        self.summary.since_key = if key { 1 } else { self.summary.since_key + 1 };
        self.summary.bytes += (TIMELAPSE_FRAME_HEADER_SIZE + payload.len()) as u64;
        self.targets.push(Some(Target {
            index,
            flags,
            timestamp_ms: entry.timestamp_ms,
            history_rev: entry.history_rev,
        }));
        Ok(())
    }

    // A skipped picture may carry the only update for a layer or thumbnail.
    // Roll its persistent HUD state into the next retained picture, in order.
    // An incomplete mapping is normal while the single-threaded web build is
    // working through this prefix in slices.
    fn metadata(&mut self, line: &[u8], dst: &mut impl Write) -> io::Result<bool> {
        if line.iter().all(u8::is_ascii_whitespace) {
            return Ok(true);
        }
        let mut entry: TimelapseMetaEntry =
            serde_json::from_slice(line).map_err(io::Error::other)?;
        let Some(tail) = self.targets.get(entry.frame_index as usize..) else {
            return Ok(false);
        };
        let Some(target) = tail.iter().flatten().next() else {
            return Ok(false);
        };
        if tail[0].is_none() {
            if entry.layers.is_none() && entry.thumb.is_none() {
                return Ok(true);
            }
            entry.action = None;
        }
        entry.frame_index = target.index;
        entry.flags = target.flags;
        entry.timestamp_ms = target.timestamp_ms;
        entry.history_rev = target.history_rev;
        let bytes = encode_meta_entry_line(&entry).map_err(io::Error::other)?;
        dst.write_all(&bytes)?;
        self.summary.bytes += bytes.len() as u64;
        Ok(true)
    }
}

#[cfg(not(target_family = "wasm"))]
mod disk;
#[cfg(not(target_family = "wasm"))]
pub(super) use disk::{Compaction, clear, recover};

#[cfg(any(test, target_family = "wasm"))]
pub(super) struct Incremental {
    rewrite: Rewrite,
    input_frame: usize,
    input_meta: usize,
    output: (Vec<u8>, Vec<u8>),
}

#[cfg(any(test, target_family = "wasm"))]
impl Incremental {
    pub fn start(frames: &[u8], prefix: usize) -> io::Result<Self> {
        let mut output = (Vec::new(), Vec::new());
        let rewrite = Rewrite::new(frames, prefix, &mut output.0)?;
        Ok(Self {
            rewrite,
            input_frame: TIMELAPSE_HEADER_SIZE,
            input_meta: 0,
            output,
        })
    }

    pub fn advance(&mut self, frames: &[u8], meta: &[u8], limit: usize) -> io::Result<bool> {
        for _ in 0..limit {
            if self.input_frame == frames.len() {
                break;
            }
            let src = frames
                .get(self.input_frame..)
                .ok_or_else(|| invalid("录像帧流被截断"))?;
            let entry = TimelapseFrameIndexEntry::from_header(src, 0)
                .ok_or_else(|| invalid("录像帧头无效"))?;
            let end = TIMELAPSE_FRAME_HEADER_SIZE.saturating_add(entry.payload_len as usize);
            let payload = src
                .get(TIMELAPSE_FRAME_HEADER_SIZE..end)
                .ok_or_else(|| invalid("录像帧数据不完整"))?;
            self.rewrite.frame(entry, payload, &mut self.output.0)?;
            self.input_frame += end;
        }
        let remaining = meta
            .get(self.input_meta..)
            .ok_or_else(|| invalid("录像元数据被截断"))?;
        for line in remaining.split_inclusive(|&b| b == b'\n').take(limit * 4) {
            if !self.rewrite.metadata(line, &mut self.output.1)? {
                if self.input_frame == frames.len()
                    && self.rewrite.targets.len() >= self.rewrite.prefix
                {
                    return Err(invalid("录像元数据与帧序号不符"));
                }
                break;
            }
            self.input_meta += line.len();
        }
        Ok(self.input_frame == frames.len()
            && self.input_meta == meta.len()
            && self.rewrite.targets.len() >= self.rewrite.prefix)
    }

    pub fn finish(self) -> ((Vec<u8>, Vec<u8>), Summary) {
        (self.output, self.rewrite.summary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(n: usize) -> (Vec<u8>, Vec<u8>) {
        let (w, h) = (67, 65);
        let mut frames = TimelapseStreamHeader {
            version: TIMELAPSE_FORMAT_VERSION,
            frame_width: w,
            frame_height: h,
            canvas_width: w,
            canvas_height: h,
        }
        .encode()
        .to_vec();
        let mut meta = Vec::new();
        let mut old = vec![0u8; (w * h * 4) as usize];
        let mut pixels = old.clone();
        for i in 0..n {
            // First, last and edge tiles. Changes in skipped frames must
            // survive on a different tile, even when the next delta is empty.
            let x = [0, 64, 66, 19][i % 4];
            let y = [0, 4, 64, 64][i % 4];
            let off = ((y * w + x) * 4) as usize;
            if i % 9 != 6 {
                pixels[off..off + 4].copy_from_slice(&(i as u32 + 0x80334455).to_be_bytes());
            }
            let mut flags = match i % 20 {
                3 | 6 => TL_FLAG_MID_STROKE,
                8 => TL_FLAG_UNDO,
                10 => TL_FLAG_REDO,
                _ => 0,
            };
            let (encoding, payload) = if i % 60 == 0 {
                flags |= TL_FLAG_KEYFRAME;
                (
                    TimelapseFrameEncoding::FullZlibRgba,
                    encode_full_frame_zlib(&pixels).unwrap(),
                )
            } else {
                (
                    TimelapseFrameEncoding::DeltaTilesZlib,
                    collect_delta_tiles(&old, &pixels, w, h, None)
                        .unwrap()
                        .encode_zlib()
                        .unwrap(),
                )
            };
            old.copy_from_slice(&pixels);
            let rev = (if flags & TL_FLAG_UNDO != 0 { i - 4 } else { i }) as u64;
            append_encoded_frame(
                &mut frames,
                i as u32,
                i as u64,
                rev,
                flags,
                encoding,
                &payload,
            )
            .unwrap();
            if i % 3 != 2 {
                let entry = TimelapseMetaEntry {
                    frame_index: i as u32,
                    flags,
                    history_rev: rev,
                    timestamp_ms: i as u64,
                    layers: (i == 1).then(|| {
                        vec![TimelapseLayerSummary {
                            name: "after rename".into(),
                            ..Default::default()
                        }]
                    }),
                    ..Default::default()
                };
                meta.extend_from_slice(&encode_meta_entry_line(&entry).unwrap());
            }
        }
        (frames, meta)
    }

    fn verify(before: &[u8], after: &(Vec<u8>, Vec<u8>), summary: &Summary, prefix: usize) {
        let (h, src) = scan_frame_stream(before).unwrap();
        let (h2, dst) = scan_frame_stream(&after.0).unwrap();
        assert_eq!(h, h2);
        assert_eq!(summary.bytes as usize, after.0.len() + after.1.len());
        assert_eq!(summary.history.frame_count(false), dst.len());
        assert_eq!(
            summary.history.frame_count(true),
            filter_active_frame_indices(&dst, true).len()
        );
        let mut current = vec![0; (h.frame_width * h.frame_height * 4) as usize];
        let mut kept = current.clone();
        let mut pos = 0;
        let mut distance = 0;
        for (i, e) in src.iter().enumerate() {
            let apply = |entry: &TimelapseFrameIndexEntry, data: &[u8], pixels: &mut [u8]| {
                let a = entry.payload_offset as usize;
                decode_frame_into(
                    entry.encoding,
                    &data[a..a + entry.payload_len as usize],
                    h.frame_width,
                    h.frame_height,
                    pixels,
                )
                .unwrap();
            };
            apply(e, before, &mut current);
            if i + 1 < prefix && i % 4 != 0 && (i % 2 != 0 || e.flags & TL_FLAG_MID_STROKE != 0) {
                continue;
            }
            let entry = &dst[pos];
            assert_eq!(entry.frame_index as usize, pos);
            assert_eq!(entry.flags & !TL_FLAG_KEYFRAME, e.flags & !TL_FLAG_KEYFRAME);
            assert_eq!(entry.timestamp_ms, e.timestamp_ms);
            assert_eq!(entry.history_rev, e.history_rev);
            let key = entry.encoding == TimelapseFrameEncoding::FullZlibRgba;
            assert_eq!(entry.flags & TL_FLAG_KEYFRAME != 0, key);
            distance = if key { 1 } else { distance + 1 };
            assert!(distance <= KEYFRAME_INTERVAL);
            apply(entry, &after.0, &mut kept);
            assert!(kept == current, "picture {i}, retained as {pos}");
            pos += 1;
        }
        assert_eq!(dst.len(), pos);
        assert_eq!(summary.since_key, distance);
        let entries = parse_meta_jsonl(&after.1);
        assert_eq!(
            entries
                .iter()
                .filter_map(|m| m.layers.as_ref())
                .next()
                .unwrap()[0]
                .name,
            "after rename"
        );
        for m in entries {
            let e = &dst[m.frame_index as usize];
            assert_eq!(
                (m.flags, m.timestamp_ms, m.history_rev),
                (e.flags, e.timestamp_ms, e.history_rev)
            );
        }
    }

    #[test]
    fn single_threaded_slices_match_every_retained_picture_and_keep_the_new_tail() {
        let prefix = 241;
        let (frames, meta) = track(299);
        let mut rebuild = Incremental::start(&frames, prefix).unwrap();
        let mut steps = 0;
        while !rebuild.advance(&frames, &meta, 4).unwrap() {
            steps += 1;
            assert!(steps <= 75);
        }
        assert_eq!(steps, 74);
        let (pair, summary) = rebuild.finish();
        verify(&frames, &pair, &summary, prefix);
        let mut truncated = Incremental::start(&frames, prefix).unwrap();
        assert!(
            truncated
                .advance(&frames[..frames.len() - 1], &meta, 300)
                .is_err()
        );
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn staging_failure_and_interrupted_publish_preserve_both_original_tracks() {
        use std::fs;
        let dir = std::env::temp_dir().join(format!(
            "misarin-disk-test-{}-{}",
            std::process::id(),
            misa_rin_formats::rin::now_micros()
        ));
        fs::create_dir(&dir).unwrap();
        let (frames, meta) = track(137);
        let (f, m) = (dir.join("frames.mrtl"), dir.join("meta.mrmeta"));
        fs::write(&f, &frames).unwrap();
        fs::write(&m, &meta).unwrap();
        fs::rename(&dir, dir.with_extension("previous")).unwrap();
        recover(&dir).unwrap();
        assert_eq!(fs::read(&m).unwrap(), meta);
        assert!(fs::read(&f).unwrap() == frames);
        for (fb, mb) in [
            (&frames[..frames.len() - 3], &meta[..]),
            (&frames[..], b"broken\n" as &[u8]),
        ] {
            fs::write(&f, fb).unwrap();
            fs::write(&m, mb).unwrap();
            let work = Compaction::start(&dir, 137).unwrap();
            assert!(work.publish(&dir, None).is_err());
            assert!(fs::read(&f).unwrap() == fb);
            assert!(fs::read(&m).unwrap() == mb);
        }
        fs::write(&f, &frames).unwrap();
        fs::write(&m, &meta).unwrap();
        let work = Compaction::start(&dir, 137).unwrap();
        let summary = work.publish(&dir, None).unwrap();
        verify(
            &frames,
            &(fs::read(&f).unwrap(), fs::read(&m).unwrap()),
            &summary,
            137,
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn recording_across_two_full_budgets_saves_switches_resumes_and_clears() {
        let dir = std::env::temp_dir().join(format!(
            "misarin-budget-{}-{}",
            std::process::id(),
            misa_rin_formats::rin::now_micros()
        ));
        let mut doc = LiveDocument::new("compaction", 18, 16, 0xffff_ffff);
        let id = doc.id.clone();
        let open = || {
            let mut r = TimelapseRuntime::new(&dir, TimelapseResolution::P1080);
            r.ensure_doc_registered(&id, true, TimelapseResolution::P1080, true);
            r
        };
        let mut r = open();
        let draw = |r: &mut TimelapseRuntime, doc: &mut LiveDocument, i: u32| {
            let x = (i * 7) % doc.width;
            let y = (i * 3) % doc.height;
            let at = (x + y * doc.width) as usize;
            doc.selected_layer_mut().unwrap().pixels_mut_raw()[at] = 0xff00_0000 | i;
            doc.mark_changed_rect(x as i32, y as i32, x as i32 + 1, y as i32 + 1, true);
            let flags = match i % 20 {
                1..=3 => TL_FLAG_MID_STROKE,
                12 => TL_FLAG_UNDO,
                14 => TL_FLAG_REDO,
                _ => 0,
            };
            doc.history_revision = if flags == TL_FLAG_UNDO {
                i as u64 - 4
            } else {
                i as u64
            };
            r.capture_frame_internal(
                doc,
                flags,
                Some((x, y, x + 1, y + 1)),
                Some(make_simple_action_event(
                    TimelapseActionCategory::Canvas,
                    "test",
                    i.to_string(),
                    "frame",
                )),
                false,
                i as u64,
            );
        };
        let check = |r: &TimelapseRuntime, doc: &LiveDocument, i: u32| {
            let bundle = r.export_embedded_bundle(&id).unwrap();
            let (header, frames) = scan_frame_stream(&bundle.frames_bytes).unwrap();
            let state = r.to_protocol_state(&id);
            assert_eq!(state.total_frames as usize, frames.len());
            assert_eq!(
                state.filtered_frames as usize,
                filter_active_frame_indices(&frames, true).len()
            );
            assert_eq!(
                state.storage_bytes as usize,
                bundle.frames_bytes.len() + bundle.meta_bytes.len()
            );
            assert_eq!(frames.last().unwrap().timestamp_ms, i as u64);
            let picture =
                reconstruct_frame_rgba(&bundle.frames_bytes, &header, &frames, frames.len() - 1)
                    .unwrap();
            assert!(
                picture == doc.composite_cache_rgba,
                "wrong last picture at {i}"
            );
            let meta = parse_meta_jsonl(&bundle.meta_bytes);
            assert_eq!(meta.len(), frames.len());
            for (n, (m, f)) in meta.iter().zip(&frames).enumerate() {
                assert_eq!(n as u32, f.frame_index);
                assert_eq!(
                    (m.frame_index, m.flags, m.history_rev, m.timestamp_ms),
                    (f.frame_index, f.flags, f.history_rev, f.timestamp_ms)
                );
                assert_eq!(
                    m.action.as_ref().unwrap().detail,
                    f.timestamp_ms.to_string()
                );
            }
            assert!(r.last_error.is_empty(), "{}", r.last_error);
            frames.len()
        };
        let mut i = 0;
        for round in 0..2 {
            let missing = MAX_TIMELAPSE_FRAMES + 1 - r.docs[&id].total_frames as usize;
            for _ in 0..missing {
                draw(&mut r, &mut doc, i);
                i += 1;
            }
            // A save at exactly the boundary must see the full last stroke,
            // even when no more input arrives to trigger a handover.
            assert_eq!(check(&r, &doc, i - 1), MAX_TIMELAPSE_FRAMES + 1);
            if round == 0 {
                for _ in 0..137 {
                    draw(&mut r, &mut doc, i);
                    i += 1;
                }
                check(&r, &doc, i - 1);
                r.on_active_doc_switched("second-document");
            } else {
                drop(r);
                r = open();
            }
            assert!(check(&r, &doc, i - 1) < MAX_TIMELAPSE_FRAMES);
            draw(&mut r, &mut doc, i);
            check(&r, &doc, i);
            i += 1;
        }
        for extension in ["previous", "next"] {
            let interrupted = r.doc_dir(&id).with_extension(extension);
            std::fs::create_dir(&interrupted).unwrap();
            std::fs::write(interrupted.join("frames.mrtl"), b"aborted").unwrap();
        }
        r.clear_doc(&id);
        assert!(r.export_embedded_bundle(&id).is_none());
        assert_eq!(std::fs::read_dir(&r.cache_root).unwrap().count(), 0);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
