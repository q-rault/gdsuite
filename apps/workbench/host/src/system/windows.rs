//! What the editor asks of Windows directly.

pub(crate) mod keyboard;

use gpui::Window;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
};
use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, GetCurrentProcess, OpenProcess, PROCESS_SUSPEND_RESUME, TerminateProcess};

/// Where the key is, whatever the layout prints on it: not known yet.
pub(crate) fn key_code() -> Option<u16> {
    None
}

pub(crate) fn discard_marked_text(_: &Window) {}

pub(crate) fn trash(file: &Path) -> io::Result<()> {
    trash::delete(file).map_err(io::Error::other)
}

/// Where the applications of this user keep their files.
pub(crate) fn support(home: &Path) -> PathBuf {
    home.join("AppData/Roaming")
}

/// Windows has no folder of this user with a shorter path than that of the settings.
pub(crate) fn short_folder() -> Option<PathBuf> {
    None
}

/// Whether nobody else can write there: only asked of a `short_folder`.
pub(crate) fn mine(_: &Path) -> bool {
    false
}

/// The projects that Godot's own list knows.
pub(crate) fn godot_projects(home: &Path) -> PathBuf {
    support(home).join("Godot/projects.cfg")
}

pub(crate) fn logs(home: &Path) -> PathBuf {
    home.join("AppData/Local/GDSuite Workbench/logs")
}

/// `C:\\…` rather than `\\\\?\\C:\\…`, which Godot does not read and nobody types.
pub(super) fn plain(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(text) if text.as_bytes().get(1) == Some(&b':') && text.len() < 260 => text.into(),
        _ => path,
    }
}

/// Whether two paths are the same file, as `Coin` and `coin`.
pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// When a file's content changed, and when it was created: seconds, nanoseconds, seconds.
pub(crate) fn changed(data: &std::fs::Metadata) -> (i64, i64, i64) {
    // Windows counts tenths of microseconds. A copy is newer than its content.
    let seconds = |time: u64| (time / 10_000_000) as i64;
    let written = data.last_write_time();
    (seconds(written), (written % 10_000_000 * 100) as i64, seconds(data.creation_time().max(written)))
}

/// Lets nobody else in this folder, but the system. The folder of the user may give rights to
/// other accounts, which a new folder takes.
pub(crate) fn only_me(folder: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
    use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, GetTokenInformation, PROTECTED_DACL_SECURITY_INFORMATION, SetFileSecurityW, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows_sys::Win32::System::Threading::OpenProcessToken;
    let checked = |done: i32| if done == 0 { Err(io::Error::last_os_error()) } else { Ok(()) };
    let wide = |text: &std::ffi::OsStr| text.encode_wide().chain([0]).collect::<Vec<u16>>();
    // SAFETY: each pointer is to a local that outlives its call, and what Windows gives is freed once.
    unsafe {
        let mut token = std::ptr::null_mut();
        checked(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token))?;
        // Aligned for TOKEN_USER, and longer than the longest account.
        let (mut user, mut length) = ([0u64; 32], 0);
        let read = checked(GetTokenInformation(token, TokenUser, user.as_mut_ptr().cast(), size_of_val(&user) as u32, &mut length));
        CloseHandle(token);
        read?;
        let mut account = std::ptr::null_mut();
        checked(ConvertSidToStringSidW((*user.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut account))?;
        let name = String::from_utf16_lossy(std::slice::from_raw_parts(account, (0..).take_while(|&at| *account.add(at) != 0).count()));
        LocalFree(account.cast());
        let rights = wide(format!("D:P(A;OICI;FA;;;{name})(A;OICI;FA;;;SY)").as_ref());
        let mut descriptor = std::ptr::null_mut();
        checked(ConvertStringSecurityDescriptorToSecurityDescriptorW(rights.as_ptr(), SDDL_REVISION_1, &mut descriptor, std::ptr::null_mut()))?;
        let set = checked(SetFileSecurityW(wide(folder.as_os_str()).as_ptr(), DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION, descriptor));
        LocalFree(descriptor);
        set
    }
}

pub(crate) fn executable(_: &std::fs::Metadata) -> bool {
    true
}

/// A program and all that it starts, to stop together. They also stop if the editor does.
pub(crate) struct Group(HANDLE);

// SAFETY: a handle belongs to the process, not to a thread.
unsafe impl Send for Group {}

impl Group {
    /// To call before the program starts.
    pub(crate) fn prepare(command: &mut Command) {
        command.creation_flags(CREATE_NO_WINDOW);
    }

