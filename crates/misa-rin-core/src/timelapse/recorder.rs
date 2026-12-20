//! The native recorder owns both append handles. Small tile updates can
//! queue while a complete recording is handed over to a new pair of files.
//! The encoder never takes the engine lock or touches the live document.
use super::MAX_TIMELAPSE_FRAMES;
use super::compact::{self, Compaction, Summary};
use misa_rin_formats::timelapse::{
    TL_FLAG_KEYFRAME, TimelapseFrameEncoding, TimelapseMetaEntry, TimelapseTileDelta,
    append_encoded_frame, encode_delta_tiles_zlib, encode_full_frame_zlib, encode_meta_entry_line,
};
use std::{
    collections::VecDeque,
    fs::{File, OpenOptions},
    io::{self, Seek, SeekFrom, Write},
    path::Path,
    sync::{Mutex, OnceLock, mpsc},
    thread,
};

const MAX_PENDING: usize = 8;
const TILE_BUDGET: usize = 2 * 1024 * 1024;

pub(super) enum Image {
    Buffers {
        previous: Vec<u8>,
        current: Vec<u8>,
        width: u32,
        height: u32,
        dirty: Option<(u32, u32, u32, u32)>,
    },
    Tiles(TimelapseTileDelta),
}

pub(super) struct PendingImage {
    pub image: Image,
    pub index: u32,
    pub time_ms: u64,
    pub revision: u64,
    pub flags: u8,
}

impl PendingImage {
    fn into_buffers(self) -> Option<(Vec<u8>, Vec<u8>)> {
        match self.image {
            Image::Buffers {
                mut previous,
                current,
                width,
                dirty,
                ..
            } => {
                super::advance_reference(&current, &mut previous, width, dirty);
                Some((previous, current))
            }
            Image::Tiles(_) => None,
        }
    }

    fn encode(&self, dst: &mut Vec<u8>) -> io::Result<()> {
        let (encoding, data) = match &self.image {
            Image::Buffers { current, .. } if self.flags & TL_FLAG_KEYFRAME != 0 => (
                TimelapseFrameEncoding::FullZlibRgba,
                encode_full_frame_zlib(current),
            ),
            Image::Buffers {
                previous,
                current,
                width,
                height,
                dirty,
            } => (
                TimelapseFrameEncoding::DeltaTilesZlib,
                encode_delta_tiles_zlib(previous, current, *width, *height, *dirty)
                    .map(|(_, bytes)| bytes),
            ),
            Image::Tiles(delta) => (TimelapseFrameEncoding::DeltaTilesZlib, delta.encode_zlib()),
        };
        let payload = data.map_err(io::Error::other)?;
        append_encoded_frame(
            dst,
            self.index,
            self.time_ms,
            self.revision,
            self.flags,
            encoding,
            &payload,
        )
        .map_err(io::Error::other)
    }
}

pub(super) struct Frame {
    pub chunk: Vec<u8>,
    pub pending: PendingImage,
    pub meta: Vec<u8>,
}

impl Frame {
    // A handover may happen while later frames still have their old sequence
    // numbers. Renumber both tracks before appending, without decoding pixels.
    fn reindex(&mut self, index: u32) -> io::Result<()> {
        if self.pending.index != index {
            self.pending.index = index;
            if !self.meta.is_empty() {
                let mut entry: TimelapseMetaEntry =
                    serde_json::from_slice(&self.meta).map_err(io::Error::other)?;
                entry.frame_index = index;
                self.meta = encode_meta_entry_line(&entry).map_err(io::Error::other)?;
            }
        }
        Ok(())
    }
}

struct Files {
    frames: File,
    meta: File,
    frame_bytes: u64,
    meta_bytes: u64,
}

impl Files {
    fn open(dir: &Path) -> io::Result<Self> {
        compact::recover(dir)?;
        std::fs::create_dir_all(dir)?;
        let file = |name: &str| {
            OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(false)
                .open(dir.join(name))
        };
        let mut frames = file("frames.mrtl")?;
        let mut meta = file("meta.mrmeta")?;
        Ok(Self {
            frame_bytes: frames.seek(SeekFrom::End(0))?,
            meta_bytes: meta.seek(SeekFrom::End(0))?,
            frames,
            meta,
        })
    }

