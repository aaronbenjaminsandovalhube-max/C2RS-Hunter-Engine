use super::*;
use crate::car;
use serde_json::{json, Value};

/// A `.glb` from a JSON document and a binary chunk.
fn glb(json: &Value, bin: &[u8]) -> Vec<u8> {
    let mut j = serde_json::to_vec(json).unwrap();
    while !j.len().is_multiple_of(4) {
        j.push(b' ');
    }
    let mut b = bin.to_vec();
    while !b.len().is_multiple_of(4) {
        b.push(0);
    }
    let total = 12 + 8 + j.len() + 8 + b.len();
    let mut o = b"glTF".to_vec();
    o.extend_from_slice(&2u32.to_le_bytes());
    o.extend_from_slice(&(total as u32).to_le_bytes());
    o.extend_from_slice(&(j.len() as u32).to_le_bytes());
    o.extend_from_slice(b"JSON");
    o.extend_from_slice(&j);
    o.extend_from_slice(&(b.len() as u32).to_le_bytes());
    o.extend_from_slice(b"BIN\0");
    o.extend_from_slice(&b);
    o
}

fn png(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let mut wr = e.write_header().unwrap();
    wr.write_image_data(&rgba.repeat((w * h) as usize)).unwrap();
    drop(wr);
    out
}

/// One triangle at (0,0,0), (1,0,0), (0,1,2) with a 2x2 red texture.
fn sample(edit: impl FnOnce(&mut Value, &mut Vec<u8>)) -> Vec<u8> {
    sample_with(png(2, 2, [255, 0, 0, 255]), edit)
}

/// [`sample`] with `img`, an encoded PNG, as its texture.
fn sample_with(img: Vec<u8>, edit: impl FnOnce(&mut Value, &mut Vec<u8>)) -> Vec<u8> {
    let mut bin = Vec::new();
    for f in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 2.0] {
        bin.extend_from_slice(&f.to_le_bytes());
    }
    for f in [0.0f32, 0.0, 1.0, 0.0, 0.0, 0.5] {
        bin.extend_from_slice(&f.to_le_bytes());
    }
    for i in [0u16, 1, 2, 0] {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let (img_at, img_len) = (bin.len(), img.len());
    bin.extend_from_slice(&img);
    let mut doc = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{
            "attributes": {"POSITION": 0, "TEXCOORD_0": 1}, "indices": 2, "material": 0}]}],
        "materials": [{"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}}],
        "textures": [{"source": 0}],
        "images": [{"bufferView": 3, "mimeType": "image/png"}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"},
            {"bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC2"},
            {"bufferView": 2, "componentType": 5123, "count": 3, "type": "SCALAR"}],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 36},
            {"buffer": 0, "byteOffset": 36, "byteLength": 24},
            {"buffer": 0, "byteOffset": 60, "byteLength": 6},
            {"buffer": 0, "byteOffset": img_at, "byteLength": img_len}],
        "buffers": [{"byteLength": bin.len()}]
    });
    edit(&mut doc, &mut bin);
    glb(&doc, &bin)
}

fn convert(data: &[u8]) -> Result<crate::car::Car, crate::error::FormatError> {
    car_from_glb(data, &Options::default())
}

#[test]
fn a_minimal_mesh_converts() {
    let c = convert(&sample(|_, _| {})).unwrap();
    assert_eq!(c.mesh.vertices.len(), 3);
    assert_eq!(c.mesh.faces.len(), 1);
    assert!(c.animations.is_empty());
    // 2x2 resampled to 256 wide keeps its aspect: 256 rows.
    assert_eq!(c.mesh.texture.len(), 256 * 256);
    // Whole file round-trips through the .CAR writer and parser.
    let again = car::parse(&car::write(&c)).unwrap();
    assert_eq!(again.mesh.faces, c.mesh.faces);
    // UVs follow the swapped corners: (0,0), (0,0.5), (1,0) in a 256 x 256 texture.
    assert_eq!(c.mesh.faces[0].tu, [0, 0, 255]);
    assert_eq!(c.mesh.faces[0].tv, [0, 128, 0]);
}

#[test]
fn z_is_flipped_and_front_faces_stay_front() {
    let c = convert(&sample(|_, _| {})).unwrap();
    let v = &c.mesh.vertices;
    // Right (+x) stays right; z changes sign.
    assert_eq!((v[1].x, v[1].z), (1.0, 0.0));
    assert_eq!((v[2].y, v[2].z), (1.0, -2.0));
    // Two corners swap so the winding follows the mirror.
    assert_eq!(c.mesh.faces[0].v, [0, 2, 1]);
}

#[test]
fn scale_and_node_transforms_apply() {
    let data = sample(|d, _| d["nodes"][0]["translation"] = json!([10.0, 0.0, 0.0]));
    let c = car_from_glb(&data, &Options { scale: 2.0 }).unwrap();
    assert_eq!(c.mesh.vertices[1].x, 22.0);
}

#[test]
fn the_embedded_png_is_read() {
    let c = convert(&sample(|_, _| {})).unwrap();
    // Opaque red as RGB555.
    assert!(c.mesh.texture.iter().all(|&p| p == 31 << 10));
}

