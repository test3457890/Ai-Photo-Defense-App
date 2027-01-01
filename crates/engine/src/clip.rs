//! Experimental CLIP ViT-B/32 feature suppression objective.
//! Independent implementation of the published architecture using Candle autodiff.
//! This is NOT a port or a reproduction of PhotoGuard, FaceOff or FaceShield.
use crate::Objective;
use anyhow::{Result, ensure};
use candle_core::{D, DType, Device, Tensor, Var};
use candle_nn::VarBuilder;

#[derive(Clone, Copy)]
struct Config {
    side: usize,
    patch: usize,
    hidden: usize,
    heads: usize,
    layers: usize,
    intermediate: usize,
    projection: usize,
}
impl Config {
    const BASE: Self = Self {
        side: 224,
        patch: 32,
        hidden: 768,
        heads: 12,
        layers: 12,
        intermediate: 3072,
        projection: 512,
    };
}

pub struct ClipObjective {
    vb: VarBuilder<'static>,
    config: Config,
    width: usize,
    height: usize,
    indices: [Tensor; 4],
    coefficients: [Tensor; 4],
}
impl ClipObjective {
    /// Call only with a checksum-verified safetensors snapshot and reviewed license.
    /// Resizes with differentiable bilinear sampling, preserving source dimensions on output.
    pub fn from_bytes(bytes: Vec<u8>, width: usize, height: usize) -> Result<Self> {
        let vb = VarBuilder::from_buffered_safetensors(bytes, DType::F32, &Device::Cpu)?;
        Self::new(vb, Config::BASE, width, height)
    }
    fn build_bilinear_grid(
        width: usize,
        height: usize,
        side: usize,
        x_off: f32,
        y_off: f32,
        crop_scale: f32,
    ) -> Result<([Tensor; 4], [Tensor; 4])> {
        let mut indices: [Vec<u32>; 4] = std::array::from_fn(|_| Vec::new());
        let mut coefficients: [Vec<f32>; 4] = std::array::from_fn(|_| Vec::new());
        let crop_w = width as f32 * crop_scale;
        let crop_h = height as f32 * crop_scale;
        let start_x = width as f32 * x_off;
        let start_y = height as f32 * y_off;
        for y in 0..side {
            for x in 0..side {
                let fx = (start_x + (x as f32 + 0.5) * crop_w / side as f32 - 0.5)
                    .clamp(0., (width - 1) as f32);
                let fy = (start_y + (y as f32 + 0.5) * crop_h / side as f32 - 0.5)
                    .clamp(0., (height - 1) as f32);
                let x0 = fx.floor() as usize;
                let y0 = fy.floor() as usize;
                let x1 = (x0 + 1).min(width - 1);
                let y1 = (y0 + 1).min(height - 1);
                let dx = fx - x0 as f32;
                let dy = fy - y0 as f32;
                for c in 0..3 {
                    for (i, (xx, yy, w)) in [
                        (x0, y0, (1. - dx) * (1. - dy)),
                        (x1, y0, dx * (1. - dy)),
                        (x0, y1, (1. - dx) * dy),
                        (x1, y1, dx * dy),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        indices[i].push(((yy * width + xx) * 3 + c) as u32);
                        coefficients[i].push(w);
                    }
                }
            }
        }
        let indices = indices
            .map(|x| Tensor::from_vec(x, side * side * 3, &Device::Cpu))
            .into_iter()
            .collect::<candle_core::Result<Vec<_>>>()?
            .try_into()
            .unwrap();
        let coefficients = coefficients
            .map(|x| Tensor::from_vec(x, side * side * 3, &Device::Cpu))
            .into_iter()
            .collect::<candle_core::Result<Vec<_>>>()?
            .try_into()
            .unwrap();
        Ok((indices, coefficients))
    }
    fn new(vb: VarBuilder<'static>, config: Config, width: usize, height: usize) -> Result<Self> {
        ensure!(
            width > 0
                && height > 0
                && width <= 4096
                && height <= 4096
                && width * height <= 1_048_576,
            "Experimental CLIP input limit: 1 megapixel, 4096 per side"
        );
        let (indices, coefficients) =
            Self::build_bilinear_grid(width, height, config.side, 0.0, 0.0, 1.0)?;
        Ok(Self {
            vb,
            config,
            width,
            height,
            indices,
            coefficients,
        })
    }
    fn norm(&self, x: &Tensor, prefix: &str) -> candle_core::Result<Tensor> {
        let mean = x.mean_keepdim(D::Minus1)?;
        let centered = x.broadcast_sub(&mean)?;
        let variance = centered.sqr()?.mean_keepdim(D::Minus1)?;
        let x = centered.broadcast_div(&(variance + 1e-5)?.sqrt()?)?;
        x.broadcast_mul(
            &self
                .vb
                .get(self.config.hidden, &format!("{prefix}.weight"))?,
        )?
        .broadcast_add(&self.vb.get(self.config.hidden, &format!("{prefix}.bias"))?)
    }
    fn linear(
        &self,
        x: &Tensor,
        prefix: &str,
        output: usize,
        input: usize,
        bias: bool,
    ) -> candle_core::Result<Tensor> {
        let y = x.matmul(
            &self
                .vb
                .get((output, input), &format!("{prefix}.weight"))?
                .t()?,
        )?;
        if bias {
            y.broadcast_add(&self.vb.get(output, &format!("{prefix}.bias"))?)
        } else {
            Ok(y)
        }
    }
    fn features(&self, input: &Tensor) -> candle_core::Result<Tensor> {
        let (cls, _) = self.features_with_grid(input, &self.indices, &self.coefficients)?;
        Ok(cls)
    }
    fn features_with_grid(
        &self,
        input: &Tensor,
        indices: &[Tensor; 4],
        coefficients: &[Tensor; 4],
    ) -> candle_core::Result<(Tensor, Tensor)> {
        let c = self.config;
        let g = c.side / c.patch;
        let tokens = g * g + 1;
        let mut sampled = input.index_select(&indices[0], 0)?.mul(&coefficients[0])?;
        for i in 1..4 {
            sampled = sampled.add(&input.index_select(&indices[i], 0)?.mul(&coefficients[i])?)?;
        }
        let x = sampled.reshape((c.side, c.side, 3))?;
        let mean = Tensor::new(&[0.48145466f32, 0.4578275, 0.40821073], &Device::Cpu)?;
        let std = Tensor::new(&[0.26862954f32, 0.2613026, 0.2757771], &Device::Cpu)?;
        let x = x
            .broadcast_sub(&mean)?
            .broadcast_div(&std)?
            .permute((2, 0, 1))?
            .reshape((3, g, c.patch, g, c.patch))?
            .permute((1, 3, 0, 2, 4))?
            .contiguous()?
            .reshape((g * g, 3 * c.patch * c.patch))?;
        let kernel = self
            .vb
            .get(
                (c.hidden, 3, c.patch, c.patch),
                "vision_model.embeddings.patch_embedding.weight",
            )?
            .reshape((c.hidden, 3 * c.patch * c.patch))?;
        let patches = x.matmul(&kernel.t()?)?;
        let cls = self
            .vb
            .get(c.hidden, "vision_model.embeddings.class_embedding")?
            .unsqueeze(0)?;
        let x = Tensor::cat(&[&cls, &patches], 0)?.add(&self.vb.get(
            (tokens, c.hidden),
            "vision_model.embeddings.position_embedding.weight",
        )?)?;
        let mut x = self.norm(&x, "vision_model.pre_layrnorm")?;
        for layer in 0..c.layers {
            let p = format!("vision_model.encoder.layers.{layer}");
            let n = self.norm(&x, &format!("{p}.layer_norm1"))?;
            let q = self
                .linear(
                    &n,
                    &format!("{p}.self_attn.q_proj"),
                    c.hidden,
                    c.hidden,
                    true,
                )?
                .reshape((tokens, c.heads, c.hidden / c.heads))?
                .transpose(0, 1)?
                .contiguous()?;
            let k = self
                .linear(
                    &n,
                    &format!("{p}.self_attn.k_proj"),
                    c.hidden,
                    c.hidden,
                    true,
                )?
                .reshape((tokens, c.heads, c.hidden / c.heads))?
                .transpose(0, 1)?
                .contiguous()?;
            let v = self
                .linear(
                    &n,
                    &format!("{p}.self_attn.v_proj"),
                    c.hidden,
                    c.hidden,
                    true,
                )?
                .reshape((tokens, c.heads, c.hidden / c.heads))?
                .transpose(0, 1)?
                .contiguous()?;
            let scores = (q.matmul(&k.transpose(1, 2)?.contiguous()?)?
                / (c.hidden as f64 / c.heads as f64).sqrt())?;
            let attended = candle_nn::ops::softmax(&scores, D::Minus1)?
                .matmul(&v)?
                .transpose(0, 1)?
                .contiguous()?
                .reshape((tokens, c.hidden))?;
            x = x.add(&self.linear(
                &attended,
                &format!("{p}.self_attn.out_proj"),
                c.hidden,
                c.hidden,
                true,
            )?)?;
            let n = self.norm(&x, &format!("{p}.layer_norm2"))?;
            let hidden =
                self.linear(&n, &format!("{p}.mlp.fc1"), c.intermediate, c.hidden, true)?;
            let activated = quick_gelu(&hidden)?;
            x = x.add(&self.linear(
                &activated,
                &format!("{p}.mlp.fc2"),
                c.hidden,
                c.intermediate,
                true,
            )?)?;
        }
        let pooled = self.norm(&x.narrow(0, 0, 1)?, "vision_model.post_layernorm")?;
        let cls_proj = self.linear(&pooled, "visual_projection", c.projection, c.hidden, false)?;
        let patches = x.narrow(0, 1, g * g)?;
        Ok((cls_proj, patches))
    }
    pub fn feature_energy(&self, input: &[f32]) -> Result<f32> {
        ensure!(
            input.len() == self.width * self.height * 3,
            "Model input shape mismatch"
        );
        let x = Tensor::from_slice(input, input.len(), &Device::Cpu)?;
        Ok(self.features(&x)?.sqr()?.mean_all()?.to_scalar()?)
    }