    fn append(&mut self, frame: &mut Frame) -> io::Result<u64> {
        frame.pending.encode(&mut frame.chunk)?;
        if let Err(err) = self
            .frames
            .write_all(&frame.chunk)
            .and_then(|_| self.meta.write_all(&frame.meta))
        {
            // A full disk must not leave a partial header or an orphan frame.
            let frames = self.frames.set_len(self.frame_bytes);
            self.meta.set_len(self.meta_bytes)?;
            frames?;
            return Err(err);
        }
        self.frame_bytes += frame.chunk.len() as u64;
        self.meta_bytes += frame.meta.len() as u64;
        Ok((frame.chunk.len() + frame.meta.len()) as u64)
    }
}

pub(super) struct Completion {
    pub pixels: Option<(Vec<u8>, Vec<u8>)>,
    pub written: io::Result<u64>,
    pub maintenance: Option<io::Result<Summary>>,
}

// A reader (including save via &self) must see all previous writes without
// consuming the pixel buffer needed by the next recording operation.
struct Pending {
    receive: Mutex<mpsc::Receiver<Completion>>,
    result: OnceLock<Completion>,
    revision: u64,
    flags: u8,
    bytes: usize,
    leased: bool,
}

impl Pending {
    fn completed(&self) -> Option<&Completion> {
        if self.result.get().is_none()
            && let Ok(rx) = self.receive.try_lock()
            && let Ok(done) = rx.try_recv()
        {
            let _ = self.result.set(done);
        }
        self.result.get()
    }

    fn wait(&self) -> &Completion {
        if let Some(done) = self.result.get() {
            return done;
        }
        let receive = self.receive.lock().unwrap_or_else(|p| p.into_inner());
        self.result.get_or_init(|| {
            receive.recv().unwrap_or_else(|_| Completion {
                pixels: None,
                written: Err(io::Error::other("timelapse writer stopped")),
                maintenance: None,
            })
        })
    }
}

type Job = (Frame, mpsc::SyncSender<Completion>);

pub(super) struct Recorder {
    send: Option<mpsc::SyncSender<Job>>,
    worker: Option<thread::JoinHandle<Option<io::Result<Summary>>>>,
    pending: VecDeque<Pending>,
}

