use crate::{
    commands,
    handoff::{self, Action},
    platform::{cleanup, privileges},
    runtime::RuntimeState,
    storage::Storage,
};
use ring::signature::{UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::Path,
    sync::Mutex,
};
use tauri::{ipc::Channel, AppHandle, State};
use tokio::sync::oneshot;

// Raw Ed25519 key from Sing Man internal/apprelease/release-public.pem.
const KEY: [u8; 32] = [
    106, 209, 158, 244, 124, 2, 155, 36, 137, 167, 42, 161, 164, 125, 189, 35, 14, 111, 134, 38,
    151, 216, 242, 177, 62, 218, 160, 125, 8, 197, 8, 114,
];
const MAX_SIZE: usize = 64 << 20;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Package {
    manifest: String,
    signature: Vec<u8>,
    copy: u16,
}

struct Verified<'a> {
    asset: &'a str,
    hash: &'a str,
    size: usize,
}

impl Package {
    fn verify(&self, key: &[u8], expected: Option<&str>) -> Option<Verified<'_>> {
        UnparsedPublicKey::new(&ED25519, key)
            .verify(self.manifest.as_bytes(), &self.signature)
            .ok()?;
        let mut fields = self.manifest.split_whitespace();
        let version = fields.next()?;
        let parsed = semver::Version::parse(version).ok()?;
        if !parsed.pre.is_empty()
            || !parsed.build.is_empty()
            || [parsed.major, parsed.minor, parsed.patch]
                .into_iter()
                .any(|n| n > 65535)
            || expected.is_some_and(|tag| tag != format!("v{version}"))
            || fields.next()? != "x64"
        {
            return None;
        }
        let asset = fields.next()?;
        let hash = fields.next()?;
        let size = fields.next()?.parse().ok()?;
        if fields.next().is_some()
            || asset != format!("sing-man-windows-x64-{version}-setup.exe")
            || hash.len() != 64
            || !hash.bytes().all(|b| b.is_ascii_hexdigit())
            || !(1..=MAX_SIZE).contains(&size)
        {
            return None;
        }
        Some(Verified { asset, hash, size })
    }
}

fn filename(asset: &str, copy: u16) -> String {
    if copy == 0 {
        asset.to_owned()
    } else {
        format!("{} ({copy}).exe", asset.trim_end_matches(".exe"))
    }
}

fn save(dir: &Path, asset: &str, bytes: &[u8]) -> io::Result<u16> {
    for copy in 0..=999 {
        let path = dir.join(filename(asset, copy));
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        if let Err(e) = file.write_all(bytes).and_then(|_| file.sync_all()) {
            drop(file);
            let _ = fs::remove_file(path);
            return Err(e);
        }
        return Ok(copy);
    }
    Err(io::Error::other("Too many downloads"))
}

async fn download(
    storage: &Storage,
    progress: &Channel<u8>,
) -> Result<(Package, Vec<u8>), &'static str> {
    let tag = commands::sing_man_release().await.map_err(|_| "release")?;
    let version =
        semver::Version::parse(tag.strip_prefix('v').ok_or("release")?).map_err(|_| "release")?;
    if !version.pre.is_empty() || !version.build.is_empty() {
        return Err("release");
    }
    let base = format!("releases/{tag}/sing-man-windows-x64-setup.exe.manifest");
    let package = Package {
        manifest: String::from_utf8(
            commands::sing_man_metadata(&base, 4096)
                .await
                .map_err(|_| "metadata")?,
        )
        .map_err(|_| "metadata")?,
        signature: commands::sing_man_metadata(&format!("{base}.ed25519"), 64)
            .await
            .map_err(|_| "signature")?,
        copy: 0,
    };
    let verified = package.verify(&KEY, Some(&tag)).ok_or("verify")?;
    let mut url = format!(
        "https://github.com/Leovikii/sing-man/releases/download/{tag}/{}",
        verified.asset
    );
    if let Ok(snapshot) = storage.load() {
        if snapshot.settings.mirror_enabled {
            url =
                commands::mirrored_url(&snapshot.settings.mirror, &url).map_err(|_| "download")?;
        }
    }
    let mut last = 0;
    let bytes = commands::fetch_bytes(&url, verified.size, |n| {
        let percent = (n * 99 / verified.size) as u8;
        if percent != last {
            last = percent;
            let _ = progress.send(percent);
        }
    })
    .await
    .map_err(|_| "download")?;
    if bytes.len() != verified.size
        || !format!("{:x}", Sha256::digest(&bytes)).eq_ignore_ascii_case(verified.hash)
    {
        return Err("digest");
    }
    Ok((package, bytes))
}

pub fn open_download() -> io::Result<()> {
    let raw = std::env::var("WINBOX_SIGNED_DOWNLOAD").map_err(io::Error::other)?;
    let package: Package = serde_json::from_str(&raw)?;
    let verified = package
        .verify(&KEY, None)
        .ok_or_else(|| io::Error::other("Bad signature"))?;
    let path = cleanup::downloads()?.join(filename(verified.asset, package.copy));
    cleanup::open_verified(&path, verified.size, verified.hash)
}

