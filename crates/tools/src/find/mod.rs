//! Szukanie, typy plików i największe pliki.
mod par_walk;
mod query;
mod search;
#[cfg(test)]
mod tests;
mod top;

pub use search::search;
pub use top::{largest, types};

use crate::Cat;
use std::{collections::HashMap, sync::OnceLock};

const EXT_MAX: usize = 20;
/// Rozszerzenie bez kropki, w oryginalnej pisowni; "" gdy brak (".gitignore", "a. zdanie ze spacją").
pub fn ext(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((a, e)) if !a.is_empty() && e.len() <= EXT_MAX && !e.contains(' ') => e,
        _ => "",
    }
}
const CATS: [(Cat, &str); 8] = [
    (Cat::Video, "mp4 mkv mov webm avi wmv flv m4v mpg mpeg m2ts 3gp vob ogv mxf braw r3d"),
    (Cat::Image, "jpg jpeg png gif webp bmp tif tiff svg ico heic heif avif psd psb raw cr2 cr3 nef arw dng orf rw2 exr hdr tga dds jxl ai xcf kra icns"),
    (Cat::Audio, "mp3 wav flac ogg opus m4a aac wma aif aiff mid midi ape alac amr"),
    (Cat::Code, "js mjs cjs jsx ts mts cts tsx rs py pyi ipynb json jsonl json5 html htm css scss sass less map c h cc cpp cxx hpp hh cs java kt kts go rb php swift lua sh bash ps1 psm1 bat cmd sql xml yml yaml toml vue svelte astro dart scala r pl zig asm glsl hlsl wgsl graphql proto gradle cmake md mdx tcl ex exs hs clj vb vbs rst"),
    (Cat::Archive, "zip 7z rar pack tar gz tgz bz2 xz zst lz4 br cab msi msix msixbundle appx appxbundle msp msu iso img jar war whl nupkg vsix apk aab crate deb rpm dmg pkg esp asar lzma z cbz cbr obb rpf"),
    (Cat::Data, "vhdx vhd vmdk vdi qcow2 sqlite sqlite3 db db3 mdb accdb ldb bin csv tsv gguf ggml safetensors onnx pt pth ckpt pkl npy npz parquet arrow feather h5 hdf5 pak idx data ndjson wal sst pb tflite bak dump mdf ldf edb ost pst cache"),
    (Cat::App, "exe dll lib rlib rmeta pdb node pyd so dylib a o obj com scr ocx wasm pyc pyo class exp ilk ax efi"),
    (Cat::System, "sys dat esd wim nvph etl evtx log1 log2 blf regtrans-ms cat inf mui mum manifest pf cur ani ttf otf ttc fon drv cpl msc reg lnk swm sdi tlb nls pnf dmp"),
];
pub fn category(name: &str) -> Cat {
    static M: OnceLock<HashMap<&str, Cat>> = OnceLock::new();
    let m = M.get_or_init(|| CATS.iter().flat_map(|(c, s)| s.split(' ').map(|e| (e, *c))).collect());
    let (e, mut b) = (ext(name), [0; EXT_MAX]);
    let b = &mut b[..e.len()];
    b.copy_from_slice(e.as_bytes());
    b.make_ascii_lowercase();
    std::str::from_utf8(b).ok().and_then(|e| m.get(e)).copied().unwrap_or(Cat::Other)
}
