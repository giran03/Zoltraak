//! When an automatic update may restart the app: the user has been away from
//! the computer for a while and nothing is transferring or converting.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Manager};
use zoltraak_core::{
    DeliveryState, DiscordService, DownloadState, MusicJobState, MusicManager, RemuxJobState,
    RemuxManager, Supervisor, VideoJobState, VideoManager,
};

const IDLE_AFTER: Duration = Duration::from_secs(10 * 60);

/// Work that runs after a download is already listed as finished, such as
/// unpacking an archive. No job list shows it.
static FINISHING: AtomicUsize = AtomicUsize::new(0);

/// Marks such work as running until dropped.
pub struct Finishing(());

impl Finishing {
    pub fn begin() -> Self {
        FINISHING.fetch_add(1, Ordering::SeqCst);
        Self(())
    }
}

impl Drop for Finishing {
    fn drop(&mut self) {
        FINISHING.fetch_sub(1, Ordering::SeqCst);
    }
}

fn may_install(user_idle: Option<Duration>, busy: bool) -> bool {
    !busy && user_idle.is_some_and(|idle| idle >= IDLE_AFTER)
}

/// Time since the last keyboard or mouse input. Unknown means never idle.
#[cfg(windows)]
fn user_idle() -> Option<Duration> {
    use windows_sys::Win32::{
        System::SystemInformation::GetTickCount,
        UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
    };
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `info` is a correctly sized, writable LASTINPUTINFO.
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return None;
    }
    let millis = unsafe { GetTickCount() }.wrapping_sub(info.dwTime);
    Some(Duration::from_millis(millis.into()))
}

#[cfg(not(windows))]
fn user_idle() -> Option<Duration> {
    None
}

/// Whether any job would be interrupted by a restart. Anything that cannot be
/// read counts as busy.
async fn busy(app: &AppHandle) -> bool {
    if FINISHING.load(Ordering::SeqCst) > 0 {
        return true;
    }
    let (Some(downloads), Some(video), Some(music), Some(remux), Some(discord)) = (
        app.try_state::<Supervisor>(),
        app.try_state::<VideoManager>(),
        app.try_state::<MusicManager>(),
        app.try_state::<RemuxManager>(),
        app.try_state::<DiscordService>(),
    ) else {
        return true;
    };
    let Ok(rows) = downloads.snapshot().await else {
        return true;
    };
    let Ok(deliveries) = discord.deliveries(200).await else {
        return true;
    };
    rows.iter()
        .any(|row| matches!(row.state, DownloadState::Waiting | DownloadState::Downloading))
        || video.list().await.iter().any(|job| {
            matches!(job.state, VideoJobState::Downloading | VideoJobState::Merging)
        })
        || music.list().await.iter().any(|job| {
            matches!(
                job.state,
                MusicJobState::Queued
                    | MusicJobState::Resolving
                    | MusicJobState::Downloading
                    | MusicJobState::Converting
            )
        })
        || remux.list().await.iter().any(|job| {
            matches!(
                job.state,
                RemuxJobState::Queued | RemuxJobState::Probing | RemuxJobState::Running
            )
        })
        || deliveries.iter().any(|delivery| {
            matches!(
                delivery.state,
                DeliveryState::Pending | DeliveryState::Preparing | DeliveryState::Uploading
            )
        })
}

pub async fn is_idle(app: &AppHandle) -> bool {
    let idle = user_idle();
    // Skip the job reads while the user is around.
    may_install(idle, false) && may_install(idle, busy(app).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_only_after_ten_quiet_minutes_with_nothing_running() {
        assert!(may_install(Some(IDLE_AFTER), false));
        assert!(!may_install(Some(IDLE_AFTER), true));
        assert!(!may_install(Some(IDLE_AFTER - Duration::from_secs(1)), false));
        assert!(!may_install(None, false));
    }
}
