//! Icons read at run time from this computer's own `mstsc`, except the logo, which is ours. None of Microsoft's is
//! copied into the repository.

use windows::{
    Win32::{
        Foundation::{FreeLibrary, HMODULE},
        Graphics::Gdi::{
            BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, GetObjectW,
            HBITMAP, ReleaseDC,
        },
        System::{
            LibraryLoader::{
                FindResourceW, LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE, LoadLibraryExW, LoadResource,
                LockResource, SizeofResource,
            },
            SystemInformation::GetSystemDirectoryW,
        },
        UI::{
            Shell::{
                SHDefExtractIconW, SHGSI_ICONLOCATION, SHGetStockIconInfo, SHSTOCKICONID, SHSTOCKICONINFO, SIID_ERROR,
                SIID_WARNING,
            },
            WindowsAndMessaging::{
                CreateIconFromResourceEx, DestroyIcon, GetIconInfo, HICON, ICONINFO, LR_DEFAULTCOLOR, RT_GROUP_ICON,
                RT_ICON,
            },
        },
    },
    core::{HSTRING, PCWSTR},
};

/// Straight-alpha BGRA, top row first.
#[derive(Clone, Debug)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    /// The logo, from the resources of the running program. Examples and tests have none.
    App,
    LogonSettings,
    ConnectionFile,
    DisplayConfig,
    Colors,
    Audio,
    Keyboard,
    LocalDevices,
    Performance,
    ServerAuth,
    Gateway,
    UserAuth,
    Warning,
    Error,
}

enum Source {
    /// Icon group in the running program.
    Program(u16),
    /// Icon group in `mstsc.exe`.
    Mstsc(u16),
    /// Windows' own message icons: `mstsc` only has small ones.
    Stock(SHSTOCKICONID),
}

fn source(icon: Icon) -> Source {
    match icon {
        Icon::App => Source::Program(1),
        Icon::LogonSettings => Source::Mstsc(13007),
        Icon::ConnectionFile => Source::Mstsc(13005),
        Icon::DisplayConfig => Source::Mstsc(13002),
        Icon::Colors => Source::Mstsc(13009),
        Icon::Audio => Source::Mstsc(13004),
        Icon::Keyboard => Source::Mstsc(13003),
        Icon::LocalDevices => Source::Mstsc(13008),
        Icon::Performance => Source::Mstsc(13006),
        Icon::ServerAuth => Source::Mstsc(13000),
        Icon::Gateway => Source::Mstsc(13001),
        Icon::UserAuth => Source::Mstsc(13012),
        Icon::Warning => Source::Stock(SIID_WARNING),
        Icon::Error => Source::Stock(SIID_ERROR),
    }
}

/// The icon at the size closest to `size` physical pixels. `None` when this Windows does not have it: the caller
/// draws its own.
pub fn load(icon: Icon, size: u32) -> Option<Bitmap> {
    load_handle(icon, size)?.bitmap()
}

pub(crate) fn load_handle(icon: Icon, size: u32) -> Option<IconHandle> {
    // Icon files hold nothing larger.
    let size = size.clamp(1, 256);
    match source(icon) {
        Source::Program(id) => Library::program()?.icon(id, size),
        Source::Mstsc(id) => Library::system("mstsc.exe")?.icon(id, size),
        Source::Stock(id) => stock_icon(id, size),
    }
}

fn stock_icon(id: SHSTOCKICONID, size: u32) -> Option<IconHandle> {
    let mut info = SHSTOCKICONINFO {
        cbSize: size_of::<SHSTOCKICONINFO>() as u32,
        ..Default::default()
    };
    let mut icon = HICON::default();
    // SAFETY: `info` and `icon` outlive the calls, and `szPath` is null-terminated by the first one.
    unsafe {
        SHGetStockIconInfo(id, SHGSI_ICONLOCATION, &mut info).ok()?;
        SHDefExtractIconW(PCWSTR(info.szPath.as_ptr()), info.iIcon, 0, Some(&mut icon), None, size)
            .ok()
            .ok()?;
    }
    (!icon.is_invalid()).then_some(IconHandle(icon))
}

