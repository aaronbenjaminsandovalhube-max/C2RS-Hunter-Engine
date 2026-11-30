//! Ceilings on buffers whose size a file's header or text sets. Fixtures are
//! generated here; no game data.
//!
//! The inputs are a few bytes to a few kilobytes. `usize` is 32 bits on the
//! 3DS and Wii U, so some cases only differ on a 32-bit target.

use c2_formats::mobile::{car_from, decode_texture, Assets, Cat};
use c2_formats::mobile_area::{parse_rst, rsc_from};
use c2_formats::{tga, wav, FormatError, FormatErrorKind};
use std::collections::BTreeMap;

#[derive(Default)]
struct Files(BTreeMap<String, Vec<u8>>);

impl Assets for Files {
    fn get(&self, path: &str) -> Option<Vec<u8>> {
        self.0.get(path).cloned()
    }
}

fn tga_header(image_type: u8, w: u16, h: u16, bpp: u8) -> Vec<u8> {
    let mut d = vec![0, 0, image_type, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    d.extend_from_slice(&w.to_le_bytes());
    d.extend_from_slice(&h.to_le_bytes());
    d.extend_from_slice(&[bpp, 0x20]);
    d
}

/// A whole uncompressed 24-bit TGA.
fn tga_solid(w: u16, h: u16) -> Vec<u8> {
    let mut d = tga_header(2, w, h, 24);
    d.resize(d.len() + usize::from(w) * usize::from(h) * 3, 0x80);
    d
}

fn crt_header(w: u16, h: u16, bpp: u8) -> Vec<u8> {
    let mut d = Vec::new();
    d.extend_from_slice(&w.to_le_bytes());
    d.extend_from_slice(&h.to_le_bytes());
    d.push(bpp);
    d
}

#[track_caller]
fn assert_bad_count<T>(result: Result<T, FormatError>, what: &str) {
    match result {
        Ok(_) => panic!("{what}: accepted"),
        Err(e) => assert!(
            matches!(e.kind, FormatErrorKind::BadCount(_)),
            "{what}: {e}"
        ),
    }
}

#[test]
fn a_tga_past_the_pixel_ceiling_is_rejected_before_its_pixels_are_read() {
    // 8193 x 8192 is one column past the ceiling; the last is the largest
    // the header can claim.
    for (w, h) in [(8193, 8192), (u16::MAX, u16::MAX)] {
        for kind in [2, 10] {
            for bpp in [16, 24, 32] {
                let mut d = tga_header(kind, w, h, bpp);
                d.extend_from_slice(&[0x80, 0, 0, 0, 0]);
                let what = format!("{w}x{h} type {kind} {bpp}-bit");
                assert_bad_count(tga::parse(&d), &what);
                assert_bad_count(decode_texture("a.tga", &d), &what);
            }
        }
    }
}

#[test]
fn a_picture_whose_byte_count_wraps_32_bits_is_rejected() {
    // 32768 x 32768 x 4 is 2^32: zero in a 32-bit `usize`.
    let tga32 = tga_header(2, 32768, 32768, 32);
    assert_bad_count(tga::parse(&tga32), "tga");
    assert_bad_count(decode_texture("a.tga", &tga32), "mobile tga");
    assert_bad_count(
        decode_texture("a.crt", &crt_header(32768, 32768, 32)),
        "crt",
    );
    // 65535 x 21846 x 3 also passes 2^32.
    assert_bad_count(
        decode_texture("a.crt", &crt_header(u16::MAX, 21846, 24)),
        "crt rgb",
    );
}

/// A whole run-length TGA of one colour: under 400 KB for 4097 x 4096.
fn tga_runs(w: u16, h: u16) -> Vec<u8> {
    let mut d = tga_header(10, w, h, 16);
    for _ in 0..(usize::from(w) * usize::from(h)).div_ceil(128) {
        d.extend_from_slice(&[0xff, 0x1f, 0x7c]);
    }
    d
}

#[test]
fn the_consoles_ceiling_is_4096_square_and_only_theirs() {
    let at = tga_runs(4096, 4096);
    assert_eq!(
        tga::parse_console(&at).map(|p| p.pixels.len()).ok(),
        Some(4096 * 4096)
    );
    let past = tga_runs(4097, 4096);
    assert_bad_count(tga::parse_console(&past), "console");
    // Every other platform keeps 8192 x 8192.
    assert_eq!(
        tga::parse(&past).map(|p| p.pixels.len()).ok(),
        Some(4097 * 4096)
    );
    assert!(decode_texture("a.tga", &past).is_ok());
}

/// A character of one empty model and the texture `tga`.
fn character(tga: Vec<u8>) -> (Cat, Files) {
    let cat = Cat {
        model: "m.3dn".into(),
        ..Cat::default()
    };
    let mut files = Files::default();
    // No vertices, no faces, an empty name.
    files
        .0
        .insert("assets/models/characters/m.3dn".into(), vec![0; 48]);
    files
        .0
        .insert("assets/textures/characters/m.tga".into(), tga);
    (cat, files)
}

#[test]
fn a_model_texture_is_at_most_4096_rows() {
    // Resampled to 256 columns, a 1 x 16 picture has 4096 rows.
    let (cat, files) = character(tga_solid(1, 16));
    let car = car_from(&cat, &files).expect("at the ceiling");
    assert_eq!(car.mesh.texture.len(), 4096 * 256);
    // 52 bytes of picture would be 4352 rows; 65535 of height, 8 GB.
    let (cat, files) = character(tga_solid(1, 17));
    assert_bad_count(car_from(&cat, &files), "character texture");
}

/// An `.rst` with a `[tiles]` atlas of `cols` x `rows` and then `rest`.
fn rst(cols: u32, rows: u32, rest: &str) -> String {
    format!(
        "carnivores_area_resources\n[tiles]\natlas_texture = \"a\"\n\
         atlas_tiles_in_row = {cols}\natlas_tiles_in_column = {rows}\n{rest}"
    )
}

fn area_files() -> Files {
    let mut files = Files::default();
    files
        .0
        .insert("assets/textures/tiles/a.tga".into(), tga_solid(8, 8));
    files
}

fn convert(text: &str, files: &Files) -> Result<c2_formats::rsc::Rsc, FormatError> {
    rsc_from(&parse_rst(text).unwrap_or_else(|e| panic!("{e}")), files)
}

#[test]
fn an_area_atlas_holds_at_most_1024_tiles() {
    let files = area_files();
    let rsc = convert(&rst(16, 16, ""), &files).expect("the phone games' atlas");
    assert_eq!(rsc.textures.len(), 256);
    // `Hunt.h: Textures[1024]`.
    assert_bad_count(convert(&rst(33, 32, ""), &files), "33 x 32 tiles");
}

#[test]
fn an_area_atlas_whose_tile_count_overflows_is_an_error() {
    let files = area_files();
    let n = 2_000_000_000;
    assert_bad_count(convert(&rst(n, n, ""), &files), "tile count overflow");
}

#[test]
fn an_area_lists_at_most_256_of_each_large_item() {
    let files = area_files();
    // Each costs a buffer of its own from a dozen bytes of text.
    // `Hunt.h: MObjects[256]`, `Ambient[256]`, `RandSound[256]`.
    for kind in ["object", "ambient", "sound"] {
        let list = |n: usize| {
            let items: String = (0..n).map(|i| format!("{kind}_id {i}\n")).collect();
            rst(1, 1, &format!("[{kind}s]\n{items}"))
        };
        convert(&list(256), &files).unwrap_or_else(|e| panic!("256 {kind}s: {e}"));
        assert_bad_count(convert(&list(257), &files), kind);
    }
}

#[test]
fn an_object_texture_is_at_most_4096_rows() {
    let mut files = area_files();
    // No vertices, faces, bones or sprites; the name is its texture's.
    let mut model = vec![0u8; 48];
    model[12] = b't';
    files.0.insert("assets/models/objects/m.3dn".into(), model);
    files
        .0
        .insert("assets/textures/objects/t.tga".into(), tga_solid(1, 17));
    let text = rst(1, 1, "[objects]\nobject_id 0\n\tmodel = \"m\"\n");
    assert_bad_count(convert(&text, &files), "object texture");
}

#[test]
fn a_wav_chunk_length_that_wraps_32_bits_ends_the_chunk_walk() {
    // 8 + 0xFFFF_FFF8 is zero in a 32-bit `usize`: the walk would read the
    // same chunk forever (or panic with overflow checks).
    for len in [0xFFFF_FFF7_u32, 0xFFFF_FFF8, u32::MAX] {
        let mut d = b"RIFF\0\0\0\0WAVEJUNK".to_vec();
        d.extend_from_slice(&len.to_le_bytes());
        d.resize(36, 0);
        d.extend_from_slice(b"data");
        d.extend_from_slice(&2u32.to_le_bytes());
        d.extend_from_slice(&[1, 2]);
        let w = wav::parse(&d).expect("the data chunk is still found");
        assert_eq!((w.format, w.pcm), (None, vec![1, 2]), "{len:#x}");
    }
}
