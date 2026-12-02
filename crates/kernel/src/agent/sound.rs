//! Non-blocking notification sound effects for agent milestones
//! (completion, approval prompts, and errors).

use crate::state::Editor;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentSound {
    Completed,
    Approval,
    Error,
}

/// Whether notification sounds are enabled in editor options (default: true).
pub fn enabled(ed: &Editor) -> bool {
    ed.options
        .get("agent.sound")
        .map(|v| !v.eq_ignore_ascii_case("false") && v != "0" && !v.eq_ignore_ascii_case("off"))
        .unwrap_or(true)
}

/// Play a subtle native system sound on a detached child process when enabled.
/// Silent in unit tests so test runs never chime.
pub fn play(ed: &Editor, sound: AgentSound) {
    if cfg!(test) || !enabled(ed) {
        return;
    }
    spawn_system_sound(sound);
}

#[cfg(target_os = "macos")]
fn spawn_system_sound(sound: AgentSound) {
    let path = match sound {
        AgentSound::Completed => "/System/Library/Sounds/Glass.aiff",
        AgentSound::Approval => "/System/Library/Sounds/Ping.aiff",
        AgentSound::Error => "/System/Library/Sounds/Basso.aiff",
    };
    let _ = std::process::Command::new("afplay")
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

#[cfg(target_os = "linux")]
fn spawn_system_sound(sound: AgentSound) {
    let (id, file) = match sound {
        AgentSound::Completed => (
            "complete",
            "/usr/share/sounds/freedesktop/stereo/complete.oga",
        ),
        AgentSound::Approval => ("bell", "/usr/share/sounds/freedesktop/stereo/bell.oga"),
        AgentSound::Error => (
            "dialog-error",
            "/usr/share/sounds/freedesktop/stereo/dialog-error.oga",
        ),
    };
    if std::process::Command::new("canberra-gtk-play")
        .args(["-i", id])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .is_ok()
    {
        return;
    }
    let _ = std::process::Command::new("paplay")
        .arg(file)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

#[cfg(target_os = "windows")]
fn spawn_system_sound(sound: AgentSound) {
    let kind = match sound {
        AgentSound::Completed => "Asterisk",
        AgentSound::Approval => "Exclamation",
        AgentSound::Error => "Hand",
    };
    let cmd = format!("[System.Media.SystemSounds]::{kind}.Play()");
    let _ = std::process::Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &cmd])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
fn spawn_system_sound(_sound: AgentSound) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_option_defaults_on_and_respects_disable() {
        let mut ed = Editor::new(Box::new(crate::storage::disk::DiskFileSystem::new()));
        assert!(enabled(&ed));
        ed.options.insert("agent.sound".into(), "false".into());
        assert!(!enabled(&ed));
        ed.options.insert("agent.sound".into(), "true".into());
        assert!(enabled(&ed));
    }
}