    /// Computes the L2-normalized CLIP visual embedding vector for `input`.
    pub fn normalized_embedding(&self, input: &[f32]) -> Result<Vec<f32>> {
        ensure!(
            input.len() == self.width * self.height * 3,
            "Model input shape mismatch"
        );
        let x = Tensor::from_slice(input, input.len(), &Device::Cpu)?;
        let feat = self.features(&x)?.flatten_all()?;
        let norm = feat.sqr()?.sum_all()?.sqrt()?.to_scalar::<f32>()?;
        let vec = feat.to_vec1::<f32>()?;
        if norm > 1e-8 {
            Ok(vec.into_iter().map(|v| v / norm).collect())
        } else {
            Ok(vec)
        }
    }

    /// Computes cosine similarity in `[-1.0, 1.0]` between two images under CLIP ViT-B/32.
    pub fn cosine_similarity(&self, a: &[f32], b: &[f32]) -> Result<f32> {
        let ea = self.normalized_embedding(a)?;
        let eb = self.normalized_embedding(b)?;
        let dot: f32 = ea.iter().zip(eb.iter()).map(|(x, y)| x * y).sum();
        Ok(dot.clamp(-1.0, 1.0))
    }
}

fn quick_gelu(hidden: &Tensor) -> candle_core::Result<Tensor> {
    // Candle's sigmoid keeps the backward pass finite for large negative
    // activations, where the exp(-x) formulation can overflow.
    hidden.mul(&candle_nn::ops::sigmoid(&(hidden * 1.702)?)?)
}

