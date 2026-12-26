use image::{DynamicImage, ImageFormat, Luma, Rgb, Rgba, RgbaImage};
use photo_privacy::export_audit::{
    ExpectedRedaction, ExportContainerSupport, verify_flattened_export,
};
use photo_privacy::{Category, Profile, Rect, ScanInput, scan};
use rxing::Writer;
use std::io::Cursor;

fn encode_png(img: &DynamicImage) -> Vec<u8> {
    let mut out = Vec::new();
    img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .expect("encode png");
    out
}

fn inject_png_text_chunk(png: &[u8], keyword: &str, text: &str) -> Vec<u8> {
    // Insert a tEXt chunk immediately before IEND so the PNG stays valid.
    let iend_offset = png.len() - 12;
    let mut data = Vec::new();
    data.extend_from_slice(keyword.as_bytes());
    data.push(0);
    data.extend_from_slice(text.as_bytes());
    let mut out = Vec::with_capacity(png.len() + data.len() + 12);
    out.extend_from_slice(&png[..iend_offset]);
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(b"tEXt");
    out.extend_from_slice(&data);
    // Zero CRC is tolerated by header-level scanners; compute proper IEEE CRC32 for strictness.
    let crc = crc32(b"tEXt", &data);
    out.extend_from_slice(&crc.to_be_bytes());
    out.extend_from_slice(&png[iend_offset..]);
    out
}

