//! Load only user-dropped media on a worker. Keep one bounded, in-memory shelf.
use crate::{drop_shelf::Shelf, model::Logo};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
};
use windows::{
    Win32::{
        Foundation::SIZE,
        Graphics::{Gdi::*, Imaging::*},
        System::{Com::*, WinRT::*},
        UI::Shell::*,
    },
    core::{Error, HSTRING, Result},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Photo,
    Video,
    Audio,
    Pdf,
    Archive,
    Other,
}
pub fn kind(p: &Path) -> Kind {
    match p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "png" | "jpg" | "jpeg" | "heic" | "webp" | "gif" | "avif" | "bmp" | "tif" | "tiff" => {
            Kind::Photo
        }
        "mp4" | "mov" | "mkv" | "avi" | "webm" | "m4v" => Kind::Video,
        "mp3" | "flac" | "m4a" | "ogg" | "opus" | "wav" | "aac" | "wma" => Kind::Audio,
        "pdf" => Kind::Pdf,
        "zip" | "rar" | "7z" => Kind::Archive,
        _ => Kind::Other,
    }
}
fn thumbnail(path: &Path) -> Result<Logo> {
    use std::os::windows::fs::MetadataExt;
    // Skip network paths, offline files and cloud placeholders.
    if !matches!(path.components().next(), Some(std::path::Component::Prefix(p))
            if matches!(p.kind(), std::path::Prefix::Disk(_)))
    {
        return Err(Error::empty());
    }
    let meta = path.symlink_metadata().map_err(|_| Error::empty())?;
    if !meta.is_file() || meta.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) != 0 {
        return Err(Error::empty());
    }
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let shell: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
        let icon = shell.GetImage(SIZE { cx: 256, cy: 256 }, SIIGBF_THUMBNAILONLY)?;
        let source =
            factory.CreateBitmapFromHBITMAP(icon, HPALETTE::default(), WICBitmapIgnoreAlpha);
        let _ = DeleteObject(icon.into());
        let bitmap = source?;
        let (mut w, mut h) = (0, 0);
        bitmap.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 || w.max(h) > 1024 {
            return Err(Error::empty());
        }
        let image = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &bitmap)?;
        let mut bgra = vec![0; (w * h * 4) as usize];
        image.CopyPixels(std::ptr::null(), 4 * w, &mut bgra)?;
        Ok(Logo {
            width: w,
            height: h,
            bgra,
        })
    }
}

type Reply = (PathBuf, Option<Arc<Logo>>);
pub struct Loader {
    tx: mpsc::SyncSender<PathBuf>,
    rx: mpsc::Receiver<Reply>,
}
impl Loader {
    pub fn start() -> Self {
        let (tx, requests) = mpsc::sync_channel::<PathBuf>(6);
        let (out, rx) = mpsc::channel();
        std::thread::spawn(move || {
            if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                return;
            }
            for path in requests {
                let art = thumbnail(&path).ok().map(Arc::new);
                if out.send((path, art)).is_err() {
                    break;
                }
            }
            unsafe {
                RoUninitialize();
            }
        });
        Self { tx, rx }
    }
    pub fn poll(&self, shelf: &mut Shelf) -> bool {
        let mut dirty = false;
        for (path, image) in self.rx.try_iter() {
            if let Some(entry) = shelf.previews.get_mut(&path) {
                *entry = image;
                dirty = true;
            }
        }
        for p in shelf.files.iter().skip(shelf.page * 3).take(3) {
            if !shelf.previews.contains_key(p)
                && matches!(kind(p), Kind::Photo | Kind::Video | Kind::Audio)
                && self.tx.try_send(p.clone()).is_ok()
            {
                shelf.previews.insert(p.clone(), None);
            }
        }
        dirty
    }
}

#[test]
#[ignore = "local Windows Shell thumbnail provider"]
fn preview_round_trip() {
    let file = std::env::current_dir()
        .unwrap()
        .join("docs")
        .join("Island-Player.png");
    let worker = Loader::start();
    let mut shelf = Shelf::default();
    shelf.add(vec![file.clone()], 3);
    worker.poll(&mut shelf);
    for _ in 0..150 {
        std::thread::sleep(std::time::Duration::from_millis(20));
        if worker.poll(&mut shelf) {
            break;
        }
    }
    let image = shelf.previews[&file].as_ref().expect("PNG thumbnail");
    assert!(image.width > image.height);
    assert_eq!(image.bgra.len(), (image.width * image.height * 4) as usize);
    shelf.take(0);
    assert!(shelf.previews.is_empty());
}