/// Hardened CLIP objective that minimizes cosine similarity to the original image's
/// L2-normalized embedding (rather than merely shrinking unnormalized feature energy),
/// with optional Expectation over Transformation (EoT) jitter for compression/crop resilience.
pub struct ClipCosineObjective {
    clip: ClipObjective,
    target_norm_emb: Tensor,
    target_norm_patches: Tensor,
    eot_grids: Vec<([Tensor; 4], [Tensor; 4])>,
    eot_jitter: bool,
    step_counter: std::sync::atomic::AtomicU64,
}

impl ClipCosineObjective {
    pub fn new(clip: ClipObjective, original: &[f32], eot_jitter: bool) -> Result<Self> {
        ensure!(
            original.len() == clip.width * clip.height * 3,
            "Model input shape mismatch"
        );
        let x_orig = Tensor::from_slice(original, original.len(), &Device::Cpu)?;
        let (cls, patches) = clip.features_with_grid(&x_orig, &clip.indices, &clip.coefficients)?;
        let cls_flat = cls.flatten_all()?;
        let cls_norm = (cls_flat.sqr()?.sum_all()? + 1e-8)?.sqrt()?;
        let target_norm_emb = cls_flat
            .broadcast_div(&cls_norm)?
            .reshape((1, clip.config.projection))?;
        let p_norm = (patches.sqr()?.sum_keepdim(D::Minus1)? + 1e-8)?.sqrt()?;
        let target_norm_patches = patches.broadcast_div(&p_norm)?;

        let mut eot_grids = Vec::new();
        if eot_jitter {
            for (x_off, y_off, scale) in [
                (0.0f32, 0.0f32, 1.0f32),
                (0.03, 0.03, 0.94),
                (0.0, 0.0, 0.95),
                (0.05, 0.05, 0.95),
            ] {
                eot_grids.push(ClipObjective::build_bilinear_grid(
                    clip.width,
                    clip.height,
                    clip.config.side,
                    x_off,
                    y_off,
                    scale,
                )?);
            }
        }
        Ok(Self {
            clip,
            target_norm_emb,
            target_norm_patches,
            eot_grids,
            eot_jitter,
            step_counter: std::sync::atomic::AtomicU64::new(0),
        })
    }

