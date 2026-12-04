//! The Windows media overlay and media keys (System Media Transport Controls).
//!
//! Windows shows the playing track in the volume flyout and on the lock screen, and routes the
//! keyboard's media keys and Bluetooth headset buttons to the app that owns the session. This
//! crate gets a session without a window by borrowing one from a `MediaPlayer` whose own command
//! handling is switched off, so the engine stays in charge of playback.
//!
//! ```no_run
//! let controls = ongaku_media::MediaControls::new(|cmd| println!("{cmd:?}")).unwrap();
//! controls.set_track(&ongaku_media::Track { title: "Night Freight", artist: "The Low Orbit", album: "Night Freight", art: None }).unwrap();
//! controls.set_playback(ongaku_media::Playback::Playing).unwrap();
//! ```

use std::sync::Arc;

use anyhow::Result;
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::Playback::MediaPlayer;
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs, SystemMediaTransportControls, SystemMediaTransportControlsButton,
    SystemMediaTransportControlsButtonPressedEventArgs, SystemMediaTransportControlsTimelineProperties,
};
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows_core::{HSTRING, Ref};

/// What the user asked for, from a media key, a headset button or the Windows overlay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Play,
    Pause,
    /// The play/pause key on keyboards that have one key for both.
    Toggle,
    Next,
    Previous,
    Stop,
    /// Seek to this many seconds (dragging the overlay's timeline).
    Seek(f64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Playback {
    Playing,
    Paused,
    Stopped,
}

/// What the overlay shows.
pub struct Track<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    /// Cover art as an encoded image (JPEG or PNG), if there is one.
    pub art: Option<&'a [u8]>,
}

pub struct MediaControls {
    _player: MediaPlayer,
    smtc: SystemMediaTransportControls,
    tokens: [i64; 2],
}

fn span(seconds: f64) -> TimeSpan {
    TimeSpan { Duration: (seconds.max(0.0) * 10_000_000.0) as i64 }
}

impl MediaControls {
    /// Registers with Windows. `on_command` is called on a Windows thread; keep it quick (send it
    /// to the player and return).
    pub fn new(on_command: impl Fn(Command) + Send + Sync + 'static) -> Result<Self> {
        // WinRT needs COM on this thread; an existing apartment of either kind is fine.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let player = MediaPlayer::new()?;
        player.CommandManager()?.SetIsEnabled(false)?;
        let smtc = player.SystemMediaTransportControls()?;
        smtc.SetIsEnabled(true)?;
        smtc.SetIsPlayEnabled(true)?;
        smtc.SetIsPauseEnabled(true)?;
        smtc.SetIsNextEnabled(true)?;
        smtc.SetIsPreviousEnabled(true)?;
        smtc.SetIsStopEnabled(true)?;
        smtc.SetPlaybackStatus(MediaPlaybackStatus::Closed)?;

        let handler: Arc<dyn Fn(Command) + Send + Sync> = Arc::new(on_command);
        let h = handler.clone();
        let buttons = smtc.ButtonPressed(&TypedEventHandler::new(
            move |_: Ref<SystemMediaTransportControls>, args: Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
                if let Some(args) = args.as_ref() {
                    let cmd = match args.Button()? {
                        SystemMediaTransportControlsButton::Play => Some(Command::Play),
                        SystemMediaTransportControlsButton::Pause => Some(Command::Pause),
                        SystemMediaTransportControlsButton::Next => Some(Command::Next),
                        SystemMediaTransportControlsButton::Previous => Some(Command::Previous),
                        SystemMediaTransportControlsButton::Stop => Some(Command::Stop),
                        _ => None,
                    };
                    if let Some(c) = cmd {
                        h(c);
                    }
                }
                Ok(())
            },
        ))?;
        let h = handler;
        let seeks = smtc.PlaybackPositionChangeRequested(&TypedEventHandler::new(
            move |_: Ref<SystemMediaTransportControls>, args: Ref<PlaybackPositionChangeRequestedEventArgs>| {
                if let Some(args) = args.as_ref() {
                    h(Command::Seek(args.RequestedPlaybackPosition()?.Duration as f64 / 10_000_000.0));
                }
                Ok(())
            },
        ))?;
        Ok(Self { _player: player, smtc, tokens: [buttons, seeks] })
    }

    /// Shows a track. Call when the audible track changes.
    pub fn set_track(&self, t: &Track) -> Result<()> {
        let up = self.smtc.DisplayUpdater()?;
        up.SetType(MediaPlaybackType::Music)?;
        let music = up.MusicProperties()?;
        music.SetTitle(&HSTRING::from(t.title))?;
        music.SetArtist(&HSTRING::from(t.artist))?;
        music.SetAlbumTitle(&HSTRING::from(t.album))?;
        match t.art {
            Some(bytes) if !bytes.is_empty() => {
                let stream = InMemoryRandomAccessStream::new()?;
                let writer = DataWriter::CreateDataWriter(&stream)?;
                writer.WriteBytes(bytes)?;
                writer.StoreAsync()?.join()?;
                writer.DetachStream()?;
                stream.Seek(0)?;
                up.SetThumbnail(&RandomAccessStreamReference::CreateFromStream(&stream)?)?;
            }
            _ => up.SetThumbnail(None)?,
        }
        up.Update()?;
        Ok(())
    }

    pub fn set_playback(&self, p: Playback) -> Result<()> {
        self.smtc.SetPlaybackStatus(match p {
            Playback::Playing => MediaPlaybackStatus::Playing,
            Playback::Paused => MediaPlaybackStatus::Paused,
            Playback::Stopped => MediaPlaybackStatus::Stopped,
        })?;
        Ok(())
    }

    /// Updates the overlay's timeline. Windows interpolates while playing, so once every few
    /// seconds (and after a seek) is enough.
    pub fn set_timeline(&self, position: f64, duration: f64) -> Result<()> {
        let tl = SystemMediaTransportControlsTimelineProperties::new()?;
        tl.SetStartTime(span(0.0))?;
        tl.SetMinSeekTime(span(0.0))?;
        tl.SetEndTime(span(duration))?;
        tl.SetMaxSeekTime(span(duration))?;
        tl.SetPosition(span(position.min(duration)))?;
        self.smtc.UpdateTimelineProperties(&tl)?;
        Ok(())
    }

    /// Clears the overlay (nothing queued).
    pub fn clear(&self) -> Result<()> {
        self.smtc.DisplayUpdater()?.ClearAll()?;
        self.smtc.SetPlaybackStatus(MediaPlaybackStatus::Closed)?;
        Ok(())
    }
}

impl Drop for MediaControls {
    fn drop(&mut self) {
        let _ = self.smtc.RemoveButtonPressed(self.tokens[0]);
        let _ = self.smtc.RemovePlaybackPositionChangeRequested(self.tokens[1]);
        let _ = self.smtc.SetIsEnabled(false);
    }
}
