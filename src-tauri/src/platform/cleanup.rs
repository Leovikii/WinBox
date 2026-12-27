use super::{privileges, windows::registry_value_utf16};
use crate::{handoff, retirement::Package};
use std::{
    fs, io,
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    process::Command,
};
use windows::{
    core::{Interface, BSTR, PCWSTR},
    Win32::{
        System::{Com::CoTaskMemFree, TaskScheduler::*},
        UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
    },
};

pub fn downloads() -> io::Result<PathBuf> {
    known_folder(&FOLDERID_Downloads)
}
fn known_folder(id: &windows::core::GUID) -> io::Result<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).map_err(io::Error::other)?;
        let result = path.to_string();
        CoTaskMemFree(Some(path.0.cast()));
        result.map(PathBuf::from).map_err(io::Error::other)
    }
}

pub fn open_verified(path: &Path, size: usize, hash: &str) -> io::Result<()> {
    let mut file = fs::OpenOptions::new().read(true).share_mode(1).open(path)?;
    if file.metadata()?.len() != size as u64
        || !crate::updates::sha256_reader(&mut file)?.eq_ignore_ascii_case(hash)
    {
        return Err(io::Error::other("Downloaded installer changed"));
    }
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC,
        lpFile: PCWSTR(name.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    match unsafe { ShellExecuteExW(&mut info) } {
        Err(e) if e.code() == windows::core::HRESULT::from_win32(1223) => Ok(()),
        result => result.map_err(io::Error::other),
    }
}

pub fn uninstaller() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let setup = exe.with_file_name("uninstall.exe");
    let name = exe
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| io::Error::other("Missing program name"))?;
    let key = format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{name}");
    let entry = registry_value_utf16(&key, "UninstallString").unwrap_or_default();
    if !setup.is_file()
        || !entry.eq_ignore_ascii_case(&format!("\"{}\"", setup.display()))
        || fs::symlink_metadata(&setup)?.file_attributes() & 0x400 != 0
    {
        return Err(io::Error::other("Missing registered WinBox uninstaller"));
    }
    Ok(setup)
}

pub fn uninstall(package: Option<&Package>) -> io::Result<()> {
    if privileges::is_elevated()? {
        return Err(io::Error::other("Uninstall requires the desktop user"));
    }
    let mut command = Command::new(uninstaller()?);
    prepare()?;
    command
        .args(["/S", "/FINAL"])
        .env("WINBOX_FINAL_CLEANUP", "1")
        .env_remove("WINBOX_SIGNED_DOWNLOAD");
    if let Some(package) = package {
        command
            .env("WINBOX_SIGNED_DOWNLOAD", serde_json::to_string(package)?)
            .arg("/SINGMAN");
    }
    command.spawn()?;
    Ok(())
}

pub fn purge(identifier: &str) -> io::Result<()> {
    if privileges::is_elevated()? || std::env::var("WINBOX_FINAL_CLEANUP").as_deref() != Ok("1") {
        return Err(io::Error::other("Missing uninstall confirmation"));
    }
    uninstaller()?;
    for folder in [&FOLDERID_LocalAppData, &FOLDERID_RoamingAppData] {
        let root = known_folder(folder)?.join(identifier);
        if regular(&root)? {
            if root.join("system-proxy.json").try_exists()? {
                return Err(io::Error::other("Pending proxy recovery"));
            }
            // WebView2 may still hold cache files briefly after the UI process exits.
            for attempt in 0..=20 {
                match fs::remove_dir_all(&root) {
                    Ok(()) => break,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => break,
                    Err(error)
                        if attempt < 20 && matches!(error.raw_os_error(), Some(5 | 32 | 145)) =>
                    {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    Err(error) => return Err(error),
                }
            }
        }
    }
    Ok(())
}

const TASK: &str = "WinBoxAutostart";

// Task Scheduler takes a UTF-16 BSTR, so no temporary XML file or localized CLI
// output is involved. COM objects stay on the calling blocking worker thread.
fn with_scheduler<T>(
    action: impl FnOnce(&ITaskService) -> windows::core::Result<T>,
) -> io::Result<T> {
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED,
    };
    use windows::Win32::System::TaskScheduler::{ITaskService, TaskScheduler};
    use windows::Win32::System::Variant::VARIANT;

    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    let result = (|| unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let _apartment = Apartment;
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let empty = VARIANT::default();
        service.Connect(&empty, &empty, &empty, &empty)?;
        action(&service)
    })();
    result.map_err(|error| {
        if error.code() == windows::Win32::Foundation::E_ACCESSDENIED {
            io::Error::new(io::ErrorKind::PermissionDenied, error)
        } else {
            io::Error::other(error)
        }
    })
}