    pub fn clip(&self) -> &ClipObjective {
        &self.clip
    }
}

impl Objective for ClipCosineObjective {
    fn name(&self) -> &str {
        if self.eot_jitter {
            "clip-vit-b32-cosine-eot-patch-divergence"
        } else {
            "clip-vit-b32-cosine-divergence"
        }
    }

    fn loss_gradient(&self, input: &[f32]) -> Result<(f32, Vec<f32>)> {
        ensure!(
            input.len() == self.clip.width * self.clip.height * 3,
            "Model input shape mismatch"
        );
        let x = Var::from_slice(input, input.len(), &Device::Cpu)?;
        let mut x_in = x.as_tensor().clone();
        let (indices, coefficients, use_patch_loss) =
            if self.eot_jitter && !self.eot_grids.is_empty() {
                // Deterministic per-step spatial crop + gain/bias EoT proxy
                let s = self
                    .step_counter
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let scale = 0.96 + ((s % 5) as f32) * 0.02; // [0.96, 1.04]
                let bias = (((s * 7) % 5) as f32 - 2.0) * 0.005;
                x_in = ((x_in * (scale as f64))? + (bias as f64))?;
                let grid_idx = (s as usize) % self.eot_grids.len();
                let g = &self.eot_grids[grid_idx];
                (&g.0, &g.1, grid_idx == 0)
            } else {
                (&self.clip.indices, &self.clip.coefficients, false)
            };
        let (feat, patches) = self.clip.features_with_grid(&x_in, indices, coefficients)?;
        let norm = (feat.sqr()?.sum_all()? + 1e-8)?.sqrt()?;
        let norm_feat = feat.broadcast_div(&norm)?;
        let cos_sim = norm_feat.mul(&self.target_norm_emb)?.sum_all()?;
        // Optimizer maximizes loss; combine global CLS + spatially aligned patch divergence.
        let loss = if use_patch_loss {
            let p_norm = (patches.sqr()?.sum_keepdim(D::Minus1)? + 1e-8)?.sqrt()?;
            let norm_patches = patches.broadcast_div(&p_norm)?;
            let patch_cos = norm_patches
                .mul(&self.target_norm_patches)?
                .sum(D::Minus1)?
                .mean_all()?;
            let combined_cos = ((cos_sim * 0.70)? + (patch_cos * 0.30)?)?;
            (combined_cos.neg()? + 1.0)?
        } else {
            (cos_sim.neg()? + 1.0)?
        };
        let gradient = loss
            .backward()?
            .remove(&x)
            .ok_or_else(|| anyhow::anyhow!("Model produced no input gradient"))?;
        Ok((loss.to_scalar()?, gradient.to_vec1()?))
    }
}
impl Objective for ClipObjective {
    fn name(&self) -> &str {
        "experimental-clip-vit-b32-feature-suppression"
    }
    fn loss_gradient(&self, input: &[f32]) -> Result<(f32, Vec<f32>)> {
        ensure!(
            input.len() == self.width * self.height * 3,
            "Model input shape mismatch"
        );
        let x = Var::from_slice(input, input.len(), &Device::Cpu)?;
        let loss = self.features(&x)?.sqr()?.mean_all()?.neg()?;
        let gradient = loss
            .backward()?
            .remove(&x)
            .ok_or_else(|| anyhow::anyhow!("Model produced no input gradient"))?;
        Ok((loss.to_scalar()?, gradient.to_vec1()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    #[test]
    fn quick_gelu_extreme_activations_have_finite_gradients() {
        let x = Var::from_slice(&[-100.0f32, -10.0, 0.0, 10.0, 100.0], 5, &Device::Cpu).unwrap();
        let output = quick_gelu(x.as_tensor()).unwrap().to_vec1::<f32>().unwrap();
        for (input, actual) in [-100.0f32, -10.0, 0.0, 10.0, 100.0].into_iter().zip(output) {
            let reference = input / (1.0 + (-1.702 * input as f64).exp()) as f32;
            assert!((actual - reference).abs() < 1e-5);
        }
        let loss = quick_gelu(x.as_tensor()).unwrap().sum_all().unwrap();
        let gradient = loss.backward().unwrap().remove(&x).unwrap();
        assert!(
            gradient
                .to_vec1::<f32>()
                .unwrap()
                .iter()
                .all(|v| v.is_finite())
        );
    }
    fn tiny() -> ClipObjective {
        let c = Config {
            side: 4,
            patch: 2,
            hidden: 8,
            heads: 2,
            layers: 1,
            intermediate: 12,
            projection: 4,
        };
        let mut weights = HashMap::new();
        let mut insert = |name: String, dims: Vec<usize>, norm: bool| {
            let n = dims.iter().product::<usize>();
            let data: Vec<f32> = (0..n)
                .map(|i| {
                    if norm {
                        1.
                    } else {
                        ((i * 17 % 101) as f32 - 50.) * 0.002
                    }
                })
                .collect();
            weights.insert(name, Tensor::from_vec(data, dims, &Device::Cpu).unwrap());
        };
        insert(
            "vision_model.embeddings.patch_embedding.weight".into(),
            vec![8, 3, 2, 2],
            false,
        );
        insert(
            "vision_model.embeddings.class_embedding".into(),
            vec![8],
            false,
        );
        insert(
            "vision_model.embeddings.position_embedding.weight".into(),
            vec![5, 8],
            false,
        );
        for p in [
            "vision_model.pre_layrnorm",
            "vision_model.post_layernorm",
            "vision_model.encoder.layers.0.layer_norm1",
            "vision_model.encoder.layers.0.layer_norm2",
        ] {
            insert(format!("{p}.weight"), vec![8], true);
            insert(format!("{p}.bias"), vec![8], false);
        }
        for name in ["q_proj", "k_proj", "v_proj", "out_proj"] {
            let p = format!("vision_model.encoder.layers.0.self_attn.{name}");
            insert(format!("{p}.weight"), vec![8, 8], false);
            insert(format!("{p}.bias"), vec![8], false);
        }
        for (name, out, input) in [("fc1", 12, 8), ("fc2", 8, 12)] {
            let p = format!("vision_model.encoder.layers.0.mlp.{name}");
            insert(format!("{p}.weight"), vec![out, input], false);
            insert(format!("{p}.bias"), vec![out], false);
        }
        insert("visual_projection.weight".into(), vec![4, 8], false);
        ClipObjective::new(
            VarBuilder::from_tensors(weights, DType::F32, &Device::Cpu),
            c,
            6,
            5,
        )
        .unwrap()
    }
    #[test]
    fn input_gradient_matches_finite_difference() {
        let m = tiny();
        let mut x: Vec<f32> = (0..90).map(|i| 0.3 + (i % 7) as f32 * 0.03).collect();
        let (_, g) = m.loss_gradient(&x).unwrap();
        assert!(g.iter().any(|g| g.abs() > 1e-8));
        for i in [0, 31, 76] {
            let base = x[i];
            x[i] = base + 0.001;
            let plus = -m.feature_energy(&x).unwrap();
            x[i] = base - 0.001;
            let minus = -m.feature_energy(&x).unwrap();
            x[i] = base;
            let numeric = (plus - minus) / 0.002;
            assert!((g[i] - numeric).abs() < 0.0001, "{} != {}", g[i], numeric);
        }
    }

    #[test]
    fn cosine_divergence_beats_feature_energy_suppression() {
        let orig: Vec<f32> = (0..16 * 16 * 3)
            .map(|i| 0.25 + ((i * 13) % 37) as f32 * 0.015)
            .collect();
        let make_tiny = || {
            let c = Config {
                side: 4,
                patch: 2,
                hidden: 8,
                heads: 2,
                layers: 1,
                intermediate: 12,
                projection: 4,
            };
            let mut weights = HashMap::new();
            let mut insert = |name: String, dims: Vec<usize>, scale: f32, norm: bool| {
                let n = dims.iter().product::<usize>();
                let data: Vec<f32> = (0..n)
                    .map(|i| {
                        if norm {
                            1.
                        } else {
                            (((i * 17 % 101) as f32 - 50.) / 50.0) * scale
                        }
                    })
                    .collect();
                weights.insert(name, Tensor::from_vec(data, dims, &Device::Cpu).unwrap());
            };
            insert(
                "vision_model.embeddings.patch_embedding.weight".into(),
                vec![8, 3, 2, 2],
                1.0,
                false,
            );
            insert(
                "vision_model.embeddings.class_embedding".into(),
                vec![8],
                0.01,
                false,
            );
            insert(
                "vision_model.embeddings.position_embedding.weight".into(),
                vec![5, 8],
                0.01,
                false,
            );
            for p in [
                "vision_model.pre_layrnorm",
                "vision_model.post_layernorm",
                "vision_model.encoder.layers.0.layer_norm1",
                "vision_model.encoder.layers.0.layer_norm2",
            ] {
                insert(format!("{p}.weight"), vec![8], 0.0, true);
                insert(format!("{p}.bias"), vec![8], 0.0, false);
            }
            for name in ["q_proj", "k_proj"] {
                let p = format!("vision_model.encoder.layers.0.self_attn.{name}");
                insert(format!("{p}.weight"), vec![8, 8], 0.05, false);
                insert(format!("{p}.bias"), vec![8], 0.0, false);
            }
            for name in ["v_proj", "out_proj"] {
                let p = format!("vision_model.encoder.layers.0.self_attn.{name}");
                insert(format!("{p}.weight"), vec![8, 8], 0.5, false);
                insert(format!("{p}.bias"), vec![8], 0.0, false);
            }
            for (name, out, input) in [("fc1", 12, 8), ("fc2", 8, 12)] {
                let p = format!("vision_model.encoder.layers.0.mlp.{name}");
                insert(format!("{p}.weight"), vec![out, input], 1.0, false);
                insert(format!("{p}.bias"), vec![out], 0.0, false);
            }
            insert("visual_projection.weight".into(), vec![4, 8], 1.0, false);
            ClipObjective::new(
                VarBuilder::from_tensors(weights, DType::F32, &Device::Cpu),
                c,
                16,
                16,
            )
            .unwrap()
        };

        let cancel = std::sync::atomic::AtomicBool::new(false);
        let old_obj = make_tiny();
        let old_out = crate::optimize(
            &orig,
            &[crate::WeightedObjective {
                objective: &old_obj,
                weight: 1.0,
            }],
            crate::Settings {
                epsilon: 16. / 255.,
                step_size: 2. / 255.,
                steps: 15,
                fidelity_penalty: 0.02,
            },
            &cancel,
        )
        .unwrap();
        let old_cos = old_obj.cosine_similarity(&orig, &old_out.pixels).unwrap();

        let new_obj = ClipCosineObjective::new(make_tiny(), &orig, true).unwrap();
        let new_out = crate::optimize_hardened(
            &orig,
            16,
            16,
            &[crate::WeightedObjective {
                objective: &new_obj,
                weight: 1.0,
            }],
            crate::HardenedSettings {
                base: crate::Settings {
                    epsilon: 16. / 255.,
                    step_size: 2. / 255.,
                    steps: 15,
                    fidelity_penalty: 0.02,
                },
                momentum: 0.9,
                ti_radius: 1,
                adaptive_texture_mask: false,
                frequency_projection: true,
                max_dct_band: 6,
            },
            None,
            &cancel,
        )
        .unwrap();
        let new_cos = new_obj
            .clip()
            .cosine_similarity(&orig, &new_out.pixels)
            .unwrap();
        assert!(
            new_cos < old_cos,
            "Expected hardened cosine-EoT ({new_cos:.8}) < legacy energy suppression ({old_cos:.8})"
        );
    }
}
