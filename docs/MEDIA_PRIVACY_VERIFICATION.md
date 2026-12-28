# Media Privacy Verification and Flattened Export Audit

`crates/privacy/src/export_audit.rs` provides independent, offline verification of exported raster images using the *decoded exported bytes* rather than trusting pre-encode buffers.

## Supported vs. Unsupported Containers

- **Supported for flattened export verification:** `PNG` (lossless), `BMP` (lossless), `JPEG` (lossy; specify border tolerance for solid redaction checks), `WebP` (lossy).
- **Fail closed (`UnsupportedOrUnverified`):** `GIF` (multi-frame/palette limits), `TIFF` (multi-IFD/MakerNote retention risk), and unrecognized/raw containers.

## What Is Verified

1. **Provenance & non-destructive separation:** SHA-256 and BLAKE3 digests for both original and exported bytes, plus `original_preserved_distinct`.
2. **Flattened opaque raster:** Confirms every pixel in the decoded export has alpha `255`.
3. **Explicit redaction boxes:** Confirms every checked region is non-empty, in bounds, opaque, and within `max_channel_delta` of the target RGBA color (catching unredacted, blurred-only, or transparent holes).
4. **Residual findings scan:** Re-runs `photo_privacy::scan` on the exported bytes to verify zero remaining metadata or machine-readable/text findings in scope.

## Accessibility & Honest Limitations

- `accessible_announcements()` produces screen-reader-friendly status lines using explicit `PASS`/`FAIL` labels, pixel coordinates, finding counts, unexamined categories (`Face`, `Ocr` when local models are unavailable), and zero sensitive payload values.
- **False-positive notes:** Pattern-based checks can match benign numeric IDs; lossy JPEG/WebP codecs can introduce ringing near redaction edges.
- **Scope boundary:** Automated verification confirms container metadata stripping and pixel replacement in the checked regions only. It does **not** claim protection from visual recognition, voice/style cloning, or machine-learning training on remaining visible content. Experimental adversarial research remains separate.
