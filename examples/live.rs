//! Headless run of the pipeline on a playing app. Usage: live <name in stream label> <seconds>

use lingobridge::pipeline::{self, Event, Side};
use lingobridge::{audio, translate::language_name};
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn main() -> anyhow::Result<()> {
    let name = std::env::args().nth(1).unwrap_or("paplay".into());
    let seconds = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(60);
    let (tx, rx) = channel();
    let worker = pipeline::start_worker(Arc::new(move |e| {
        let _ = tx.send(e);
    }));
    while !matches!(rx.recv()?, Event::Ready) {}
    println!("ready");
    let source = loop {
        match audio::apps().into_iter().find(|s| s.label().contains(&name)) {
            Some(s) => break s,
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    println!("listening to {}", source.label());
    let start = Instant::now();
    let _capture = pipeline::listen(
        Side::Them,
        &source,
        std::env::var("QUIET").is_ok(),
        None,
        "en".into(),
        worker,
        Default::default(),
        move || println!("[{:5.1}s] pause found", start.elapsed().as_secs_f64()),
        || println!("stream ended"),
    )?;
    while let Some(left) = Duration::from_secs(seconds).checked_sub(start.elapsed()) {
        match rx.recv_timeout(left) {
            Ok(Event::Caption(c)) => println!(
                "[{:5.1}s] {}: {}\n         -> {}",
                start.elapsed().as_secs_f64(),
                language_name(&c.language),
                c.original,
                c.translation
            ),
            Ok(Event::Error(e)) => println!("error: {e}"),
            _ => {}
        }
    }
    Ok(())
}
