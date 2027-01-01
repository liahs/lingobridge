//! Capture threads cut utterances; one worker transcribes and translates them in order.

use crate::audio::{Capture, Source};
use crate::models;
use crate::pitch;
use crate::segment::{Piece, Segmenter, RATE};
use crate::stt::Stt;
use crate::translate::{nllb_code, Nllb};
use anyhow::Result;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Them,
    Me,
}

/// State shared between one capture thread and the worker.
#[derive(Default)]
pub struct Progress {
    /// Stream position up to which audio has been captioned.
    done: AtomicU64,
    /// A partial snapshot is waiting or being processed.
    busy: AtomicBool,
}

pub struct Utterance {
    pub side: Side,
    piece: Piece,
    progress: Arc<Progress>,
    /// `None` detects the language.
    pub spoken: Option<String>,
    pub target: String,
}

pub struct Caption {
    pub side: Side,
    pub language: String,
    pub original: String,
    pub target: String,
    /// Empty when no translation is needed or possible.
    pub translation: String,
    /// Median pitch of the voice in Hz, for choosing a similar one.
    pub pitch: Option<f32>,
}

pub enum Event {
    Status(String),
    Ready,
    Caption(Caption),
    Error(String),
    /// An utterance has been processed, with or without a caption.
    Done,
}

pub type Notify = Arc<dyn Fn(Event) + Send + Sync>;

/// Loads the models in the background and processes utterances until the sender is dropped.
pub fn start_worker(notify: Notify) -> Sender<Utterance> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        if let Err(e) = work(rx, &notify) {
            notify(Event::Error(format!("{e:#}")));
        }
    });
    tx
}

fn work(rx: Receiver<Utterance>, notify: &Notify) -> Result<()> {
    models::download(|s| notify(Event::Status(s)))?;
    notify(Event::Status("Loading models".into()));
    let threads = std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).max(1));
    let mut stt = Stt::load(&models::path(models::WHISPER), threads as i32)?;
    let nllb = Nllb::load(&models::path("nllb"), threads)?;
    // The first run compiles GPU shaders; do it before anyone is waiting.
    stt.transcribe(&[0.0; 16_000], Some("en"))?;
    notify(Event::Ready);

    // The first sentence seen in each side's last partial snapshot.
    let mut candidate: [Option<(u64, String)>; 2] = [None, None];
    for u in rx {
        let partial = u.piece.partial;
        let progress = u.progress.clone();
        match caption(&mut stt, &nllb, &u, &mut candidate[u.side as usize]) {
            Ok(Some(c)) => notify(Event::Caption(c)),
            Ok(None) => {}
            Err(e) => notify(Event::Error(format!("{e:#}"))),
        }
        if partial {
            progress.busy.store(false, Ordering::SeqCst);
        } else {
            notify(Event::Done);
        }
    }
    // The app is closing. Freeing GPU memory while the driver shuts down crashes,
    // and the system reclaims it anyway.
    std::mem::forget((stt, nllb));
    Ok(())
}

fn caption(
    stt: &mut Stt,
    nllb: &Nllb,
    u: &Utterance,
    candidate: &mut Option<(u64, String)>,
) -> Result<Option<Caption>> {
    // Leave out what an earlier partial snapshot already captioned.
    let done = u.progress.done.load(Ordering::SeqCst);
    let skip = (done.saturating_sub(u.piece.start) as usize).min(u.piece.audio.len());
    let audio = &u.piece.audio[skip..];
    if audio.len() < RATE * 3 / 10 {
        return Ok(None);
    }
    let heard = stt.transcribe(audio, u.spoken.as_deref())?;
    let (text, length) = if u.piece.partial {
        // Accept a sentence once two snapshots in a row agree on it.
        let begin = u.piece.start + skip as u64;
        let Some((sentence, length)) = heard.first_sentence else {
            return Ok(None);
        };
        let agreed = candidate
            .as_ref()
            .is_some_and(|(at, last)| *at == begin && *last == sentence);
        if !agreed || length == 0 || length >= audio.len() {
            *candidate = Some((begin, sentence));
            return Ok(None);
        }
        u.progress.done.store(begin + length as u64, Ordering::SeqCst);
        (sentence, length)
    } else {
        (heard.text, audio.len())
    };
    *candidate = None;
    if text.is_empty() {
        return Ok(None);
    }
    let translation = if heard.language != u.target && nllb_code(heard.language).is_some() {
        nllb.translate(&text, heard.language, &u.target)?
    } else {
        String::new()
    };
    Ok(Some(Caption {
        side: u.side,
        language: heard.language.to_string(),
        original: text,
        target: u.target.clone(),
        translation,
        pitch: pitch::median(&audio[..length]),
    }))
}

/// Captures one side of the conversation until dropped. With `quiet`, the original
/// sound is muted, so only the spoken translation is heard.
#[allow(clippy::too_many_arguments)]
pub fn listen(
    side: Side,
    source: &Source,
    quiet: bool,
    spoken: Option<String>,
    target: String,
    worker: Sender<Utterance>,
    speaking: Arc<AtomicBool>,
    queued: impl Fn() + Send + 'static,
    ended: impl FnOnce() + Send + 'static,
) -> Result<Capture> {
    let mut segmenter = Segmenter::new(&models::path(models::VAD))?;
    let progress = Arc::new(Progress::default());
    // Unmuted system sound includes our own spoken translations; skip those.
    let hears_us = *source == Source::SystemSound && !quiet;
    let mut blocks = 0u32;
    Capture::start(
        source,
        quiet,
        move |block| {
            blocks += 1;
            let block = if hears_us && speaking.load(Ordering::SeqCst) {
                &[]
            } else {
                block
            };
            // Once a second, and only when the last snapshot has been dealt with.
            let want = blocks % 2 == 0 && !progress.busy.load(Ordering::SeqCst);
            match segmenter.push(block, progress.done.load(Ordering::SeqCst), want) {
                Ok(Some(piece)) => {
                    if piece.partial {
                        progress.busy.store(true, Ordering::SeqCst);
                    } else {
                        queued();
                    }
                    let _ = worker.send(Utterance {
                        side,
                        piece,
                        progress: progress.clone(),
                        spoken: spoken.clone(),
                        target: target.clone(),
                    });
                }
                Ok(None) => {}
                Err(e) => eprintln!("pause detection: {e}"),
            }
        },
        ended,
    )
}
