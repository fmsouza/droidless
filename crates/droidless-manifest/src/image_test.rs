use droidless_testkit::{jpeg, png};

use super::*;

fn chunk(bytes: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    bytes.extend_from_slice(&u32::try_from(data.len()).unwrap().to_be_bytes());
    bytes.extend_from_slice(name);
    bytes.extend_from_slice(data);
    bytes.extend_from_slice(&[0; 4]);
}

#[test]
fn image_info_reads_size_and_alpha_when_given_a_png() {
    // Arrange
    let bytes = png(512, 512, true, 1);
    // Act
    let info = image_info(&bytes);
    // Assert
    assert_eq!(
        info,
        Some(ImageInfo {
            format: ImageFormat::Png,
            width: 512,
            height: 512,
            alpha: true
        })
    );
    assert!(!image_info(&png(512, 400, false, 1)).unwrap().alpha);
}

#[test]
fn image_info_sees_alpha_when_a_png_has_a_transparency_chunk_before_its_data() {
    // Arrange
    let mut bytes = png(8, 8, false, 1).get(..33).unwrap().to_vec();
    chunk(&mut bytes, b"tRNS", &[0]);
    chunk(&mut bytes, b"IDAT", &[0]);
    // Act
    let info = image_info(&bytes).unwrap();
    // Assert
    assert!(info.alpha);
    assert_eq!((info.width, info.height), (8, 8));
}

#[test]
fn image_info_reads_size_when_given_a_jpeg() {
    // Arrange
    let bytes = jpeg(1024, 500, 1);
    // Act
    let info = image_info(&bytes);
    // Assert
    assert_eq!(
        info,
        Some(ImageInfo {
            format: ImageFormat::Jpeg,
            width: 1024,
            height: 500,
            alpha: false
        })
    );
}

#[test]
fn image_info_is_none_when_given_a_gif_or_a_short_file() {
    // Arrange
    let whole = png(10, 10, false, 1);
    // Act / Assert
    assert_eq!(image_info(b"GIF89a"), None);
    assert_eq!(image_info(whole.get(..20).unwrap()), None);
    assert_eq!(image_info(&[]), None);
}

#[test]
fn image_info_is_none_without_panicking_when_the_headers_lie() {
    // Arrange: a PNG chunk longer than the file, and JPEG segments that run past the end.
    let mut long_chunk = png(8, 8, false, 1).get(..33).unwrap().to_vec();
    long_chunk.extend_from_slice(&[0xff, 0xff, 0xff, 0xff]);
    long_chunk.extend_from_slice(b"tEXt");
    let jpeg_lies = [0xff, 0xd8, 0xff, 0xe0, 0xff, 0xff, 0, 0];
    let jpeg_pad = [0xff, 0xd8, 0xff, 0xff, 0xff, 0xff];
    let jpeg_scan = [0xff, 0xd8, 0xff, 0xda, 0x00, 0x02];
    // Act / Assert
    assert!(!image_info(&long_chunk).unwrap().alpha);
    assert_eq!(image_info(&jpeg_lies), None);
    assert_eq!(image_info(&jpeg_pad), None);
    assert_eq!(image_info(&jpeg_scan), None);
    assert_eq!(image_info(&[0xff, 0xd8]), None);
}

#[test]
fn image_kind_all_follows_the_pinned_types_when_read_from_the_discovery_document() {
    // Arrange
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../api/androidpublisher-v3.json"
    );
    let document: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let pinned: Vec<&str> = document["resources"]["edits"]["resources"]["images"]["methods"]
        ["upload"]["parameters"]["imageType"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap())
        .filter(|name| *name != "appImageTypeUnspecified")
        .collect();
    // Act
    let ours: Vec<&str> = ImageKind::ALL.into_iter().map(ImageKind::wire).collect();
    // Assert
    assert_eq!(ours, pinned);
}

#[test]
fn image_kind_round_trips_its_wire_name_and_names_single_stems_when_asked() {
    // Arrange / Act / Assert
    for kind in ImageKind::ALL {
        assert_eq!(ImageKind::from_wire(kind.wire()), Some(kind));
    }
    assert_eq!(ImageKind::from_wire("phone"), None);
    let stems: Vec<_> = ImageKind::ALL
        .into_iter()
        .map(ImageKind::single_stem)
        .collect();
    assert_eq!(
        stems,
        vec![
            None,
            None,
            None,
            None,
            None,
            Some("icon"),
            Some("feature_graphic"),
            Some("tv_banner")
        ]
    );
}

#[test]
fn image_format_names_content_type_and_extension_when_asked() {
    // Arrange / Act / Assert
    assert_eq!(ImageFormat::Png.content_type(), "image/png");
    assert_eq!(ImageFormat::Png.extension(), "png");
    assert_eq!(ImageFormat::Jpeg.content_type(), "image/jpeg");
    assert_eq!(ImageFormat::Jpeg.extension(), "jpg");
}