fn registered_task(
    folder: &windows::Win32::System::TaskScheduler::ITaskFolder,
    name: &str,
) -> windows::core::Result<Option<windows::Win32::System::TaskScheduler::IRegisteredTask>> {
    match unsafe { folder.GetTask(&name.into()) } {
        Ok(task) => Ok(Some(task)),
        // Only ERROR_FILE_NOT_FOUND is absence. Access/service failures stay errors.
        Err(error) if error.code() == windows::core::HRESULT::from_win32(2) => Ok(None),
        Err(error) => Err(error),
    }
}

fn legacy_action(path: &Path, args: &str, delay: &str) -> bool {
    matches!(path.components().next(), Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
        && path.is_absolute()
        && !path
            .components()
            .any(|p| matches!(p, std::path::Component::ParentDir))
        && path
            .file_name()
            .is_some_and(|s| s.eq_ignore_ascii_case("WinBox.exe"))
        && args.trim() == "-minimized"
        && delay == "PT30S"
}

fn legacy_target(definition: &ITaskDefinition) -> windows::core::Result<Option<PathBuf>> {
    unsafe {
        let actions = definition.Actions()?;
        let triggers = definition.Triggers()?;
        let mut count = 0;
        actions.Count(&mut count)?;
        if count != 1 {
            return Ok(None);
        }
        triggers.Count(&mut count)?;
        if count != 1 {
            return Ok(None);
        }
        let Ok(exec) = actions.get_Item(1)?.cast::<IExecAction>() else {
            return Ok(None);
        };
        let Ok(logon) = triggers.get_Item(1)?.cast::<ILogonTrigger>() else {
            return Ok(None);
        };
        let mut path = BSTR::new();
        let mut args = BSTR::new();
        let mut delay = BSTR::new();
        exec.Path(&mut path)?;
        exec.Arguments(&mut args)?;
        logon.Delay(&mut delay)?;
        let exe = PathBuf::from(path.to_string());
        if !legacy_action(&exe, &args.to_string(), &delay.to_string()) {
            return Ok(None);
        }
        let mut user = BSTR::new();
        let principal = definition.Principal()?;
        principal.UserId(&mut user)?;
        let mut kind = TASK_LOGON_NONE;
        let mut level = TASK_RUNLEVEL_LUA;
        principal.LogonType(&mut kind)?;
        principal.RunLevel(&mut level)?;
        if kind != TASK_LOGON_INTERACTIVE_TOKEN || level != TASK_RUNLEVEL_HIGHEST {
            return Ok(None);
        }
        if user.is_empty()
            || !privileges::current_user_matches(&user.to_string())
                .map_err(|_| windows::core::Error::from_win32())?
        {
            return Ok(None);
        }
        Ok(Some(exe))
    }
}

fn legacy_task(delete: bool) -> io::Result<Option<PathBuf>> {
    with_scheduler(|service| unsafe {
        let folder = service.GetFolder(&"\\".into())?;
        let Some(task) = registered_task(&folder, TASK)? else {
            return Ok(None);
        };
        let Some(exe) = legacy_target(&task.Definition()?)? else {
            return Ok(None);
        };
        if delete {
            folder.DeleteTask(&TASK.into(), 0)?;
            if registered_task(&folder, TASK)?.is_some() {
                return Err(windows::core::Error::from(
                    windows::Win32::Foundation::E_FAIL,
                ));
            }
        }
        Ok(Some(exe))
    })
}

pub fn remove_task() -> io::Result<()> {
    legacy_task(true).map(|_| ())
}

fn prepare() -> io::Result<()> {
    let current = std::env::current_exe()?;
    let legacy = match legacy_task(false) {
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            handoff::connect(handoff::Action::RemoveTask)?;
            return Ok(());
        }
        result => result?,
    };
    if let Some(exe) = &legacy {
        if let Err(error) = remove_task() {
            if error.kind() != io::ErrorKind::PermissionDenied {
                return Err(error);
            }
            handoff::connect(handoff::Action::RemoveTask)?;
        }
        clean_portable(exe, &current)?;
        if legacy_task(false)?.is_some() {
            return Err(io::Error::other("Startup task is still present"));
        }
    }
    Ok(())
}

