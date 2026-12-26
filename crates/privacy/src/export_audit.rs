//! Independent verification and provenance audit for flattened media privacy exports.
//!
//! Automated verification checks container structure, residual metadata and code findings,
//! and pixel replacement inside explicitly redacted regions on the *decoded exported bytes*.
//! It makes no claim of protection against visual recognition, cloning, or model training.

use crate::{Category, Finding, Profile, Rect, ScanInput, metadata, scan};
use image::GenericImageView;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ExportContainerSupport {
    VerifiedRaster { format: String, lossy: bool },
    UnsupportedOrUnverified { container: String, reason: String },
}

impl ExportContainerSupport {
    pub fn is_verified(&self) -> bool {
        matches!(self, Self::VerifiedRaster { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileProvenance {
    pub byte_len: usize,
    pub sha256: String,
    pub blake3: String,
}

impl FileProvenance {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let mut sha = Sha256::new();
        sha.update(bytes);
        let sha256 = sha
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let blake3 = blake3::hash(bytes).to_hex().to_string();
        Self {
            byte_len: bytes.len(),
            sha256,
            blake3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpectedRedaction {
    pub label: String,
    pub region: Rect,
    pub expected_rgba: [u8; 4],
    pub max_channel_delta: u8,
}

impl ExpectedRedaction {
    pub fn exact_black(label: impl Into<String>, region: Rect) -> Self {
        Self {
            label: label.into(),
            region,
            expected_rgba: [0, 0, 0, 255],
            max_channel_delta: 0,
        }
    }

    pub fn lossy_solid(
        label: impl Into<String>,
        region: Rect,
        rgb: [u8; 3],
        tolerance: u8,
    ) -> Self {
        Self {
            label: label.into(),
            region,
            expected_rgba: [rgb[0], rgb[1], rgb[2], 255],
            max_channel_delta: tolerance,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactionCheckResult {
    pub label: String,
    pub region: Rect,
    pub within_bounds: bool,
    pub all_opaque: bool,
    pub pixels_checked: u64,
    pub mismatched_pixels: u64,
    pub max_observed_delta: u8,
    pub passed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportVerificationReport {
    pub schema_version: u32,
    pub profile: String,
    pub original_provenance: FileProvenance,
    pub exported_provenance: FileProvenance,
    pub original_preserved_distinct: bool,
    pub container_support: ExportContainerSupport,
    pub flattened_opaque_raster: bool,
    pub residual_metadata_findings: Vec<Finding>,
    pub residual_code_or_text_findings: Vec<Finding>,
    pub redaction_checks: Vec<RedactionCheckResult>,
    pub not_examined: Vec<Category>,
    pub false_positive_notes: Vec<String>,
    pub scope_limitations: Vec<String>,
    pub export_verified: bool,
}

impl ExportVerificationReport {
    /// Structured, screen-reader-friendly plain-language status lines with zero secret values.
    pub fn accessible_announcements(&self) -> Vec<String> {
        let verdict = if self.export_verified { "PASS" } else { "FAIL" };
        let mut lines = vec![
            format!(
                "Export verification status: {verdict}. Profile: {}.",
                self.profile
            ),
            format!(
                "Original file preserved separately: {}. Original SHA-256 prefix: {}. Export SHA-256 prefix: {}.",
                if self.original_preserved_distinct {
                    "yes"
                } else {
                    "no"
                },
                &self.original_provenance.sha256[..12],
                &self.exported_provenance.sha256[..12],
            ),
            match &self.container_support {
                ExportContainerSupport::VerifiedRaster { format, lossy } => format!(
                    "Container format: {format} ({}, supported for flattened export verification).",
                    if *lossy { "lossy" } else { "lossless" }
                ),
                ExportContainerSupport::UnsupportedOrUnverified { container, reason } => {
                    format!("Container format: {container} (unsupported or unverified: {reason}).")
                }
            },
            format!(
                "Flattened opaque raster: {}. Residual metadata findings: {}. Residual code or text findings: {}.",
                if self.flattened_opaque_raster {
                    "yes"
                } else {
                    "no"
                },
                self.residual_metadata_findings.len(),
                self.residual_code_or_text_findings.len(),
            ),
        ];
        for check in &self.redaction_checks {
            let status = if check.passed { "PASS" } else { "FAIL" };
            lines.push(format!(
                "Redaction region '{}' at x={}, y={}, width={}, height={}: {}. Within bounds: {}. All opaque: {}. Mismatched pixels: {} of {}.",
                check.label,
                check.region.x,
                check.region.y,
                check.region.width,
                check.region.height,
                status,
                if check.within_bounds { "yes" } else { "no" },
                if check.all_opaque { "yes" } else { "no" },
                check.mismatched_pixels,
                check.pixels_checked,
            ));
        }
        if !self.not_examined.is_empty() {
            let names = self
                .not_examined
                .iter()
                .map(|c| format!("{c:?}"))
                .collect::<Vec<_>>()
                .join(", ");
            lines.push(format!("Categories not examined automatically: {names}."));
        }
        lines.push(
            "Limitation: Verification checks container metadata and listed redaction regions only; it does not claim protection from visual recognition, cloning, or model training."
                .into(),
        );
        lines
    }

    pub fn to_markdown(&self) -> String {
        let status = if self.export_verified {
            "PASS (verified within documented scope)"
        } else {
            "FAIL (do not assume export is stripped or redacted)"
        };
        let mut out = String::new();
        out.push_str("# Flattened Export Verification Report\n\n");
        out.push_str(&format!("- Status: `{status}`\n"));
        out.push_str(&format!("- Profile: `{}`\n", self.profile));
        out.push_str(&format!(
            "- Original SHA-256: `{}` | BLAKE3: `{}` ({} bytes)\n",
            self.original_provenance.sha256,
            self.original_provenance.blake3,
            self.original_provenance.byte_len
        ));
        out.push_str(&format!(
            "- Export SHA-256: `{}` | BLAKE3: `{}` ({} bytes)\n",
            self.exported_provenance.sha256,
            self.exported_provenance.blake3,
            self.exported_provenance.byte_len
        ));
        out.push_str(&format!(
            "- Original preserved distinct from export: `{}`\n",
            self.original_preserved_distinct
        ));
        out.push_str(&format!(
            "- Flattened opaque raster: `{}`\n\n",
            self.flattened_opaque_raster
        ));

        out.push_str("## Redaction Region Checks\n\n");
        if self.redaction_checks.is_empty() {
            out.push_str("- No explicit redaction regions supplied.\n");
        } else {
            for check in &self.redaction_checks {
                out.push_str(&format!(
                    "- `{}` (`{},{} {}x{}`): `{}` (mismatched `{}` / `{}` pixels, max delta `{}`)\n",
                    check.label,
                    check.region.x,
                    check.region.y,
                    check.region.width,
                    check.region.height,
                    if check.passed { "PASS" } else { "FAIL" },
                    check.mismatched_pixels,
                    check.pixels_checked,
                    check.max_observed_delta
                ));
            }
        }
        out.push_str("\n## False-Positive Notes\n\n");
        for note in &self.false_positive_notes {
            out.push_str(&format!("- {note}\n"));
        }
        out.push_str("\n## Scope Limitations\n\n");
        for lim in &self.scope_limitations {
            out.push_str(&format!("- {lim}\n"));
        }
        out
    }
}

pub fn classify_export_container(bytes: &[u8]) -> ExportContainerSupport {
    let report = metadata::inspect(bytes);
    match report.container.as_str() {
        "PNG" => ExportContainerSupport::VerifiedRaster {
            format: "PNG".into(),
            lossy: false,
        },
        "BMP" => ExportContainerSupport::VerifiedRaster {
            format: "BMP".into(),
            lossy: false,
        },
        "JPEG" => ExportContainerSupport::VerifiedRaster {
            format: "JPEG".into(),
            lossy: true,
        },
        "WebP" => ExportContainerSupport::VerifiedRaster {
            format: "WebP".into(),
            lossy: true,
        },
        "GIF" => ExportContainerSupport::UnsupportedOrUnverified {
            container: "GIF".into(),
            reason: "Multi-frame GIFs and palette extensions are not verified as flattened single-raster exports.".into(),
        },
        "TIFF" => ExportContainerSupport::UnsupportedOrUnverified {
            container: "TIFF".into(),
            reason: "TIFF multi-IFD and vendor MakerNote structures are not verified for complete stripping.".into(),
        },
        other => ExportContainerSupport::UnsupportedOrUnverified {
            container: other.to_string(),
            reason: "Container format is unrecognized or unsupported for automated privacy export verification.".into(),
        },
    }
}

fn check_region(pixels: &image::DynamicImage, spec: &ExpectedRedaction) -> RedactionCheckResult {
    let (img_w, img_h) = pixels.dimensions();
    let r = spec.region;
    let non_empty = r.width > 0 && r.height > 0;
    let x_end = r.x.saturating_add(r.width);
    let y_end = r.y.saturating_add(r.height);
    let within_bounds = non_empty && x_end <= img_w && y_end <= img_h;
    if !within_bounds {
        return RedactionCheckResult {
            label: spec.label.clone(),
            region: r,
            within_bounds: false,
            all_opaque: false,
            pixels_checked: 0,
            mismatched_pixels: 0,
            max_observed_delta: 255,
            passed: false,
        };
    }

    let rgba = pixels.to_rgba8();
    let mut pixels_checked = 0u64;
    let mut mismatched_pixels = 0u64;
    let mut all_opaque = true;
    let mut max_observed_delta = 0u8;

    for y in r.y..y_end {
        for x in r.x..x_end {
            let p = rgba.get_pixel(x, y).0;
            pixels_checked += 1;
            if p[3] != 255 {
                all_opaque = false;
            }
            let delta = (0..4)
                .map(|i| p[i].abs_diff(spec.expected_rgba[i]))
                .max()
                .unwrap_or(0);
            if delta > max_observed_delta {
                max_observed_delta = delta;
            }
            if delta > spec.max_channel_delta || p[3] != 255 {
                mismatched_pixels += 1;
            }
        }
    }

    let passed = within_bounds && all_opaque && mismatched_pixels == 0;
    RedactionCheckResult {
        label: spec.label.clone(),
        region: r,
        within_bounds,
        all_opaque,
        pixels_checked,
        mismatched_pixels,
        max_observed_delta,
        passed,
    }
}

/// Independently audit an exported file against the original bytes and expected redaction boxes.
pub fn verify_flattened_export(
    original_bytes: &[u8],
    exported_bytes: &[u8],
    profile: &Profile,
    expected_redactions: &[ExpectedRedaction],
) -> ExportVerificationReport {
    let original_provenance = FileProvenance::from_bytes(original_bytes);
    let exported_provenance = FileProvenance::from_bytes(exported_bytes);
    let original_preserved_distinct = original_provenance.sha256 != exported_provenance.sha256;
    let container_support = classify_export_container(exported_bytes);

    let decoded = image::load_from_memory(exported_bytes).ok();
    let (
        flattened_opaque_raster,
        residual_metadata_findings,
        residual_code_or_text_findings,
        redaction_checks,
        not_examined,
    ) = if let Some(pixels) = decoded {
        let opaque = pixels.to_rgba8().pixels().all(|p| p.0[3] == 255);
        let report = scan(
            ScanInput {
                bytes: exported_bytes,
                pixels: &pixels,
                ocr_text: None,
                extra_text: vec![],
            },
            profile,
        );
        let mut meta_findings = Vec::new();
        let mut code_findings = Vec::new();
        for f in report.findings {
            match f.source {
                crate::Source::Metadata => meta_findings.push(f),
                crate::Source::Barcode | crate::Source::Text | crate::Source::Ocr => {
                    code_findings.push(f)
                }
                _ => {}
            }
        }
        let checks = expected_redactions
            .iter()
            .map(|spec| check_region(&pixels, spec))
            .collect::<Vec<_>>();
        (
            opaque,
            meta_findings,
            code_findings,
            checks,
            report.not_examined,
        )
    } else {
        let meta_report = metadata::inspect(exported_bytes);
        let checks = expected_redactions
            .iter()
            .map(|spec| RedactionCheckResult {
                label: spec.label.clone(),
                region: spec.region,
                within_bounds: false,
                all_opaque: false,
                pixels_checked: 0,
                mismatched_pixels: 0,
                max_observed_delta: 255,
                passed: false,
            })
            .collect::<Vec<_>>();
        (false, meta_report.findings, Vec::new(), checks, Vec::new())
    };

    let all_redactions_passed = redaction_checks.iter().all(|c| c.passed);
    let export_verified = container_support.is_verified()
        && flattened_opaque_raster
        && original_preserved_distinct
        && residual_metadata_findings.is_empty()
        && residual_code_or_text_findings.is_empty()
        && all_redactions_passed;

    ExportVerificationReport {
        schema_version: 1,
        profile: profile.name.clone(),
        original_provenance,
        exported_provenance,
        original_preserved_distinct,
        container_support,
        flattened_opaque_raster,
        residual_metadata_findings,
        residual_code_or_text_findings,
        redaction_checks,
        not_examined,
        false_positive_notes: vec![
            "Pattern-based text checks can flag benign numeric IDs or non-personal references."
                .into(),
            "Lossy JPEG/WebP compression may introduce subtle edge ringing around solid redaction borders."
                .into(),
            "Standard colour-management metadata differs from identifying EXIF/GPS tags; inspect unexpected metadata findings manually."
                .into(),
        ],
        scope_limitations: vec![
            "Automated verification checks container metadata removal and pixel replacement inside listed redaction regions only."
                .into(),
            "Does not claim protection from visual recognition, voice/style cloning, or machine-learning training on remaining visible content."
                .into(),
            "Experimental adversarial perturbation research is tracked separately and excluded from privacy export verification."
                .into(),
            "Visual review of the exported image is required before sharing."
                .into(),
        ],
        export_verified,
    }
}
