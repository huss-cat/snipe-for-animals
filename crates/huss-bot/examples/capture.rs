use huss_bot::roblox::Roblox;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::{SystemTime, UNIX_EPOCH};
use wda_core::win::hooks::{self, InputEvent};
use wda_core::{Error, Result};

const F7_VK: u32 = 0x76;

fn capture(directory: &Path) -> Result<PathBuf> {
    let roblox = Roblox::find()?;
    let frame = roblox.grab()?;
    let client = roblox.client()?;
    if i64::from(frame.width) != i64::from(client.width)
        || i64::from(frame.height) != i64::from(client.height)
    {
        return Err(Error::new(
            "part of the Roblox client is off screen; move it fully on screen",
        ));
    }
    let taken = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let path = directory.join(format!("{}x{}-{taken}.png", frame.width, frame.height));
    frame.save(&path)?;
    Ok(path)
}

fn main() -> Result<()> {
    let directory = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or_else(|| Error::new("usage: capture <output directory>"))?,
    );
    std::fs::create_dir_all(&directory)?;
    let (sender, presses) = mpsc::channel();
    hooks::start(Arc::new(move |event| {
        if let InputEvent::Key {
            down: true,
            vk: F7_VK,
            injected: false,
            ..
        } = event
        {
            let _ = sender.send(());
        }
    }))?;
    println!(
        "Press F7 to save the Roblox client frame to {}",
        directory.display()
    );
    for () in presses {
        match capture(&directory) {
            Ok(path) => println!("saved {}", path.display()),
            Err(error) => eprintln!("not saved: {error}"),
        }
    }
    Ok(())
}