fn regular(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_attributes() & 0x400 != 0 => {
            Err(io::Error::other("Reparse point in legacy WinBox data"))
        }
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

// Only follow a verified task to the old portable layout. Never remove its parent directory.
fn clean_portable(exe: &Path, current: &Path) -> io::Result<()> {
    let Some(dir) = exe.parent() else {
        return Ok(());
    };
    let data = dir.join("data");
    let config = data.join("config");
    for path in config.ancestors() {
        if !regular(path)? {
            return Ok(());
        }
    }
    let state = config.join("state.json");
    let profiles = config.join("profiles.json");
    if !regular(&state)? || !regular(&profiles)? {
        return Ok(());
    }
    let json: serde_json::Value = serde_json::from_slice(&fs::read(&state)?)?;
    if !json["tun_mode"].is_boolean()
        || !json["sys_proxy"].is_boolean()
        || !json["active_id"].is_string()
    {
        return Ok(());
    }
    let list: Option<Vec<crate::models::Profile>> = serde_json::from_slice(&fs::read(&profiles)?)?;
    let paths = crate::paths::AppPaths::from_data_dir(&data);
    let mut files = vec![
        paths.app_log.clone(),
        paths.kernel_log.clone(),
        paths.core_dir.join("config.json"),
        paths.core_dir.join("sing-box.exe"),
        paths.settings_file(),
        paths.overrides_dir.join("tun.json"),
        paths.overrides_dir.join("mixed.json"),
        dir.join("WinBox.old.exe"),
    ];
    for profile in list.unwrap_or_default() {
        files.push(paths.profile_file(&profile.id)?);
    }
    if !exe.as_os_str().eq_ignore_ascii_case(current.as_os_str())
        && !dir.join("uninstall.exe").exists()
    {
        files.push(exe.to_owned());
    }
    files.extend([profiles, state]);
    for path in [&paths.core_dir, &paths.profiles_dir, &paths.overrides_dir] {
        regular(path)?;
    }
    for path in &files {
        regular(path)?;
    }
    for path in files {
        if regular(&path)? {
            fs::remove_file(path)?;
        }
    }
    for path in [
        &paths.core_dir,
        &paths.profiles_dir,
        &paths.overrides_dir,
        &config,
        &data,
    ] {
        match fs::remove_dir(path) {
            Err(e)
                if !matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty
                ) =>
            {
                return Err(e)
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Windows Task Scheduler, in-memory definition only"]
    fn task_requires_matching_windows_account_and_single_action() {
        with_scheduler(|service| unsafe {
            let task = service.NewTask(0)?;
            let principal = task.Principal()?;
            let user = format!(
                "{}\\{}",
                std::env::var("USERDOMAIN").unwrap(),
                std::env::var("USERNAME").unwrap()
            );
            principal.SetUserId(&user.as_str().into())?;
            principal.SetRunLevel(TASK_RUNLEVEL_HIGHEST)?;
            principal.SetLogonType(TASK_LOGON_INTERACTIVE_TOKEN)?;
            let trigger: ILogonTrigger = task.Triggers()?.Create(TASK_TRIGGER_LOGON)?.cast()?;
            trigger.SetDelay(&"PT30S".into())?;
            let action: IExecAction = task.Actions()?.Create(TASK_ACTION_EXEC)?.cast()?;
            action.SetPath(&r"C:\test\WinBox.exe".into())?;
            action.SetArguments(&"-minimized".into())?;
            assert_eq!(
                legacy_target(&task)?,
                Some(PathBuf::from(r"C:\test\WinBox.exe"))
            );
            principal.SetUserId(&"S-1-5-18".into())?;
            assert_eq!(legacy_target(&task)?, None);
            principal.SetUserId(&user.as_str().into())?;
            task.Actions()?.Create(TASK_ACTION_EXEC)?;
            assert_eq!(legacy_target(&task)?, None);
            Ok(())
        })
        .unwrap()
    }

    #[test]
    fn task_requires_old_logon_action() {
        let exe = Path::new(r"C:\Users\user\WinBox.exe");
        assert!(legacy_action(exe, "-minimized", "PT30S"));
        assert!(!legacy_action(exe, "-other", "PT30S"));
        assert!(!legacy_action(exe, "-minimized", "PT5S"));
        assert!(!legacy_action(
            Path::new("WinBox.exe"),
            "-minimized",
            "PT30S"
        ));
        assert!(!legacy_action(
            Path::new(r"C:\sing-man.exe"),
            "-minimized",
            "PT30S"
        ));
    }

    #[test]
    fn legacy_cleanup_leaves_shared_files_and_ignores_untrusted_profile_paths() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let exe = root.join("WinBox.exe");
        let paths = crate::paths::AppPaths::from_data_dir(root.join("data"));
        fs::create_dir_all(&paths.config_dir).unwrap();
        fs::create_dir_all(&paths.profiles_dir).unwrap();
        let kept = paths.profiles_dir.join("personal.json");
        fs::write(&exe, "").unwrap();
        fs::write(&kept, "").unwrap();
        fs::write(
            paths.state_file(),
            r#"{"active_id":"one","tun_mode":false,"sys_proxy":true}"#,
        )
        .unwrap();
        fs::write(paths.profiles_file(), r#"[{"id":"../personal"}]"#).unwrap();
        assert!(clean_portable(&exe, &exe).is_err());
        assert!(paths.state_file().exists());
        fs::write(
            paths.profiles_file(),
            r#"[{"id":"one","path":"personal.json"}]"#,
        )
        .unwrap();
        let profile = paths.profile_file("one").unwrap();
        fs::write(&profile, "").unwrap();
        clean_portable(&exe, &exe).unwrap();
        assert!(kept.exists() && exe.exists() && !profile.exists() && !paths.config_dir.exists());
        clean_portable(&exe, &exe).unwrap();
        fs::remove_dir_all(root).unwrap();
    }
}
