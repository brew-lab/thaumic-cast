//! Tries on a real computer what the tests cannot: which apps are found, that
//! each can be captured, and the mute. Contacts no speaker.
//!
//! Run it from a normal terminal on the desktop, not as administrator and not
//! over SSH or from WSL, or it sees other windows and other rights than the
//! app does.
//!
//! - `cargo run -p thaumic-capture --example this_computer` lists the apps.
//!   Only reads. Expect each open or sounding app once, by its own name, a
//!   paused one too, and an administrator's as "blocked". Then, with nothing
//!   playing in them for some minutes:
//!     1. Minimize a Store app, such as Media Player: it is still listed, by
//!        its own name.
//!     2. Move an app to another virtual desktop (Win+Tab) and go back to the
//!        first: it is still listed. So is one that uses WebView2, playing
//!        there, by its own name.
//!     3. Close a Store app: it is not listed, though Windows may keep it.
//! - `... -- listen <id> [seconds]` captures one app of that list and prints
//!   once a second how loud it is. Two at once, in two terminals, must not
//!   disturb each other. Close the app meanwhile: it must say that it exited.
//! - `... -- mute [seconds]` MUTES THIS COMPUTER, for 20 seconds unless told
//!   otherwise, and prints how the mute stands. Then:
//!     1. Switch the output meanwhile: the new one is muted, the old is not,
//!        and it says "Kept" throughout. Plug headphones in and out too.
//!     2. Press the mute key meanwhile: it says "Unmuted", and the sound stays
//!        on.
//!     3. Mute by key first: it must still be muted at the end.
//!     4. End it in the Task Manager meanwhile: the computer stays muted, and
//!        `... -- list` gives the sound back.

fn main() {
    env_logger::init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The app's own record of what it muted is left alone.
    let data = std::env::temp_dir().join("thaumic-this-computer");
    let (offer, offered) = std::sync::mpsc::channel();
    thaumic_capture::this_computer(&data, move |computer| {
        let _ = offer.send(computer);
    });
    // Fails at once where nothing will be offered: `offer` is dropped then.
    let Ok(computer) = offered.recv() else {
        eprintln!("The apps of this computer cannot be captured.");
        std::process::exit(1);
    };
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] | ["list"] => list(&computer),
        ["listen", id] => listen(&computer, id, 10),
        ["listen", id, seconds] => listen(&computer, id, seconds.parse().unwrap_or(10)),
        ["mute"] => mute(&computer, 20),
        ["mute", seconds] => mute(&computer, seconds.parse().unwrap_or(20)),
        _ => {
            eprintln!("Use: list | listen <id> [seconds] | mute [seconds]");
            std::process::exit(2);
        }
    };
    if let Err(e) = result {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use thaumic_capture::ThisComputer;
use thaumic_core::capture::{AudioSink, BufferFlags, CaptureError};
use tokio_util::sync::CancellationToken;

const SECOND: Duration = Duration::from_secs(1);

fn list(computer: &ThisComputer) -> Result<(), CaptureError> {
    // A mute that was left behind is undone by then.
    computer.output.settle()?;
    let asked = Instant::now();
    let apps = computer.apps.list()?;
    let took = asked.elapsed();
    for app in &apps {
        let title = app.window_title.as_deref().unwrap_or_default();
        let icon = app.icon.as_ref().map_or(0, String::len);
        let blocked = if app.blocked { "blocked" } else { "" };
        println!(
            "{:<28} {:<32} {:<28} icon {icon:>6} {blocked} {title}",
            app.id, app.name, app.remember_key
        );
    }
    println!("{} apps in {took:?}", apps.len());
    let asked = Instant::now();
    computer.apps.list()?;
    println!("again in {:?}", asked.elapsed());
    Ok(())
}

/// Keeps the loudest sample since it was last asked, in millionths.
#[derive(Default)]
struct Loudest(AtomicU32);

impl AudioSink for Loudest {
    fn push_audio(&self, data: &[f32], _: u32, _: u16, _: BufferFlags) {
        let loudest = data
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        self.0.fetch_max((loudest * 1e6) as u32, Ordering::Relaxed);
    }
}

fn listen(computer: &ThisComputer, id: &str, seconds: u64) -> Result<(), CaptureError> {
    let loudest = Arc::new(Loudest::default());
    // Pinned as in the app, and so is the list before it.
    computer.apps.list()?;
    let source = computer.apps.open(id)?;
    let mut handle = source.start(Arc::clone(&loudest) as _)?;
    println!("{:?}", source.format());
    let mut errors = handle.errors.take();
    for _ in 0..seconds {
        std::thread::sleep(SECOND);
        if let Some(Ok(e)) = errors.as_mut().map(|errors| errors.try_recv()) {
            return Err(e);
        }
        let peak = loudest.0.swap(0, Ordering::Relaxed);
        println!("peak {:.4}", f64::from(peak) / 1e6);
    }
    handle.stop_and_wait();
    Ok(())
}

fn mute(computer: &ThisComputer, seconds: u64) -> Result<(), CaptureError> {
    let standing = computer.output.standing();
    let period = CancellationToken::new();
    computer.output.set(true, &period)?;
    let (began, mut shown) = (Instant::now(), None);
    while began.elapsed() < SECOND * seconds as u32 {
        let now = *standing.borrow();
        if shown.replace(now) != Some(now) {
            println!("{:>5.1} s  {now:?}", began.elapsed().as_secs_f64());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    computer.output.set(false, &period)
}