#[test]
fn external_and_non_png_content_is_refused() {
    let refused = |data: Vec<u8>| convert(&data).unwrap_err().to_string();
    let m = refused(sample(|d, _| d["buffers"][0]["uri"] = json!("m.bin")));
    assert!(m.contains("external buffer"), "{m}");
    let m = refused(sample(|d, _| {
        d["images"][0] = json!({"uri": "t.png"});
    }));
    assert!(m.contains("embed a PNG"), "{m}");
    let m = refused(sample(|d, _| {
        d["images"][0]["mimeType"] = json!("image/jpeg")
    }));
    assert!(m.contains("image/png"), "{m}");
    // Declared PNG, JPEG bytes.
    let m = refused(sample(|_, bin| {
        let n = bin.len();
        bin[n - 40..n].fill(0xFF);
        bin[n - 40..n - 38].copy_from_slice(&[0xFF, 0xD8]);
    }));
    assert!(m.contains("not a PNG") || m.contains("readable"), "{m}");
    let m = refused(sample(|d, _| {
        d["extensionsRequired"] = json!(["KHR_draco_mesh_compression"])
    }));
    assert!(m.contains("not supported"), "{m}");
    let m = refused(sample(|d, _| {
        d["meshes"][0]["primitives"][0]["mode"] = json!(5)
    }));
    assert!(m.contains("triangle"), "{m}");
}

#[test]
fn a_truncated_file_never_panics() {
    let data = sample(|_, _| {});
    for n in 0..data.len() {
        assert!(convert(&data[..n]).is_err(), "prefix {n} was accepted");
    }
}

#[test]
fn bad_accessors_and_indices_are_refused() {
    let refused = |data: Vec<u8>| convert(&data).is_err();
    // Count runs past the view.
    assert!(refused(
        sample(|d, _| d["accessors"][0]["count"] = json!(4))
    ));
    // View runs past the binary chunk.
    assert!(refused(sample(
        |d, _| d["bufferViews"][0]["byteLength"] = json!(1 << 20)
    )));
    // Offset arithmetic that would overflow.
    assert!(refused(sample(
        |d, _| d["accessors"][0]["byteOffset"] = json!(u64::MAX)
    )));
    assert!(refused(sample(
        |d, _| d["accessors"][0]["count"] = json!(u64::MAX)
    )));
    // Missing accessor, bad buffer view, sparse.
    assert!(refused(sample(
        |d, _| d["meshes"][0]["primitives"][0]["indices"] = json!(99)
    )));
    assert!(refused(sample(
        |d, _| d["accessors"][0]["bufferView"] = json!(99)
    )));
    assert!(refused(sample(
        |d, _| d["accessors"][0]["sparse"] = json!({})
    )));
    // An index past the vertices.
    assert!(refused(sample(
        |_, bin| bin[60..62].copy_from_slice(&7u16.to_le_bytes())
    )));
    // A NaN position.
    assert!(refused(sample(
        |_, bin| bin[0..4].copy_from_slice(&f32::NAN.to_le_bytes())
    )));
    // A child cycle.
    assert!(refused(sample(|d, _| {
        d["nodes"][0]["children"] = json!([0]);
    })));
}

#[test]
fn a_texture_of_256_or_less_has_no_hd_skin() {
    for side in [2, 256] {
        let data = sample_with(png(side, side, [0, 255, 0, 255]), |_, _| {});
        let (_, skin) = car_from_glb_hd(&data, &Options::default()).unwrap();
        assert!(skin.is_none(), "{side}x{side}");
    }
}

#[test]
fn a_large_texture_is_kept_at_its_bucket_and_the_car_is_unchanged() {
    let small = convert(&sample_with(png(1024, 1024, [0, 0, 255, 255]), |_, _| {})).unwrap();
    let (car, skin) = car_from_glb_hd(
        &sample_with(png(1024, 1024, [0, 0, 255, 255]), |_, _| {}),
        &Options::default(),
    )
    .unwrap();
    // The 256-wide car is what `car_from_glb` makes.
    assert_eq!(car, small);
    let skin = skin.expect("a 1024 texture has a skin");
    assert_eq!(skin.side, 1024);
    assert!(skin.fits(car.mesh.faces.len()));
    assert!(skin
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .all(|p| *p == [0, 0, 255, 255]));
}

#[test]
fn skin_buckets_round_up_and_larger_pictures_are_reduced() {
    for (w, h, side) in [
        (300, 300, 512),
        (512, 100, 512),
        (600, 100, 1024),
        (2048, 2048, 1024),
    ] {
        let data = sample_with(png(w, h, [9, 9, 9, 255]), |_, _| {});
        let (_, skin) = car_from_glb_hd(&data, &Options::default()).unwrap();
        assert_eq!(skin.unwrap().side, side, "{w}x{h}");
    }
}

#[test]
fn skin_uvs_are_the_files_uvs_in_the_cars_face_order() {
    let data = sample_with(png(512, 512, [1, 2, 3, 255]), |_, _| {});
    let (car, skin) = car_from_glb_hd(&data, &Options::default()).unwrap();
    // Corners swap as the faces do: (0,0), (0,0.5), (1,0).
    assert_eq!(
        skin.unwrap().uvs,
        vec![[[0.0, 0.0], [0.0, 0.5], [1.0, 0.0]]]
    );
    assert_eq!(car.mesh.faces[0].tv, [0, 128, 0]);
}

#[test]
fn skin_uvs_outside_the_picture_clamp_to_its_edge() {
    let data = sample_with(png(512, 512, [1, 2, 3, 255]), |_, bin| {
        // TEXCOORD_0 of the first vertex: (-3, 7).
        bin[36..40].copy_from_slice(&(-3.0f32).to_le_bytes());
        bin[40..44].copy_from_slice(&7.0f32.to_le_bytes());
    });
    let (_, skin) = car_from_glb_hd(&data, &Options::default()).unwrap();
    assert_eq!(skin.unwrap().uvs[0][0], [0.0, 1.0]);
}
