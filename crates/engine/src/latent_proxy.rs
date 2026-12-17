//! Differentiable multi-scale spatial & latent-proxy disruption objective.
//!
//! Pure-Rust surrogate that models multi-resolution patch-level contrast and
//! directional edge responses (1x, 2x, 4x pyramid) without requiring external
//! diffusion/VAE weights. Maximizes feature-space divergence from the original
//! image to complement global CLIP and 8x8 DCT frequency objectives.

use crate::Objective;
use anyhow::{Result, ensure};

/// Differentiable multi-scale spatial structure divergence objective.
pub struct MultiScaleLatentProxyObjective {
    original_features: Vec<Vec<f32>>,
    width: usize,
    height: usize,
    scales: Vec<usize>,
}

impl MultiScaleLatentProxyObjective {
    /// Builds a multi-scale spatial objective for an RGB `[0, 1]` image.
    pub fn new(original: &[f32], width: usize, height: usize) -> Result<Self> {
        ensure!(
            width >= 4 && height >= 4 && original.len() == width * height * 3,
            "MultiScaleLatentProxyObjective requires at least 4x4 RGB input"
        );
        let mut scales = vec![1usize];
        if width >= 8 && height >= 8 {
            scales.push(2);
        }
        if width >= 16 && height >= 16 {
            scales.push(4);
        }
        let original_features = scales
            .iter()
            .map(|&s| {
                let (ds, dw, dh) = downsample_box(original, width, height, s);
                extract_directional_features(&ds, dw, dh)
            })
            .collect();

        Ok(Self {
            original_features,
            width,
            height,
            scales,
        })
    }
}

impl Objective for MultiScaleLatentProxyObjective {
    fn name(&self) -> &str {
        "multi-scale-latent-proxy-divergence"
    }

    fn loss_gradient(&self, input: &[f32]) -> Result<(f32, Vec<f32>)> {
        ensure!(
            input.len() == self.width * self.height * 3,
            "MultiScaleLatentProxyObjective input length mismatch"
        );

        let mut total_loss = 0.0f32;
        let mut total_grad = vec![0.0f32; input.len()];
        let num_scales = self.scales.len() as f32;

        for (scale_idx, &s) in self.scales.iter().enumerate() {
            let (ds, dw, dh) = downsample_box(input, self.width, self.height, s);
            let feat = extract_directional_features(&ds, dw, dh);
            let orig_feat = &self.original_features[scale_idx];
            let n = feat.len() as f32;

            let mut d_feat = vec![0.0f32; feat.len()];
            let mut scale_loss = 0.0f32;
            for i in 0..feat.len() {
                let diff = feat[i] - orig_feat[i];
                scale_loss += 0.5 * diff * diff / n;
                d_feat[i] = diff / (n * num_scales);
            }
            total_loss += scale_loss / num_scales;

            let d_ds = backprop_directional_features(&d_feat, dw, dh);
            upsample_box_grad(&d_ds, dw, dh, s, self.width, self.height, &mut total_grad);
        }

        Ok((total_loss, total_grad))
    }
}

fn downsample_box(
    src: &[f32],
    width: usize,
    height: usize,
    factor: usize,
) -> (Vec<f32>, usize, usize) {
    if factor <= 1 {
        return (src.to_vec(), width, height);
    }
    let dw = (width / factor).max(1);
    let dh = (height / factor).max(1);
    let inv_area = 1.0f32 / (factor * factor) as f32;
    let mut out = vec![0.0f32; dw * dh * 3];

    for dy in 0..dh {
        for dx in 0..dw {
            let mut acc = [0.0f32; 3];
            for oy in 0..factor {
                let sy = dy * factor + oy;
                for ox in 0..factor {
                    let sx = dx * factor + ox;
                    let idx = (sy * width + sx) * 3;
                    acc[0] += src[idx];
                    acc[1] += src[idx + 1];
                    acc[2] += src[idx + 2];
                }
            }
            let out_idx = (dy * dw + dx) * 3;
            out[out_idx] = acc[0] * inv_area;
            out[out_idx + 1] = acc[1] * inv_area;
            out[out_idx + 2] = acc[2] * inv_area;
        }
    }
    (out, dw, dh)
}

