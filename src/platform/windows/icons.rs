//! Gets the icon Windows shows for a program, folder, file or website, as raw pixels.

use std::ffi::c_void;
use std::path::Path;

use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, GetObjectW, HBITMAP,
    HGDIOBJ, ReleaseDC,
};
use windows::Win32::Storage::FileSystem::SearchPathW;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::Shell::{
    ASSOCF_NONE, ASSOCSTR_EXECUTABLE, AssocQueryStringW, IShellItemImageFactory, SHCreateItemFromParsingName,
    SIIGBF_ICONONLY,
};
use windows::core::{HSTRING, PWSTR};

use crate::platform::{ImagePixels, shell};

/// Returns the icon for `target` (the same text accepted by [`shell::open`]),
/// at about `size` x `size` pixels. Returns `None` when no icon can be found.
///
/// Websites get the icon of the default web browser.
pub fn icon_for(target: &str, size: u32) -> Option<ImagePixels> {
    let file_path = file_path_for(target)?;
    icon_of_file(&file_path, size)
}

/// Finds the file that represents `target`: the program for "notepad.exe", the default
/// browser for a website, or the path itself for files and folders. Windows places such as
/// "shell:RecycleBinFolder" are returned as they are (the shell understands them).
pub fn file_path_for(target: &str) -> Option<String> {
    let expanded_target = shell::expand_environment_variables(target).ok()?;

    if expanded_target.starts_with("shell:") {
        return Some(expanded_target);
    }
    if let Some((protocol, _)) = expanded_target.split_once("://") {
        return program_that_opens_protocol(protocol);
    }
    if Path::new(&expanded_target).exists() {
        return Some(expanded_target);
    }
    if let Some(newer) = newer_version_of(Path::new(&expanded_target)) {
        return Some(newer);
    }
    // A bare program name such as "notepad.exe": look for it the way the command line would.
    find_program_in_search_path(&expanded_target)
}

/// Apps that update themselves (Discord, apps made with Squirrel...) keep each version in its own
/// folder, like "Discord\phoenix-2.0.101321\Discord.exe", and delete the old one: a program
/// pinned from the old folder is then found in the newest folder that has it.
pub(super) fn newer_version_of(program: &Path) -> Option<String> {
    let is_program = program
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
    let version_folder = program.parent()?;
    let is_versioned = version_folder
        .file_name()?
        .to_string_lossy()
        .chars()
        .any(|character| character.is_ascii_digit());
    if !is_program || !is_versioned {
        return None;
    }
    let program_name = program.file_name()?;
    std::fs::read_dir(version_folder.parent()?)
        .ok()?
        .flatten()
        .map(|folder| folder.path().join(program_name))
        .filter_map(|candidate| Some((candidate.metadata().ok()?.modified().ok()?, candidate)))
        .max_by_key(|(modified, _)| *modified)
        .map(|(_, newest)| newest.to_string_lossy().into_owned())
}

/// For "https", returns the path of the default web browser.
fn program_that_opens_protocol(protocol: &str) -> Option<String> {
    let protocol_text = HSTRING::from(protocol);
    let mut buffer = vec![0u16; 1024];
    let mut length = buffer.len() as u32;

    // SAFETY: `buffer` is writable and `length` holds its size in characters, as required.
    let result = unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            ASSOCSTR_EXECUTABLE,
            &protocol_text,
            None,
            Some(PWSTR(buffer.as_mut_ptr())),
            &mut length,
        )
    };
    if result.is_err() || length == 0 {
        return None;
    }
    // `length` includes the final null character.
    String::from_utf16(&buffer[..length as usize - 1]).ok()
}

pub(super) fn find_program_in_search_path(program_name: &str) -> Option<String> {
    let name_text = HSTRING::from(program_name);
    let mut buffer = vec![0u16; 1024];

    // SAFETY: `buffer` is writable; Windows writes at most `buffer.len()` characters into it.
    let written_length = unsafe { SearchPathW(None, &name_text, None, Some(&mut buffer), None) } as usize;

    // 0 means "not found"; a value larger than the buffer means "buffer too small".
    if written_length == 0 || written_length >= buffer.len() {
        return None;
    }
    String::from_utf16(&buffer[..written_length]).ok()
}