impl Recorder {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let mut files = Some(Files::open(dir)?);
        let dir = dir.to_owned();
        let (send, receive) = mpsc::sync_channel::<Job>(MAX_PENDING);
        let worker = thread::Builder::new()
            .name("timelapse".into())
            .spawn(move || {
                let mut compact: Option<Compaction> = None;
                let mut next_limit = MAX_TIMELAPSE_FRAMES;
                let mut next_index = None;
                while let Ok((mut frame, reply)) = receive.recv() {
                    let written = (|| {
                        if let Some(index) = next_index {
                            frame.reindex(index)?;
                        }
                        if files.is_none() {
                            files = Some(Files::open(&dir)?);
                        }
                        files.as_mut().unwrap().append(&mut frame)
                    })();
                    let mut maintenance = None;
                    let failed = written.is_err();
                    next_index = Some(frame.pending.index + 1);
                    if failed {
                        // An incomplete append must never be published as part
                        // of a shorter, seemingly successful reconstruction.
                        compact = None;
                    } else if let Some(job) = compact.as_ref() {
                        if !job.include(frame.chunk.len(), frame.meta.len()) {
                            files.take();
                            maintenance = Some(
                                compact
                                    .take()
                                    .unwrap()
                                    .publish(&dir, Some((&frame.chunk, &frame.meta))),
                            );
                        }
                    } else if frame.pending.index as usize >= next_limit {
                        match Compaction::start(&dir, frame.pending.index as usize + 1) {
                            Ok(job) => compact = Some(job),
                            Err(err) => maintenance = Some(Err(err)),
                        }
                    }
                    if let Some(result) = &maintenance {
                        next_limit = match result {
                            Ok(summary) => {
                                next_index = Some(summary.history.frame_count(false) as u32);
                                MAX_TIMELAPSE_FRAMES
                            }
                            // Avoid a retry storm on a corrupt file or full disk.
                            Err(_) => frame.pending.index as usize + 256,
                        };
                    }
                    let pixels = frame.pending.into_buffers();
                    if reply
                        .send(Completion {
                            pixels,
                            written,
                            maintenance,
                        })
                        .is_err()
                        || failed
                    {
                        break;
                    }
                }
                drop(files);
                compact.map(|job| job.publish(&dir, None))
            })?;
        Ok(Self {
            send: Some(send),
            worker: Some(worker),
            pending: VecDeque::with_capacity(MAX_PENDING),
        })
    }

    pub fn write(&mut self, frame: Frame) -> Result<(), Frame> {
        debug_assert!(self.pending.len() < MAX_PENDING);
        let (reply, receive) = mpsc::sync_channel(1);
        let (leased, bytes) = match &frame.pending.image {
            Image::Buffers { .. } => (true, 0),
            Image::Tiles(tiles) => (false, tiles.buffer_bytes()),
        };
        let job = Pending {
            receive: Mutex::new(receive),
            result: OnceLock::new(),
            revision: frame.pending.revision,
            flags: frame.pending.flags,
            bytes: bytes.saturating_add(frame.meta.capacity()),
            leased,
        };
        self.send
            .as_ref()
            .unwrap()
            .send((frame, reply))
            .map_err(|e| e.0.0)?;
        self.pending.push_back(job);
        Ok(())
    }

    pub fn wait(&self) -> io::Result<()> {
        for job in &self.pending {
            if let Err(err) = &job.wait().written {
                return Err(io::Error::new(err.kind(), err.to_string()));
            }
        }
        Ok(())
    }

    // Frame counters already include the items still in the queue. During
    // publication rebase those few items onto the compacted history, preserving
    // their original compression flags and undo/redo order.
    fn rebase(&self, summary: &mut Summary, start: usize) {
        for job in self.pending.iter().skip(start) {
            summary.history.push(job.revision, job.flags);
            summary.since_key = if job.flags & TL_FLAG_KEYFRAME != 0 {
                1
            } else {
                summary.since_key + 1
            };
        }
    }

    pub fn counts(&self, mut counts: (i64, i64, u64), filter_undo: bool) -> (i64, i64, u64) {
        for (i, job) in self.pending.iter().enumerate() {
            let Some(done) = job.completed() else { break };
            if let Some(Ok(summary)) = &done.maintenance {
                let mut current = summary.clone();
                self.rebase(&mut current, i + 1);
                counts = (
                    current.history.frame_count(false) as i64,
                    current.history.frame_count(filter_undo) as i64,
                    current.bytes,
                );
            } else if let Ok(n) = done.written {
                counts.2 = counts.2.saturating_add(n);
            }
        }
        counts
    }

    pub fn finish(&mut self, flush: bool) -> Option<Completion> {
        // Back pressure applies to recording samples only. A dirty patch that
        // owns its pixels need not wait for an encoder or a filesystem rename.
        if !flush
            && self.pending.len() < MAX_PENDING
            && !self.pending.back()?.leased
            && self.pending.iter().map(|job| job.bytes).sum::<usize>() < TILE_BUDGET
            && self.pending.front()?.completed().is_none()
        {
            return None;
        }
        let job = self.pending.pop_front()?;
        job.wait();
        let mut result = job.result.into_inner()?;
        if let Some(Ok(summary)) = &mut result.maintenance {
            self.rebase(summary, 0);
        }
        Some(result)
    }

    pub fn append_sync(dir: &Path, mut frame: Frame) -> Completion {
        let written = Files::open(dir).and_then(|mut files| files.append(&mut frame));
        Completion {
            pixels: frame.pending.into_buffers(),
            written,
            maintenance: None,
        }
    }

    pub fn close(&mut self) -> Option<io::Result<Summary>> {
        // The completion channel has room for one reply even if nobody reads it.
        self.send.take();
        self.worker
            .take()?
            .join()
            .unwrap_or_else(|_| Some(Err(io::Error::other("录像写入线程异常退出"))))
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

#[cfg(test)]
mod recording_tests {
    use super::super::*;

    #[test]
    fn damaged_tracks_are_never_replaced_or_extended_on_resume() {
        use std::fs;
        let root = std::env::temp_dir().join(format!(
            "misa-resume-{}-{}",
            std::process::id(),
            misa_rin_formats::rin::now_micros(),
        ));
        let mut doc = LiveDocument::new("resume", 144, 86, 0xffff_ffff);
        let id = doc.id.clone();
        let mut recorder = TimelapseRuntime::new(&root, TimelapseResolution::P1080);
        recorder.ensure_doc_registered(&id, true, TimelapseResolution::P1080, true);
        recorder.capture_commit_frame(&mut doc, 0, None, None, true, 0);
        recorder.on_active_doc_switched("other");
        let f = recorder.frames_path(&id);
        let m = recorder.meta_path(&id);
        let original = fs::read(&f).unwrap();
        let meta = fs::read(&m).unwrap();
        assert!(!meta.is_empty());
        let mut invalid_image = original.clone();
        invalid_image[50] ^= 0xff;
        for data in [
            b"bad header".to_vec(),
            original[..original.len() - 3].to_vec(),
            [original.as_slice(), &[0, 1, 2]].concat(),
            invalid_image,
            vec![],
        ] {
            fs::write(&f, &data).unwrap();
            recorder.last_error.clear();
            recorder.capture_commit_frame(&mut doc, 0, None, None, true, 100);
            recorder.on_active_doc_switched("other");
            assert!(fs::read(&f).unwrap() == data);
            assert!(fs::read(&m).unwrap() == meta);
            assert!(!recorder.last_error.is_empty());
        }
        fs::remove_file(&f).unwrap();
        recorder.capture_commit_frame(&mut doc, 0, None, None, true, 110);
        assert!(!f.exists());
        assert!(fs::read(&m).unwrap() == meta);
        fs::write(&f, &original).unwrap();
        fs::remove_file(&m).unwrap();
        fs::create_dir(&m).unwrap();
        recorder.capture_commit_frame(&mut doc, 0, None, None, true, 115);
        assert!(fs::read(&f).unwrap() == original && m.is_dir());
        fs::remove_dir(&m).unwrap();
        fs::write(&m, &meta).unwrap();
        recorder.last_error.clear();
        recorder.capture_commit_frame(&mut doc, TL_FLAG_REDO, None, None, true, 120);
        recorder.on_active_doc_switched("other");
        assert!(recorder.last_error.is_empty());
        assert_eq!(
            scan_frame_stream(&fs::read(&f).unwrap()).unwrap().1.len(),
            2
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn resume_after_failed_append_recovers_unwritten_pixels_and_counts() {
        let root = std::env::temp_dir().join(format!(
            "misa-append-{}-{}",
            std::process::id(),
            misa_rin_formats::rin::now_micros(),
        ));
        let mut doc = LiveDocument::new("append", 196, 86, 0xffff_ffff);
        let id = doc.id.clone();
        let mut recorder = TimelapseRuntime::new(&root, TimelapseResolution::P1080);
        recorder.ensure_doc_registered(&id, true, TimelapseResolution::P1080, true);
        recorder.capture_commit_frame(&mut doc, 0, None, None, true, 0);
        recorder.finish_recording_writes(true);
        // Simulate an append which was queued but never reached disk.
        doc.selected_layer_mut().unwrap().pixels_mut_raw()[12] = 0xff00_0055;
        doc.mark_changed_rect(12, 0, 13, 1, true);
        doc.ensure_composite_cache_rgba();
        doc.recording_dirty_rect = None;
        recorder.docs.get_mut(&id).unwrap().total_frames = 2;
        recorder.docs.get_mut(&id).unwrap().storage_bytes += 10;
        recorder.complete_frame(super::Completion {
            pixels: None,
            written: Err(std::io::Error::other("test failure")),
            maintenance: None,
        });
        // The next mark is entirely outside the tile that failed.
        doc.selected_layer_mut().unwrap().pixels_mut_raw()[187] = 0xff00_1100;
        doc.mark_changed_rect(187, 0, 188, 1, true);
        recorder.capture_commit_frame(&mut doc, 0, Some((187, 0, 188, 1)), None, true, 110);
        let bundle = recorder.export_embedded_bundle(&id).unwrap();
        let (header, entries) = scan_frame_stream(&bundle.frames_bytes).unwrap();
        assert_eq!(entries.len(), 2);
        let last = reconstruct_frame_rgba(&bundle.frames_bytes, &header, &entries, 1).unwrap();
        assert!(last == doc.composite_cache_rgba);
        let counts = recorder.to_protocol_state(&id);
        assert_eq!(counts.total_frames, 2);
        assert_eq!(
            counts.storage_bytes as usize,
            bundle.frames_bytes.len() + bundle.meta_bytes.len()
        );
        drop(recorder);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn delayed_publication_rebases_queued_tiles_and_both_indices() {
        use super::{Completion, Frame, Image, PendingImage, Recorder, Summary};
        use std::sync::mpsc;

        // Keep all replies pending, simulating a slow rename without sleeps.
        let (send, receive) = mpsc::sync_channel(super::MAX_PENDING);
        let mut writer = Recorder {
            send: Some(send),
            worker: None,
            pending: Default::default(),
        };
        let mut replies = Vec::new();
        let mut history = TimelapseHistory::default();
        for rev in 0..4 {
            history.push(rev, 0);
        }
        for (i, (revision, flags)) in [(4, 0), (5, 0), (4, TL_FLAG_UNDO), (5, TL_FLAG_REDO)]
            .into_iter()
            .enumerate()
        {
            let index = 4900 + i as u32;
            let entry = TimelapseMetaEntry {
                frame_index: index,
                timestamp_ms: i as u64,
                history_rev: revision,
                flags,
                ..Default::default()
            };
            let frame = Frame {
                chunk: Vec::new(),
                pending: PendingImage {
                    image: Image::Tiles(TimelapseTileDelta::default()),
                    index,
                    time_ms: i as u64,
                    revision,
                    flags,
                },
                meta: encode_meta_entry_line(&entry).unwrap(),
            };
            assert!(writer.write(frame).is_ok());
            let (mut frame, reply) = receive.recv().unwrap();
            assert!(writer.finish(false).is_none());
            let fresh = 4 + i as u32;
            frame.reindex(fresh).unwrap();
            frame.pending.encode(&mut frame.chunk).unwrap();
            assert_eq!(
                TimelapseFrameIndexEntry::from_header(&frame.chunk, 0)
                    .unwrap()
                    .frame_index,
                fresh
            );
            assert_eq!(parse_meta_jsonl(&frame.meta)[0].frame_index, fresh);
            replies.push(reply);
        }
        history.push(4, 0);
        let mut next = Some(Ok(Summary {
            history,
            bytes: 700,
            since_key: 2,
        }));
        for reply in replies {
            assert!(
                reply
                    .send(Completion {
                        pixels: None,
                        written: Ok(20),
                        maintenance: next.take()
                    })
                    .is_ok()
            );
        }
        writer.wait().unwrap();
        assert_eq!(writer.counts((4904, 4902, 9999), true), (8, 6, 760));
        let summary = writer.finish(false).unwrap().maintenance.unwrap().unwrap();
        assert_eq!(summary.bytes, 700);
        assert_eq!(summary.history.frame_count(false), 8);
        assert_eq!(summary.history.frame_count(true), 6);
        assert_eq!(summary.since_key, 5);
        assert_eq!(writer.counts((8, 6, 700), true), (8, 6, 760));
        while writer.finish(true).is_some() {}
        assert!(writer.pending.is_empty());
    }

    #[test]
    fn background_diff_matches_inline_frames_and_returns_the_buffers() {
        use super::{Image, PendingImage};

        let (width, height) = (133, 97);
        let previous = vec![119; (width * height * 4) as usize];
        for (flags, dirty, changed) in [
            (TL_FLAG_KEYFRAME, None, true),
            (0, None, true),
            (0, Some((63, 31, 70, 72)), true),
            (TL_FLAG_REDO, Some((63, 31, 70, 72)), false),
        ] {
            let mut current = previous.clone();
            if changed {
                let (x0, y0, x1, y1) = dirty.unwrap_or((0, 0, width, height));
                for y in y0..y1 {
                    for x in x0..x1 {
                        let i = ((y * width + x) * 4) as usize;
                        current[i..i + 4].copy_from_slice(&[x as u8, y as u8, 0, 255]);
                    }
                }
            }
            let (encoding, payload) = if flags & TL_FLAG_KEYFRAME != 0 {
                (
                    TimelapseFrameEncoding::FullZlibRgba,
                    encode_full_frame_zlib(&current).unwrap(),
                )
            } else {
                let tiles = collect_delta_tiles(&previous, &current, width, height, dirty).unwrap();
                (
                    TimelapseFrameEncoding::DeltaTilesZlib,
                    tiles.encode_zlib().unwrap(),
                )
            };
            let mut expected = Vec::new();
            append_encoded_frame(&mut expected, 21, 4, 33, flags, encoding, &payload).unwrap();
            let image = PendingImage {
                image: Image::Buffers {
                    previous: previous.clone(),
                    current: current.clone(),
                    width,
                    height,
                    dirty,
                },
                index: 21,
                time_ms: 4,
                revision: 33,
                flags,
            };
            let mut result = Vec::new();
            image.encode(&mut result).unwrap();
            assert!(expected == result);
            let (before, after) = image.into_buffers().unwrap();
            assert!(before == current && after == current);
        }
    }

    #[test]
    fn keyframes_are_complete_on_save_switch_clear_and_drop() {
        let dir = std::env::temp_dir().join(format!(
            "misarin-record-{}-{}",
            std::process::id(),
            misa_rin_formats::rin::now_micros(),
        ));
        std::fs::create_dir(&dir).unwrap();
        let mut doc = LiveDocument::new("keyframes", 144, 86, 0xffff_ffff);
        let id = doc.id.clone();
        let mut recorder = TimelapseRuntime::new(&dir, TimelapseResolution::P1080);
        recorder.ensure_doc_registered(&id, true, TimelapseResolution::P1080, true);
        let draw = |r: &mut TimelapseRuntime, d: &mut LiveDocument, i: u32| {
            let x = (i * 71) % d.width;
            let y = (i * 37) % d.height;
            let at = (x + y * d.width) as usize;
            d.selected_layer_mut().unwrap().pixels_mut_raw()[at] = 0xff00_0011 | (i * 279);
            d.mark_changed_rect(x as i32, y as i32, x as i32 + 1, y as i32 + 1, true);
            // The native presenter has consumed the dirty rectangle already.
            d.ensure_composite_cache_rgba();
            let action = make_simple_action_event(
                misa_rin_formats::timelapse::TimelapseActionCategory::Canvas,
                "test",
                format!("frame {i}"),
                "test:frame",
            );
            r.capture_frame_internal(
                d,
                if i % 3 == 1 { TL_FLAG_MID_STROKE } else { 0 },
                None,
                Some(action),
                i % 3 != 1,
                i as u64 * 130,
            );
        };
        let verify = |r: &TimelapseRuntime, d: &LiveDocument, i: u32| {
            let bundle = r.export_embedded_bundle(&id).unwrap();
            let (header, entries) = scan_frame_stream(&bundle.frames_bytes).unwrap();
            assert_eq!(entries.len(), i as usize + 1);
            assert_eq!(parse_meta_jsonl(&bundle.meta_bytes).len(), entries.len());
            for (j, entry) in entries.iter().enumerate() {
                assert_eq!(entry.frame_index as usize, j);
                assert_eq!(entry.timestamp_ms, j as u64 * 130);
                assert_eq!(entry.flags & TL_FLAG_MID_STROKE != 0, j % 3 == 1);
                assert_eq!(entry.flags & TL_FLAG_KEYFRAME != 0, j % 60 == 0);
            }
            let picture =
                reconstruct_frame_rgba(&bundle.frames_bytes, &header, &entries, i as usize)
                    .unwrap();
            assert!(
                picture == d.composite_cache_rgba,
                "mismatched recording frame {i}"
            );
            let bytes = (bundle.frames_bytes.len() + bundle.meta_bytes.len()) as u64;
            assert_eq!(r.to_protocol_state(&id).storage_bytes as u64, bytes);
            bytes
        };
        for i in 0..=120 {
            draw(&mut recorder, &mut doc, i);
            if [0, 59, 60, 61, 119].contains(&i) {
                let bytes = verify(&recorder, &doc, i);
                // Repeated reads leave the returned buffer available to the writer.
                assert_eq!(verify(&recorder, &doc, i), bytes);
            }
        }
        assert!(recorder.recorder.is_some());
        recorder.on_active_doc_switched("other");
        let bytes = verify(&recorder, &doc, 120);
        assert_eq!(recorder.docs[&id].storage_bytes, bytes);
        for i in 121..=180 {
            draw(&mut recorder, &mut doc, i);
        }
        drop(recorder);
        let mut resumed = TimelapseRuntime::new(&dir, TimelapseResolution::P1080);
        resumed.ensure_doc_registered(&id, true, TimelapseResolution::P1080, true);
        let bytes = verify(&resumed, &doc, 180);
        assert_eq!(resumed.docs[&id].storage_bytes, bytes);
        draw(&mut resumed, &mut doc, 181);
        resumed.clear_doc(&id);
        assert!(resumed.export_embedded_bundle(&id).is_none());
        assert!(!resumed.doc_dir(&id).exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