fn upsample_box_grad(
    d_ds: &[f32],
    dw: usize,
    dh: usize,
    factor: usize,
    width: usize,
    height: usize,
    dst_grad: &mut [f32],
) {
    if factor <= 1 {
        for (dst, &g) in dst_grad.iter_mut().zip(d_ds.iter()) {
            *dst += g;
        }
        return;
    }
    let inv_area = 1.0f32 / (factor * factor) as f32;
    for dy in 0..dh {
        for dx in 0..dw {
            let ds_idx = (dy * dw + dx) * 3;
            let g0 = d_ds[ds_idx] * inv_area;
            let g1 = d_ds[ds_idx + 1] * inv_area;
            let g2 = d_ds[ds_idx + 2] * inv_area;
            for oy in 0..factor {
                let sy = dy * factor + oy;
                if sy >= height {
                    continue;
                }
                for ox in 0..factor {
                    let sx = dx * factor + ox;
                    if sx >= width {
                        continue;
                    }
                    let idx = (sy * width + sx) * 3;
                    dst_grad[idx] += g0;
                    dst_grad[idx + 1] += g1;
                    dst_grad[idx + 2] += g2;
                }
            }
        }
    }
}

/// Extracts 3-channel directional (horizontal gradient, vertical gradient, local Laplacian)
/// features per pixel: `[gx_r, gx_g, gx_b, gy_r, gy_g, gy_b, lap_r, lap_g, lap_b]`.
fn extract_directional_features(img: &[f32], width: usize, height: usize) -> Vec<f32> {
    let mut feat = vec![0.0f32; width * height * 9];
    for y in 0..height {
        let ym = y.saturating_sub(1);
        let yp = (y + 1).min(height - 1);
        for x in 0..width {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(width - 1);
            let c_idx = (y * width + x) * 3;
            let l_idx = (y * width + xm) * 3;
            let r_idx = (y * width + xp) * 3;
            let u_idx = (ym * width + x) * 3;
            let d_idx = (yp * width + x) * 3;
            let f_idx = (y * width + x) * 9;

            for ch in 0..3 {
                let c = img[c_idx + ch];
                let l = img[l_idx + ch];
                let r = img[r_idx + ch];
                let u = img[u_idx + ch];
                let d = img[d_idx + ch];
                feat[f_idx + ch] = 0.5 * (r - l);
                feat[f_idx + 3 + ch] = 0.5 * (d - u);
                feat[f_idx + 6 + ch] = 0.25 * (l + r + u + d) - c;
            }
        }
    }
    feat
}

fn backprop_directional_features(d_feat: &[f32], width: usize, height: usize) -> Vec<f32> {
    let mut d_img = vec![0.0f32; width * height * 3];
    for y in 0..height {
        let ym = y.saturating_sub(1);
        let yp = (y + 1).min(height - 1);
        for x in 0..width {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(width - 1);
            let c_idx = (y * width + x) * 3;
            let l_idx = (y * width + xm) * 3;
            let r_idx = (y * width + xp) * 3;
            let u_idx = (ym * width + x) * 3;
            let d_idx = (yp * width + x) * 3;
            let f_idx = (y * width + x) * 9;

            for ch in 0..3 {
                let d_gx = d_feat[f_idx + ch];
                let d_gy = d_feat[f_idx + 3 + ch];
                let d_lap = d_feat[f_idx + 6 + ch];

                d_img[r_idx + ch] += 0.5 * d_gx + 0.25 * d_lap;
                d_img[l_idx + ch] += -0.5 * d_gx + 0.25 * d_lap;
                d_img[d_idx + ch] += 0.5 * d_gy + 0.25 * d_lap;
                d_img[u_idx + ch] += -0.5 * d_gy + 0.25 * d_lap;
                d_img[c_idx + ch] -= d_lap;
            }
        }
    }
    d_img
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latent_proxy_gradient_matches_finite_difference() {
        let w = 16;
        let h = 16;
        let original: Vec<f32> = (0..(w * h * 3))
            .map(|i| ((i * 37) % 251) as f32 / 255.0)
            .collect();
        let mut perturbed = original.clone();
        for (i, p) in perturbed.iter_mut().enumerate() {
            *p = (*p + if i % 2 == 0 { 0.02 } else { -0.02 }).clamp(0.0, 1.0);
        }

        let obj = MultiScaleLatentProxyObjective::new(&original, w, h).unwrap();
        let (loss, grad) = obj.loss_gradient(&perturbed).unwrap();
        assert!(loss > 0.0);

        let eps = 1e-4f32;
        for idx in [0, 51, 200, 500] {
            let mut plus = perturbed.clone();
            let mut minus = perturbed.clone();
            plus[idx] += eps;
            minus[idx] -= eps;
            let (lp, _) = obj.loss_gradient(&plus).unwrap();
            let (lm, _) = obj.loss_gradient(&minus).unwrap();
            let fd = (lp - lm) / (2.0 * eps);
            assert!(
                (grad[idx] - fd).abs() < 1e-4,
                "idx {idx}: analytical {} vs fd {fd}",
                grad[idx]
            );
        }
    }
}