/// A file opened for its resources only: none of its code runs.
struct Library(HMODULE);

impl Library {
    fn system(name: &str) -> Option<Self> {
        let mut directory = [0; 260];
        // SAFETY: the buffer is valid for its whole length.
        let length = unsafe { GetSystemDirectoryW(Some(&mut directory)) } as usize;
        let path = format!("{}\\{name}", String::from_utf16_lossy(directory.get(..length)?));
        // Windows redirects to the .mun file that holds the icons.
        Self::open(&HSTRING::from(path))
    }

    fn program() -> Option<Self> {
        Self::open(&HSTRING::from(std::env::current_exe().ok()?.as_os_str()))
    }

    fn open(path: &HSTRING) -> Option<Self> {
        // SAFETY: the path is a valid string.
        unsafe { LoadLibraryExW(path, None, LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE) }
            .ok()
            .map(Self)
    }

    fn icon(&self, group: u16, size: u32) -> Option<IconHandle> {
        let frame = nearest_frame(self.resource(group, RT_GROUP_ICON)?, size)?;
        let bits = self.resource(frame.id, RT_ICON)?;
        let side = frame.side as i32;
        // Icon format version every Windows expects.
        const VERSION: u32 = 0x0003_0000;
        // SAFETY: `bits` is a whole icon resource.
        unsafe { CreateIconFromResourceEx(bits, true, VERSION, side, side, LR_DEFAULTCOLOR) }
            .ok()
            .map(IconHandle)
    }

    fn resource(&self, id: u16, kind: PCWSTR) -> Option<&[u8]> {
        // SAFETY: an integer below 65536 is a resource identifier, not a pointer. The memory stays mapped until the
        // library is freed, which the returned lifetime prevents.
        unsafe {
            let found = FindResourceW(Some(self.0), PCWSTR(id as usize as *const u16), kind);
            if found.is_invalid() {
                return None;
            }
            let length = SizeofResource(Some(self.0), found) as usize;
            let data = LockResource(LoadResource(Some(self.0), found).ok()?).cast::<u8>();
            (!data.is_null()).then(|| std::slice::from_raw_parts(data, length))
        }
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: opened by `system`, freed once.
        _ = unsafe { FreeLibrary(self.0) };
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Frame {
    side: u32,
    id: u16,
}

/// Reads a GRPICONDIR: a 6-byte header, then 14 bytes a frame. Ignores the palette versions.
fn nearest_frame(group: &[u8], size: u32) -> Option<Frame> {
    group
        .get(6..)?
        .as_chunks::<14>()
        .0
        .iter()
        .filter(|entry| u16::from_le_bytes([entry[6], entry[7]]) == 32)
        .map(|entry| Frame {
            side: if entry[0] == 0 { 256 } else { entry[0].into() },
            id: u16::from_le_bytes([entry[12], entry[13]]),
        })
        // On a tie, shrinking looks better than enlarging.
        .min_by_key(|frame| (frame.side.abs_diff(size), std::cmp::Reverse(frame.side)))
}

pub(crate) struct IconHandle(HICON);

impl IconHandle {
    /// Gives up ownership, for a window that keeps the icon.
    pub(crate) fn leak(self) -> HICON {
        std::mem::ManuallyDrop::new(self).0
    }

    fn bitmap(&self) -> Option<Bitmap> {
        let mut info = ICONINFO::default();
        // SAFETY: the icon is alive; the two bitmaps returned are ours to delete, which the guards do.
        unsafe { GetIconInfo(self.0, &mut info) }.ok()?;
        let color = OwnedBitmap(info.hbmColor);
        let mask = OwnedBitmap(info.hbmMask);

        let mut bitmap = color.pixels()?;
        if bitmap.bgra.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0) {
            // No alpha channel: the mask is white where the icon is transparent.
            let mask = mask.pixels()?;
            for (pixel, mask) in bitmap
                .bgra
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(mask.bgra.as_chunks::<4>().0.iter())
            {
                pixel[3] = if mask[0] == 0 { 255 } else { 0 };
            }
        }
        Some(bitmap)
    }
}

impl Drop for IconHandle {
    fn drop(&mut self) {
        // SAFETY: created by this module and not shared.
        _ = unsafe { DestroyIcon(self.0) };
    }
}

struct OwnedBitmap(HBITMAP);

impl OwnedBitmap {
    fn pixels(&self) -> Option<Bitmap> {
        let mut size = BITMAP::default();
        // SAFETY: the buffer is a BITMAP and its length is the one given.
        let read = unsafe { GetObjectW(self.0.into(), size_of::<BITMAP>() as i32, Some((&raw mut size).cast())) };
        if read == 0 || size.bmWidth <= 0 || size.bmHeight <= 0 {
            return None;
        }
        let mut format = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.bmWidth,
                // Negative: top row first.
                biHeight: -size.bmHeight,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0; size.bmWidth as usize * size.bmHeight as usize * 4];
        // SAFETY: `bgra` holds every row of the 32-bit format asked for.
        let rows = unsafe {
            let screen = GetDC(None);
            let rows = GetDIBits(
                screen,
                self.0,
                0,
                size.bmHeight as u32,
                Some(bgra.as_mut_ptr().cast()),
                &mut format,
                DIB_RGB_COLORS,
            );
            ReleaseDC(None, screen);
            rows
        };
        (rows == size.bmHeight).then_some(Bitmap {
            width: size.bmWidth as u32,
            height: size.bmHeight as u32,
            bgra,
        })
    }
}