    /// What the program starts before this call stays out of the group.
    pub(crate) fn of(child: &Child) -> io::Result<Self> {
        // SAFETY: a new job without a name, and the handle of a child that is still held.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err(io::Error::last_os_error());
            }
            let group = Self(job);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let set = SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32);
            if set == 0 || AssignProcessToJobObject(job, child.as_raw_handle()) == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(group)
        }
    }

    pub(crate) fn kill(&self) {
        // SAFETY: the job is open until this is dropped.
        unsafe { TerminateJobObject(self.0, 1) };
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        // SAFETY: open, and not used after this.
        unsafe { CloseHandle(self.0) };
    }
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtSuspendProcess(process: HANDLE) -> i32;
    fn NtResumeProcess(process: HANDLE) -> i32;
}

/// Stops a process where it is, or lets it go on. Whether that worked.
pub(crate) fn freeze(process: u32, frozen: bool) -> bool {
    // SAFETY: a process that the test started, opened for this only.
    unsafe {
        let handle = OpenProcess(PROCESS_SUSPEND_RESUME, 0, process);
        if handle.is_null() {
            return false;
        }
        let status = if frozen { NtSuspendProcess(handle) } else { NtResumeProcess(handle) };
        CloseHandle(handle);
        status >= 0
    }
}

/// The command that unpacks an archive into a folder: Windows's own tar reads them.
pub(crate) fn unzip(file: &Path, folder: &Path) -> Command {
    let mut command = Command::new("tar");
    command.arg("-xf").arg(file).arg("-C").arg(folder);
    command
}

/// Ends this process at once, as a crash would.
pub(crate) fn die() {
    // SAFETY: only this process.
    unsafe { TerminateProcess(GetCurrentProcess(), 1) };
}

/// The process that started this one: Windows does not keep it, and a session ends when idle.
#[cfg(feature = "testing")]
pub(crate) fn parent_id() -> u32 {
    0
}

/// The platform that draws text for an editor without a window. GPUI's headless one
/// draws none on Windows; the ordinary one shows nothing before a window opens.
#[cfg(feature = "testing")]
pub(crate) fn headless_platform() -> std::rc::Rc<dyn gpui::Platform> {
    gpui_platform::current_platform(false)
}

#[cfg(feature = "testing")]
pub(crate) fn stay_hidden() {}

#[cfg(feature = "testing")]
pub(crate) use renderer::headless_renderer;

/// GPUI has no renderer without a window on Windows. Its Direct3D renderer needs a
/// window handle, but never shows it: a hidden one is enough to draw into an image.
#[cfg(feature = "testing")]
mod renderer {
    use gpui::{DevicePixels, PlatformAtlas, PlatformHeadlessRenderer, Scene, Size, WindowBackgroundAppearance};
    use gpui_renderer_d3d11::{D3D11Renderer, D3D11Session, FontRenderingParams};
    use std::sync::Arc;
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, WINDOW_EX_STYLE, WS_POPUP};
    use windows::core::w;

    struct Hidden {
        renderer: D3D11Renderer,
        _session: D3D11Session,
    }

    pub(crate) fn headless_renderer() -> anyhow::Result<Option<Box<dyn PlatformHeadlessRenderer>>> {
        // SAFETY: a window of a class that Windows defines. It is never shown.
        let window = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WS_POPUP, 0, 0, 1, 1, None, None, None, None)? };
        let session = D3D11Session::new(true)?;
        // Plain grayscale text: the pictures must not depend on the settings of a screen.
        let fonts = FontRenderingParams { gamma_ratios: gpui::get_gamma_correction_ratios(1.8), grayscale_enhanced_contrast: 1., subpixel_enhanced_contrast: 0.5, is_bgr: false };
        let renderer = session.create_renderer(window, fonts)?;
        Ok(Some(Box::new(Hidden { renderer, _session: session })))
    }

    impl PlatformHeadlessRenderer for Hidden {
        fn render_scene_to_image(&mut self, scene: &Scene, size: Size<DevicePixels>) -> anyhow::Result<image::RgbaImage> {
            self.renderer.resize(size);
            self.renderer.render_to_image(scene, WindowBackgroundAppearance::Opaque)
        }

        /// Nothing looks at a frame that is not read back.
        fn render_scene(&mut self, _: &Scene, _: Size<DevicePixels>) -> anyhow::Result<()> {
            Ok(())
        }

        fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
            self.renderer.sprite_atlas()
        }
    }
}

/// Runs a shell script, with the shell of Git: `open.sh` ran with it too, so it is
/// on the PATH.
pub(crate) fn script(script: &std::path::Path) -> std::process::Command {
    let mut command = std::process::Command::new("sh");
    command.arg(script);
    command
}