/// Asks the Windows shell (the same code Explorer uses) for the icon of a file or folder.
fn icon_of_file(file_path: &str, size: u32) -> Option<ImagePixels> {
    // The shell uses COM, which must be started on this thread. Starting it twice is harmless:
    // the call then only reports that it was already started, so the result is ignored.
    // SAFETY: no reserved pointer is passed, as documented.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };

    let path_text = HSTRING::from(file_path);
    // SAFETY: `path_text` is a valid, null-terminated wide string; no bind context is passed.
    let image_factory: IShellItemImageFactory = unsafe { SHCreateItemFromParsingName(&path_text, None) }.ok()?;

    let wanted_size = SIZE {
        cx: size as i32,
        cy: size as i32,
    };
    // SAFETY: `image_factory` is a valid COM object. We own the returned bitmap and free it below.
    let bitmap = unsafe { image_factory.GetImage(wanted_size, SIIGBF_ICONONLY) }.ok()?;

    let pixels = read_bitmap_pixels(bitmap);

    // SAFETY: `bitmap` was created for us by GetImage and is not used after this line.
    let _ = unsafe { DeleteObject(HGDIOBJ(bitmap.0)) };
    pixels
}

/// Copies the pixels of a 32-bit Windows bitmap into an [`ImagePixels`].
fn read_bitmap_pixels(bitmap: HBITMAP) -> Option<ImagePixels> {
    let mut bitmap_description = BITMAP::default();
    // SAFETY: we pass a writable BITMAP and its exact size, as GetObjectW requires.
    let description_size = unsafe {
        GetObjectW(
            HGDIOBJ(bitmap.0),
            size_of::<BITMAP>() as i32,
            Some((&mut bitmap_description as *mut BITMAP).cast::<c_void>()),
        )
    };
    if description_size == 0 {
        return None;
    }
    let width = u32::try_from(bitmap_description.bmWidth).ok()?;
    let height = u32::try_from(bitmap_description.bmHeight).ok()?;

    let mut format = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            // A negative height asks for rows from top to bottom (Windows' default is bottom to top).
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (width * height * 4) as usize];

    // SAFETY: `pixels` has room for `height` rows of `width` 32-bit pixels, which is exactly
    // what `format` asks for. The screen device context is released right after use.
    let copied_rows = unsafe {
        let screen = GetDC(None);
        let copied_rows = GetDIBits(
            screen,
            bitmap,
            0,
            height,
            Some(pixels.as_mut_ptr().cast::<c_void>()),
            &mut format,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, screen);
        copied_rows
    };
    if copied_rows != height as i32 {
        return None;
    }

    convert_bgra_to_rgba(&mut pixels);
    Some(ImagePixels {
        width,
        height,
        premultiplied_rgba: pixels,
    })
}

/// Windows stores pixels as blue, green, red, alpha; Slint wants red, green, blue, alpha,
/// with each color already multiplied by the alpha ("premultiplied").
///
/// The shell returns some icons premultiplied and others not. In a premultiplied picture no
/// color can be brighter than its alpha, so a single brighter pixel shows the colors still
/// need multiplying; without this, the soft edges of those icons turn into colored fringes.
/// Old icons without transparency have alpha 0 everywhere: those are made fully opaque.
fn convert_bgra_to_rgba(pixels: &mut [u8]) {
    let pixels = pixels.as_chunks_mut::<4>().0;
    let has_transparency_information = pixels.iter().any(|pixel| pixel[3] != 0);
    let is_premultiplied = pixels
        .iter()
        .all(|pixel| pixel[..3].iter().all(|&color| color <= pixel[3]));
    for pixel in pixels {
        pixel.swap(0, 2);
        if !has_transparency_information {
            pixel[3] = 255;
        } else if !is_premultiplied {
            let alpha = u16::from(pixel[3]);
            for color in &mut pixel[..3] {
                *color = (u16::from(*color) * alpha / 255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiplies_colors_that_are_not_premultiplied() {
        // Half-transparent white, stored without premultiplying: becomes half-bright white.
        let mut pixels = vec![255, 255, 255, 128];
        convert_bgra_to_rgba(&mut pixels);
        assert_eq!(pixels, vec![128, 128, 128, 128]);
    }

    #[test]
    fn keeps_premultiplied_colors() {
        let mut pixels = vec![10, 20, 30, 128];
        convert_bgra_to_rgba(&mut pixels);
        assert_eq!(pixels, vec![30, 20, 10, 128]);
    }

    #[test]
    fn swaps_blue_and_red() {
        let mut pixels = vec![1, 2, 3, 255];
        convert_bgra_to_rgba(&mut pixels);
        assert_eq!(pixels, vec![3, 2, 1, 255]);
    }

    #[test]
    fn icons_without_transparency_become_opaque() {
        let mut pixels = vec![1, 2, 3, 0, 4, 5, 6, 0];
        convert_bgra_to_rgba(&mut pixels);
        assert_eq!(pixels, vec![3, 2, 1, 255, 6, 5, 4, 255]);
    }
}