impl Drop for OwnedBitmap {
    fn drop(&mut self) {
        // SAFETY: owned; deleting a null bitmap only fails.
        _ = unsafe { DeleteObject(self.0.into()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(frames: &[(u8, u16, u16)]) -> Vec<u8> {
        let mut bytes = vec![0, 0, 1, 0, frames.len() as u8, 0];
        for &(side, bits, id) in frames {
            bytes.extend([side, side, 0, 0, 1, 0]);
            bytes.extend(bits.to_le_bytes());
            bytes.extend([0; 4]);
            bytes.extend(id.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn picks_the_nearest_true_colour_frame() {
        let group = group(&[(32, 8, 1), (48, 8, 2), (32, 32, 3), (48, 32, 4), (0, 32, 5)]);
        let id = |size| nearest_frame(&group, size).map(|frame| frame.id);
        assert_eq!(id(16), Some(3));
        assert_eq!(id(40), Some(4));
        assert_eq!(id(50), Some(4));
        assert_eq!(id(256), Some(5));
    }

    #[test]
    fn truncated_group_is_no_icon() {
        assert_eq!(nearest_frame(&[], 32), None);
        assert_eq!(nearest_frame(&[0, 0, 1, 0, 1, 0, 32, 32], 32), None);
    }

    #[test]
    fn missing_library_or_icon_is_none() {
        assert!(Library::system("no-such-file.dll").is_none());
        if let Some(library) = Library::system("mstsc.exe") {
            assert!(library.icon(1, 32).is_none());
        }
    }

    #[test]
    fn stock_icons_have_transparency_at_every_size() {
        for icon in [Icon::Warning, Icon::Error] {
            for size in [16, 32, 48, 200] {
                let bitmap = load(icon, size).unwrap();
                assert_eq!((bitmap.width, bitmap.height), (size, size));
                assert_eq!(bitmap.bgra.len(), (size * size * 4) as usize);
                assert_eq!(bitmap.bgra[3], 0, "corner of {icon:?}");
                assert!(bitmap.bgra.as_chunks::<4>().0.iter().any(|pixel| pixel[3] == 255));
            }
        }
    }
}