#[derive(Default)]
pub struct Retirement {
    active: tokio::sync::Mutex<()>,
    cancel: Mutex<Option<oneshot::Sender<()>>>,
}

#[tauri::command]
pub fn cancel_sing_man_download(state: State<'_, Retirement>) {
    if let Some(cancel) = state.cancel.lock().unwrap().take() {
        let _ = cancel.send(());
    }
}

#[tauri::command]
pub async fn uninstall_winbox(
    app: AppHandle,
    state: State<'_, Retirement>,
    runtime: State<'_, RuntimeState>,
    storage: State<'_, Storage>,
    download: bool,
    progress: Channel<u8>,
) -> Result<(), &'static str> {
    let _active = state.active.try_lock().map_err(|_| "cleanup")?;
    cleanup::uninstaller().map_err(|_| "install")?;
    let (send, mut cancel) = oneshot::channel();
    *state.cancel.lock().unwrap() = Some(send);
    let work = async {
        let operation = runtime.operation().await;
        if runtime.is_exiting() {
            return Err("cancelled");
        }
        let result = if download {
            Some(self::download(&storage, &progress).await?)
        } else {
            None
        };
        Ok((operation, result))
    };
    let result = tokio::select! {
        biased;
        _=runtime.cancelled()=>Err("cancelled"),
        _=&mut cancel=>Err("cancelled"),
        result=work=>result
    };
    state.cancel.lock().unwrap().take();
    let (_operation, downloaded) = result?;
    if cancel.try_recv().is_ok() || runtime.is_exiting() {
        return Err("cancelled");
    }
    progress.send(100).map_err(|_| "cancelled")?;
    let package = if let Some((mut package, bytes)) = downloaded {
        let verified = package.verify(&KEY, None).ok_or("download")?;
        let dir = cleanup::downloads().map_err(|_| "download")?;
        let copy = save(&dir, verified.asset, &bytes).map_err(|_| "download")?;
        let path = dir.join(filename(verified.asset, copy));
        crate::updates::verify_sha256(&path, verified.hash).map_err(|_| "digest")?;
        package.copy = copy;
        Some(package)
    } else {
        None
    };
    if commands::stop_core_impl(&app, &runtime)
        .await
        .starts_with("Error")
    {
        return Err("cleanup");
    }
    tauri::async_runtime::spawn_blocking(move || -> io::Result<()> {
        let admin = privileges::is_elevated()?;
        if admin {
            handoff::connect(Action::Uninstall { package })?;
        } else {
            cleanup::uninstall(package.as_ref())?;
        }
        Ok(())
    })
    .await
    .map_err(|_| "cleanup")?
    .map_err(|_| "cleanup")?;
    runtime.request_exit();
    runtime.finish_exit();
    app.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    #[test]
    fn signed_metadata_binds_windows_asset_version_and_size() {
        let key = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let public = key.public_key().as_ref();
        let manifest = format!(
            "0.1.1 x64 sing-man-windows-x64-0.1.1-setup.exe {} 42\n",
            "b".repeat(64)
        );
        let sign = |manifest: String| Package {
            signature: key.sign(manifest.as_bytes()).as_ref().to_vec(),
            manifest,
            copy: 0,
        };
        let mut valid = sign(manifest.clone());
        assert_eq!(valid.verify(public, Some("v0.1.1")).unwrap().size, 42);
        assert!(valid.verify(public, Some("v0.1.2")).is_none());
        assert!(valid.verify(&KEY, None).is_none());
        valid.manifest.push(' ');
        assert!(valid.verify(public, None).is_none());
        for bad in ["0.1.1-beta.1", "0.1.1+build", "65536.0.0"] {
            assert!(sign(manifest.replace("0.1.1", bad))
                .verify(public, None)
                .is_none());
        }
        for (from, to) in [
            (" x64 ", " arm64 "),
            ("windows", "linux"),
            ("sing-man", "../sing-man"),
            ("42", "0"),
            ("42", "67108865"),
            ("bbb", "bgb"),
        ] {
            assert!(sign(manifest.replace(from, to))
                .verify(public, None)
                .is_none());
        }
    }

    #[test]
    fn download_never_overwrites_and_refuses_replaced_executable() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&dir).unwrap();
        let asset = "test.exe";
        assert_eq!(save(&dir, asset, b"old").unwrap(), 0);
        assert_eq!(save(&dir, asset, b"new").unwrap(), 1);
        assert_eq!(fs::read(dir.join(asset)).unwrap(), b"old");
        let file = dir.join(filename(asset, 1));
        assert!(
            cleanup::open_verified(&file, 3, &format!("{:x}", Sha256::digest(b"old"))).is_err()
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    #[ignore = "downloads the official Sing Man package into memory, never executes it"]
    async fn real_sing_man_release() {
        let paths = crate::paths::AppPaths::from_data_dir(
            std::env::temp_dir().join(uuid::Uuid::new_v4().to_string()),
        );
        let storage = Storage::new(paths);
        let channel = Channel::new(|_| Ok(()));
        let (package, bytes) = download(&storage, &channel)
            .await
            .expect("verified public release");
        assert_eq!(bytes.get(..2), Some(&b"MZ"[..]));
        println!("{}", package.manifest);
    }
}
