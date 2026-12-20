//! The compressor reads committed byte ranges, never a moving EOF. The
//! recorder remains the only writer to the live pair and the only publisher.
use super::*;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Read};
use std::sync::{Arc, Mutex};
use std::thread;

const TRACKS: [&str; 2] = ["frames.mrtl", "meta.mrmeta"];

// Doc keys contain no dots. These directories are siblings on the same volume.
fn discard_pair(dir: &Path) -> io::Result<()> {
    for name in TRACKS {
        if let Err(err) = fs::remove_file(dir.join(name))
            && err.kind() != io::ErrorKind::NotFound
        {
            return Err(err);
        }
    }
    match fs::remove_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        r => r,
    }
}

/// A crash can interrupt publication between its two directory renames.
/// Before opening either track, restore the last complete pair in that case.
pub(in super::super) fn recover(dir: &Path) -> io::Result<()> {
    let old = dir.with_extension("previous");
    if !dir.try_exists()? && old.try_exists()? {
        fs::rename(old, dir)?;
    }
    Ok(())
}

pub(in super::super) fn clear(dir: &Path) -> io::Result<()> {
    // Never allow an interrupted handover to resurrect an explicitly
    // cleared recording on the next launch.
    discard_pair(&dir.with_extension("previous"))?;
    discard_pair(&dir.with_extension("next"))?;
    discard_pair(dir)
}

#[derive(Clone, Copy, PartialEq)]
struct End {
    frames: u64,
    meta: u64,
    count: usize,
}

struct Stage {
    rewrite: Rewrite,
    frames: BufWriter<File>,
    meta: BufWriter<File>,
}

impl Stage {
    fn build(dir: &Path, end: &Mutex<Option<End>>, prefix: usize) -> io::Result<Self> {
        let next = dir.with_extension("next");
        discard_pair(&next)?;
        fs::create_dir(&next)?;
        let mut frames = BufReader::new(File::open(dir.join(TRACKS[0]))?);
        let mut meta = BufReader::new(File::open(dir.join(TRACKS[1]))?);
        let mut out = BufWriter::new(File::create_new(next.join(TRACKS[0]))?);
        let mut header = [0; TIMELAPSE_HEADER_SIZE];
        frames.read_exact(&mut header)?;
        let mut stage = Self {
            rewrite: Rewrite::new(&header, prefix, &mut out)?,
            frames: out,
            meta: BufWriter::new(File::create_new(next.join(TRACKS[1]))?),
        };
        let mut done = End {
            frames: header.len() as u64,
            meta: 0,
            count: 0,
        };
        let mut payload = Vec::new();
        let mut line = Vec::new();
        loop {
            let goal = end.lock().unwrap().unwrap();
            let mut src = frames
                .by_ref()
                .take(goal.frames.saturating_sub(done.frames));
            for _ in done.count..goal.count {
                let mut hdr = [0; TIMELAPSE_FRAME_HEADER_SIZE];
                src.read_exact(&mut hdr)?;
                let entry = TimelapseFrameIndexEntry::from_header(&hdr, 0)
                    .ok_or_else(|| invalid("录像帧头无效"))?;
                if entry.payload_len as u64 > src.limit() {
                    return Err(invalid("录像帧数据不完整"));
                }
                payload.resize(entry.payload_len as usize, 0);
                src.read_exact(&mut payload)?;
                stage.rewrite.frame(entry, &payload, &mut stage.frames)?;
            }
            if src.limit() != 0 {
                return Err(invalid("录像帧流与已提交长度不符"));
            }
            let mut lines = meta.by_ref().take(goal.meta.saturating_sub(done.meta));
            while lines.limit() > 0 {
                line.clear();
                if lines.read_until(b'\n', &mut line)? == 0
                    || !stage.rewrite.metadata(&line, &mut stage.meta)?
                {
                    return Err(invalid("录像元数据与帧序号不符"));
                }
            }
            stage.frames.flush()?;
            stage.meta.flush()?;
            // Drop full-size buffers on this thread. Later records are an
            // encoded suffix and require neither decoding nor a full copy.
            stage.rewrite.previous = Vec::new();
            stage.rewrite.current = Vec::new();
            done = goal;
            let mut published = end.lock().unwrap();
            if *published == Some(goal) {
                *published = None;
                return Ok(stage);
            }
        }
    }

    // The job completed before the most recent append was announced. Include
    // exactly that one sample, directly from the encoder's original buffers.
    fn last(&mut self, chunk: &[u8], meta: &[u8]) -> io::Result<()> {
        let entry = TimelapseFrameIndexEntry::from_header(chunk, 0)
            .ok_or_else(|| invalid("录像尾帧无效"))?;
        self.rewrite.frame(
            entry,
            &chunk[TIMELAPSE_FRAME_HEADER_SIZE..],
            &mut self.frames,
        )?;
        if !self.rewrite.metadata(meta, &mut self.meta)? {
            return Err(invalid("录像尾帧元数据无效"));
        }
        Ok(())
    }

    fn install(self, dir: &Path) -> io::Result<Summary> {
        let Self {
            frames,
            meta,
            rewrite,
        } = self;
        drop(frames.into_inner().map_err(|e| e.into_error())?);
        drop(meta.into_inner().map_err(|e| e.into_error())?);
        let next = dir.with_extension("next");
        let old = dir.with_extension("previous");
        discard_pair(&old)?;
        fs::rename(dir, &old)?;
        if let Err(err) = fs::rename(&next, dir) {
            recover(dir)?;
            return Err(err);
        }
        // The new pair is already authoritative. Leftovers are safe to
        // remove at the next publication if a file is temporarily in use.
        let _ = discard_pair(&old);
        Ok(rewrite.summary)
    }
}

pub(in super::super) struct Compaction {
    end: Arc<Mutex<Option<End>>>,
    thread: Option<thread::JoinHandle<io::Result<Stage>>>,
}

impl Compaction {
    pub fn start(dir: &Path, count: usize) -> io::Result<Self> {
        let end = Arc::new(Mutex::new(Some(End {
            frames: fs::metadata(dir.join(TRACKS[0]))?.len(),
            meta: fs::metadata(dir.join(TRACKS[1]))?.len(),
            count,
        })));
        let worker_end = Arc::clone(&end);
        let dir = dir.to_owned();
        let thread = thread::Builder::new()
            .name("timelapse-compact".into())
            .spawn(move || Stage::build(&dir, &worker_end, count))?;
        Ok(Self {
            end,
            thread: Some(thread),
        })
    }

    // Only counters cross this lock. No file I/O, encoding or decoding.
    pub fn include(&self, frame_bytes: usize, meta_bytes: usize) -> bool {
        let mut end = self.end.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(committed) = end.as_mut()
            && !self.thread.as_ref().unwrap().is_finished()
        {
            committed.frames += frame_bytes as u64;
            committed.meta += meta_bytes as u64;
            committed.count += 1;
            return true;
        }
        false
    }

    pub fn publish(mut self, dir: &Path, last: Option<(&[u8], &[u8])>) -> io::Result<Summary> {
        let mut stage = self
            .thread
            .take()
            .unwrap()
            .join()
            .map_err(|_| io::Error::other("录像整理线程意外退出"))??;
        if let Some((chunk, meta)) = last {
            stage.last(chunk, meta)?;
        }
        stage.install(dir)
    }
}

impl Drop for Compaction {
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