fn crc32(chunk_type: &[u8], data: &[u8]) -> u32 {
    let mut crc: u32 = 0xffff_ffff;
    for &b in chunk_type.iter().chain(data.iter()) {
        crc ^= u32::from(b);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xedb8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn qr_fixture_image() -> (DynamicImage, Rect) {
    let matrix = rxing::MultiFormatWriter
        .encode(
            "WIFI:T:WPA;S:LabExample;P:synthetic-pass;;",
            &rxing::BarcodeFormat::QR_CODE,
            180,
            180,
        )
        .expect("encode qr");
    let mut canvas = RgbaImage::from_pixel(240, 240, Rgba([255, 255, 255, 255]));
    let ox = 30u32;
    let oy = 30u32;
    for y in 0..matrix.getHeight() {
        for x in 0..matrix.getWidth() {
            let v = if matrix.get(x, y) { 0u8 } else { 255u8 };
            canvas.put_pixel(ox + x, oy + y, Rgba([v, v, v, 255]));
        }
    }
    (
        DynamicImage::ImageRgba8(canvas),
        Rect {
            x: ox,
            y: oy,
            width: matrix.getWidth(),
            height: matrix.getHeight(),
        },
    )
}

#[test]
fn verified_flattened_png_redaction_passes_and_omits_secrets() {
    let profile = Profile::builtin("Maximum Privacy").unwrap();
    let (orig_img, qr_rect) = qr_fixture_image();
    let orig_bytes =
        inject_png_text_chunk(&encode_png(&orig_img), "Comment", "synthetic-secret-note");

    let orig_scan = scan(
        ScanInput {
            bytes: &orig_bytes,
            pixels: &orig_img,
            ocr_text: None,
            extra_text: vec![],
        },
        &profile,
    );
    assert!(!orig_scan.findings.is_empty());

    // Apply opaque black redaction and re-encode cleanly without metadata chunks.
    let mut redacted = orig_img.to_rgba8();
    for y in qr_rect.y..qr_rect.y + qr_rect.height {
        for x in qr_rect.x..qr_rect.x + qr_rect.width {
            redacted.put_pixel(x, y, Rgba([0, 0, 0, 255]));
        }
    }
    let exported_bytes = encode_png(&DynamicImage::ImageRgb8(
        DynamicImage::ImageRgba8(redacted).to_rgb8(),
    ));

    let audit = verify_flattened_export(
        &orig_bytes,
        &exported_bytes,
        &profile,
        &[ExpectedRedaction::exact_black("wifi-qr", qr_rect)],
    );
    assert!(audit.export_verified, "{audit:?}");
    assert!(audit.original_preserved_distinct);
    assert!(audit.flattened_opaque_raster);
    assert!(audit.residual_metadata_findings.is_empty());
    assert!(audit.residual_code_or_text_findings.is_empty());
    assert!(audit.not_examined.contains(&Category::Face));

    let announcements = audit.accessible_announcements().join("\n");
    assert!(announcements.contains("PASS"));
    assert!(announcements.contains("visual recognition"));
    assert!(!announcements.contains("synthetic-pass"));
    assert!(!announcements.contains("synthetic-secret-note"));

    let md = audit.to_markdown();
    assert!(md.contains("BLAKE3"));
    assert!(md.contains("SHA-256"));
    assert!(md.contains("False-Positive Notes"));
}

#[test]
fn unredacted_or_transparent_or_metadata_leaking_exports_fail_closed() {
    let profile = Profile::builtin("Maximum Privacy").unwrap();
    let (orig_img, qr_rect) = qr_fixture_image();
    let orig_bytes = encode_png(&orig_img);

    // 1. Visual-only partial darkening / unredacted QR fails closed.
    let mut faint = orig_img.to_rgba8();
    faint.put_pixel(qr_rect.x + 1, qr_rect.y + 1, Rgba([40, 40, 40, 255]));
    let faint_bytes = encode_png(&DynamicImage::ImageRgba8(faint));
    let r1 = verify_flattened_export(
        &orig_bytes,
        &faint_bytes,
        &profile,
        &[ExpectedRedaction::exact_black("qr", qr_rect)],
    );
    assert!(!r1.export_verified);
    assert!(!r1.redaction_checks[0].passed);
    assert!(r1.redaction_checks[0].mismatched_pixels > 0);

    // 2. Transparent hole inside redacted export fails closed.
    let mut transparent = RgbaImage::from_pixel(32, 32, Rgba([0, 0, 0, 255]));
    transparent.put_pixel(4, 4, Rgba([0, 0, 0, 128]));
    let t_bytes = encode_png(&DynamicImage::ImageRgba8(transparent));
    let r2 = verify_flattened_export(
        &orig_bytes,
        &t_bytes,
        &profile,
        &[ExpectedRedaction::exact_black(
            "box",
            Rect {
                x: 0,
                y: 0,
                width: 16,
                height: 16,
            },
        )],
    );
    assert!(!r2.export_verified);
    assert!(!r2.flattened_opaque_raster);
    assert!(!r2.redaction_checks[0].all_opaque);

    // 3. Residual PNG tEXt metadata fails closed even when pixels are solid black.
    let solid = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(32, 32, Rgb([0, 0, 0])));
    let dirty_bytes = inject_png_text_chunk(&encode_png(&solid), "Artist", "Synthetic User");
    let r3 = verify_flattened_export(&orig_bytes, &dirty_bytes, &profile, &[]);
    assert!(!r3.export_verified);
    assert!(!r3.residual_metadata_findings.is_empty());
}

#[test]
fn unsupported_containers_fail_closed() {
    let profile = Profile::builtin("Social Media").unwrap();
    let solid = DynamicImage::ImageLuma8(image::GrayImage::from_pixel(8, 8, Luma([0])));
    let orig = encode_png(&solid);
    let r = verify_flattened_export(&orig, b"GIF89a\x01\x00\x01\x00\x00\x00\x00;", &profile, &[]);
    assert!(!r.export_verified);
    assert!(matches!(
        r.container_support,
        ExportContainerSupport::UnsupportedOrUnverified { .. }
    ));

    let unknown = verify_flattened_export(&orig, b"NOT_AN_IMAGE_FORMAT", &profile, &[]);
    assert!(!unknown.export_verified);
    assert!(matches!(
        unknown.container_support,
        ExportContainerSupport::UnsupportedOrUnverified { .. }
    ));
}
