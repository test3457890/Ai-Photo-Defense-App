//! Differentiable Stable Diffusion / SDXL VAE Encoder surrogate objective.
//!
//! Loads standard Diffusers `AutoencoderKL` encoder weights (`safetensors`) and
//! computes gradients through `encoder.*` via Candle autodiff to maximize
//! latent-space divergence from the original image's posterior mean.

use crate::Objective;
use anyhow::{Result, ensure};
use candle_core::{D, DType, Device, Tensor, Var};
use candle_nn::VarBuilder;

/// Architecture configuration for a Diffusers `AutoencoderKL` encoder.
#[derive(Clone, Copy)]
pub struct VaeConfig {
    pub side: usize,
    pub block_out_channels: [usize; 4],
    pub layers_per_block: usize,
    pub latent_channels: usize,
    pub norm_groups: usize,
}

impl VaeConfig {
    /// Standard SD 1.5 / SDXL VAE encoder channel layout, evaluated at 256x256 for CPU PGD.
    pub const SD_256: Self = Self {
        side: 256,
        block_out_channels: [128, 256, 512, 512],
        layers_per_block: 2,
        latent_channels: 4,
        norm_groups: 32,
    };
}

/// Differentiable VAE encoder objective that pushes the encoded latent mean away
/// from the original image's latent representation.
pub struct VaeEncoderObjective {
    vb: VarBuilder<'static>,
    config: VaeConfig,
    width: usize,
    height: usize,
    indices: [Tensor; 4],
    coefficients: [Tensor; 4],
    target_norm_latent: Tensor,
}

impl VaeEncoderObjective {
    /// Loads a checksum-verified Diffusers VAE `safetensors` snapshot.
    pub fn from_bytes(
        bytes: Vec<u8>,
        original: &[f32],
        width: usize,
        height: usize,
    ) -> Result<Self> {
        let vb = VarBuilder::from_buffered_safetensors(bytes, DType::F32, &Device::Cpu)?;
        Self::new(vb, VaeConfig::SD_256, original, width, height)
    }

    fn new(
        vb: VarBuilder<'static>,
        config: VaeConfig,
        original: &[f32],
        width: usize,
        height: usize,
    ) -> Result<Self> {
        ensure!(
            width > 0
                && height > 0
                && width <= 4096
                && height <= 4096
                && width * height <= 4_194_304
                && original.len() == width * height * 3,
            "VAE encoder input must be valid RGB <= 4MP"
        );
        let (indices, coefficients) = build_bilinear_grid(width, height, config.side)?;
        let x_orig = Tensor::from_slice(original, original.len(), &Device::Cpu)?;
        let latent = encode_latent(&vb, &config, &x_orig, &indices, &coefficients)?;
        let flat = latent.flatten_all()?;
        let norm = (flat.sqr()?.sum_all()? + 1e-8)?.sqrt()?;
        let target_norm_latent = flat.broadcast_div(&norm)?;
        Ok(Self {
            vb,
            config,
            width,
            height,
            indices,
            coefficients,
            target_norm_latent,
        })
    }

    /// Computes cosine similarity in `[-1.0, 1.0]` between two images in VAE latent space.
    pub fn latent_cosine_similarity(&self, a: &[f32], b: &[f32]) -> Result<f32> {
        ensure!(
            a.len() == self.width * self.height * 3 && b.len() == self.width * self.height * 3,
            "VAE input shape mismatch"
        );
        let ta = Tensor::from_slice(a, a.len(), &Device::Cpu)?;
        let tb = Tensor::from_slice(b, b.len(), &Device::Cpu)?;
        let la = encode_latent(
            &self.vb,
            &self.config,
            &ta,
            &self.indices,
            &self.coefficients,
        )?
        .flatten_all()?;
        let lb = encode_latent(
            &self.vb,
            &self.config,
            &tb,
            &self.indices,
            &self.coefficients,
        )?
        .flatten_all()?;
        let na = (la.sqr()?.sum_all()? + 1e-8)?.sqrt()?;
        let nb = (lb.sqr()?.sum_all()? + 1e-8)?.sqrt()?;
        let cos = la
            .broadcast_div(&na)?
            .mul(&lb.broadcast_div(&nb)?)?
            .sum_all()?
            .to_scalar::<f32>()?;
        Ok(cos.clamp(-1.0, 1.0))
    }
}

impl Objective for VaeEncoderObjective {
    fn name(&self) -> &str {
        "sd-vae-encoder-latent-divergence"
    }

    fn loss_gradient(&self, input: &[f32]) -> Result<(f32, Vec<f32>)> {
        ensure!(
            input.len() == self.width * self.height * 3,
            "VAE input shape mismatch"
        );
        let x = Var::from_slice(input, input.len(), &Device::Cpu)?;
        let latent = encode_latent(
            &self.vb,
            &self.config,
            x.as_tensor(),
            &self.indices,
            &self.coefficients,
        )?
        .flatten_all()?;
        let norm = (latent.sqr()?.sum_all()? + 1e-8)?.sqrt()?;
        let norm_latent = latent.broadcast_div(&norm)?;
        let cos_sim = norm_latent.mul(&self.target_norm_latent)?.sum_all()?;
        let loss = (cos_sim.neg()? + 1.0)?;
        let gradient = loss
            .backward()?
            .remove(&x)
            .ok_or_else(|| anyhow::anyhow!("VAE produced no input gradient"))?;
        Ok((loss.to_scalar()?, gradient.to_vec1()?))
    }
}

fn build_bilinear_grid(
    width: usize,
    height: usize,
    side: usize,
) -> Result<([Tensor; 4], [Tensor; 4])> {
    let mut indices: [Vec<u32>; 4] = std::array::from_fn(|_| Vec::new());
    let mut coefficients: [Vec<f32>; 4] = std::array::from_fn(|_| Vec::new());
    for y in 0..side {
        for x in 0..side {
            let fx =
                ((x as f32 + 0.5) * width as f32 / side as f32 - 0.5).clamp(0., (width - 1) as f32);
            let fy = ((y as f32 + 0.5) * height as f32 / side as f32 - 0.5)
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

fn silu(x: &Tensor) -> candle_core::Result<Tensor> {
    let sig = (x.neg()?.exp()? + 1.0)?.recip()?;
    x.mul(&sig)
}

fn group_norm(
    vb: &VarBuilder<'static>,
    x: &Tensor,
    channels: usize,
    groups: usize,
    prefix: &str,
) -> candle_core::Result<Tensor> {
    let (b, c, h, w) = x.dims4()?;
    let g = groups.min(c).max(1);
    let x_g = x.reshape((b, g, c / g, h * w))?;
    let mean = x_g.mean_keepdim(D::Minus1)?.mean_keepdim(2)?;
    let centered = x_g.broadcast_sub(&mean)?;
    let var = centered.sqr()?.mean_keepdim(D::Minus1)?.mean_keepdim(2)?;
    let norm = centered
        .broadcast_div(&(var + 1e-6)?.sqrt()?)?
        .reshape((b, c, h, w))?;
    let weight = vb
        .get(channels, &format!("{prefix}.weight"))?
        .reshape((1, channels, 1, 1))?;
    let bias = vb
        .get(channels, &format!("{prefix}.bias"))?
        .reshape((1, channels, 1, 1))?;
    norm.broadcast_mul(&weight)?.broadcast_add(&bias)
}

fn conv2d(
    vb: &VarBuilder<'static>,
    x: &Tensor,
    (in_c, out_c, k): (usize, usize, usize),
    (padding, stride): (usize, usize),
    prefix: &str,
) -> candle_core::Result<Tensor> {
    let w = vb.get((out_c, in_c, k, k), &format!("{prefix}.weight"))?;
    let b = vb
        .get(out_c, &format!("{prefix}.bias"))?
        .reshape((1, out_c, 1, 1))?;
    x.conv2d(&w, padding, stride, 1, 1)?.broadcast_add(&b)
}

fn resnet_block(
    vb: &VarBuilder<'static>,
    x: &Tensor,
    in_c: usize,
    out_c: usize,
    groups: usize,
    prefix: &str,
) -> candle_core::Result<Tensor> {
    let h = group_norm(vb, x, in_c, groups, &format!("{prefix}.norm1"))?;
    let h = silu(&h)?;
    let h = conv2d(vb, &h, (in_c, out_c, 3), (1, 1), &format!("{prefix}.conv1"))?;
    let h = group_norm(vb, &h, out_c, groups, &format!("{prefix}.norm2"))?;
    let h = silu(&h)?;
    let h = conv2d(
        vb,
        &h,
        (out_c, out_c, 3),
        (1, 1),
        &format!("{prefix}.conv2"),
    )?;
    let residual = if in_c != out_c {
        conv2d(
            vb,
            x,
            (in_c, out_c, 1),
            (0, 1),
            &format!("{prefix}.conv_shortcut"),
        )?
    } else {
        x.clone()
    };
    residual.add(&h)
}

fn linear_or_fallback(
    vb: &VarBuilder<'static>,
    x: &Tensor,
    out_d: usize,
    in_d: usize,
    primary: &str,
    fallback: &str,
) -> candle_core::Result<Tensor> {
    let (w, b) = if vb.contains_tensor(&format!("{primary}.weight")) {
        (
            vb.get((out_d, in_d), &format!("{primary}.weight"))?,
            vb.get(out_d, &format!("{primary}.bias"))?,
        )
    } else {
        (
            vb.get((out_d, in_d), &format!("{fallback}.weight"))?,
            vb.get(out_d, &format!("{fallback}.bias"))?,
        )
    };
    x.matmul(&w.t()?)?.broadcast_add(&b)
}

fn mid_attention(
    vb: &VarBuilder<'static>,
    x: &Tensor,
    channels: usize,
    groups: usize,
    prefix: &str,
) -> candle_core::Result<Tensor> {
    let (b, c, h, w) = x.dims4()?;
    let n = group_norm(vb, x, c, groups, &format!("{prefix}.group_norm"))?;
    let seq = n
        .reshape((b, c, h * w))?
        .transpose(1, 2)?
        .contiguous()?
        .reshape((b * h * w, c))?;
    let q = linear_or_fallback(
        vb,
        &seq,
        c,
        c,
        &format!("{prefix}.to_q"),
        &format!("{prefix}.query"),
    )?;
    let k = linear_or_fallback(
        vb,
        &seq,
        c,
        c,
        &format!("{prefix}.to_k"),
        &format!("{prefix}.key"),
    )?;
    let v = linear_or_fallback(
        vb,
        &seq,
        c,
        c,
        &format!("{prefix}.to_v"),
        &format!("{prefix}.value"),
    )?;
    let scores = (q.matmul(&k.t()?)? / (channels as f64).sqrt())?;
    let attended = candle_nn::ops::softmax(&scores, D::Minus1)?.matmul(&v)?;
    let out = linear_or_fallback(
        vb,
        &attended,
        c,
        c,
        &format!("{prefix}.to_out.0"),
        &format!("{prefix}.proj_attn"),
    )?;
    let out = out
        .reshape((b, h * w, c))?
        .transpose(1, 2)?
        .contiguous()?
        .reshape((b, c, h, w))?;
    x.add(&out)
}

fn encode_latent(
    vb: &VarBuilder<'static>,
    cfg: &VaeConfig,
    input: &Tensor,
    indices: &[Tensor; 4],
    coefficients: &[Tensor; 4],
) -> candle_core::Result<Tensor> {
    let mut sampled = input.index_select(&indices[0], 0)?.mul(&coefficients[0])?;
    for i in 1..4 {
        sampled = sampled.add(&input.index_select(&indices[i], 0)?.mul(&coefficients[i])?)?;
    }
    // Scale [0, 1] -> [-1, 1] and reshape to NCHW (1, 3, side, side).
    let x = ((sampled.reshape((cfg.side, cfg.side, 3))? * 2.0)? - 1.0)?
        .permute((2, 0, 1))?
        .unsqueeze(0)?
        .contiguous()?;

    let mut cur_c = cfg.block_out_channels[0];
    let mut h = conv2d(vb, &x, (3, cur_c, 3), (1, 1), "encoder.conv_in")?;

    for (bi, &out_c) in cfg.block_out_channels.iter().enumerate() {
        for li in 0..cfg.layers_per_block {
            h = resnet_block(
                vb,
                &h,
                cur_c,
                out_c,
                cfg.norm_groups,
                &format!("encoder.down_blocks.{bi}.resnets.{li}"),
            )?;
            cur_c = out_c;
        }
        if bi + 1 < cfg.block_out_channels.len() {
            // Diffusers Downsample2D: asymmetric pad (0, 1, 0, 1) + stride-2 3x3 conv.
            let padded = h.pad_with_zeros(2, 0, 1)?.pad_with_zeros(3, 0, 1)?;
            h = conv2d(
                vb,
                &padded,
                (cur_c, cur_c, 3),
                (0, 2),
                &format!("encoder.down_blocks.{bi}.downsamplers.0.conv"),
            )?;
        }
    }

    h = resnet_block(
        vb,
        &h,
        cur_c,
        cur_c,
        cfg.norm_groups,
        "encoder.mid_block.resnets.0",
    )?;
    h = mid_attention(
        vb,
        &h,
        cur_c,
        cfg.norm_groups,
        "encoder.mid_block.attentions.0",
    )?;
    h = resnet_block(
        vb,
        &h,
        cur_c,
        cur_c,
        cfg.norm_groups,
        "encoder.mid_block.resnets.1",
    )?;
    h = group_norm(vb, &h, cur_c, cfg.norm_groups, "encoder.conv_norm_out")?;
    h = silu(&h)?;
    let moments = conv2d(
        vb,
        &h,
        (cur_c, cfg.latent_channels * 2, 3),
        (1, 1),
        "encoder.conv_out",
    )?;
    moments.narrow(1, 0, cfg.latent_channels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn vae_encoder_gradient_matches_finite_difference() {
        let cfg = VaeConfig {
            side: 16,
            block_out_channels: [4, 8, 8, 8],
            layers_per_block: 1,
            latent_channels: 2,
            norm_groups: 2,
        };
        let mut weights = HashMap::new();
        let mut insert = |name: String, shape: Vec<usize>, val: f32| {
            let count: usize = shape.iter().product();
            let data: Vec<f32> = (0..count)
                .map(|i| val * ((((i % 7) as f32) - 3.0) * 0.1 + 0.1))
                .collect();
            weights.insert(name, Tensor::from_vec(data, shape, &Device::Cpu).unwrap());
        };
        insert("encoder.conv_in.weight".into(), vec![4, 3, 3, 3], 0.5);
        insert("encoder.conv_in.bias".into(), vec![4], 0.01);

        let mut cur_c = 4usize;
        for (bi, &out_c) in cfg.block_out_channels.iter().enumerate() {
            let p = format!("encoder.down_blocks.{bi}.resnets.0");
            insert(format!("{p}.norm1.weight"), vec![cur_c], 1.0);
            insert(format!("{p}.norm1.bias"), vec![cur_c], 0.0);
            insert(format!("{p}.conv1.weight"), vec![out_c, cur_c, 3, 3], 0.2);
            insert(format!("{p}.conv1.bias"), vec![out_c], 0.01);
            insert(format!("{p}.norm2.weight"), vec![out_c], 1.0);
            insert(format!("{p}.norm2.bias"), vec![out_c], 0.0);
            insert(format!("{p}.conv2.weight"), vec![out_c, out_c, 3, 3], 0.2);
            insert(format!("{p}.conv2.bias"), vec![out_c], 0.01);
            if cur_c != out_c {
                insert(
                    format!("{p}.conv_shortcut.weight"),
                    vec![out_c, cur_c, 1, 1],
                    0.3,
                );
                insert(format!("{p}.conv_shortcut.bias"), vec![out_c], 0.0);
            }
            cur_c = out_c;
            if bi + 1 < cfg.block_out_channels.len() {
                let dp = format!("encoder.down_blocks.{bi}.downsamplers.0.conv");
                insert(format!("{dp}.weight"), vec![cur_c, cur_c, 3, 3], 0.25);
                insert(format!("{dp}.bias"), vec![cur_c], 0.0);
            }
        }
        for ri in 0..2 {
            let p = format!("encoder.mid_block.resnets.{ri}");
            insert(format!("{p}.norm1.weight"), vec![cur_c], 1.0);
            insert(format!("{p}.norm1.bias"), vec![cur_c], 0.0);
            insert(format!("{p}.conv1.weight"), vec![cur_c, cur_c, 3, 3], 0.2);
            insert(format!("{p}.conv1.bias"), vec![cur_c], 0.0);
            insert(format!("{p}.norm2.weight"), vec![cur_c], 1.0);
            insert(format!("{p}.norm2.bias"), vec![cur_c], 0.0);
            insert(format!("{p}.conv2.weight"), vec![cur_c, cur_c, 3, 3], 0.2);
            insert(format!("{p}.conv2.bias"), vec![cur_c], 0.0);
        }
        let ap = "encoder.mid_block.attentions.0";
        insert(format!("{ap}.group_norm.weight"), vec![cur_c], 1.0);
        insert(format!("{ap}.group_norm.bias"), vec![cur_c], 0.0);
        for k in ["to_q", "to_k", "to_v", "to_out.0"] {
            insert(format!("{ap}.{k}.weight"), vec![cur_c, cur_c], 0.2);
            insert(format!("{ap}.{k}.bias"), vec![cur_c], 0.0);
        }
        insert("encoder.conv_norm_out.weight".into(), vec![cur_c], 1.0);
        insert("encoder.conv_norm_out.bias".into(), vec![cur_c], 0.0);
        insert("encoder.conv_out.weight".into(), vec![4, cur_c, 3, 3], 0.25);
        insert("encoder.conv_out.bias".into(), vec![4], 0.0);

        let orig: Vec<f32> = (0..(16 * 16 * 3))
            .map(|i| ((i * 29) % 241) as f32 / 255.0)
            .collect();
        let mut perturbed = orig.clone();
        for (i, p) in perturbed.iter_mut().enumerate() {
            *p = (*p + if i % 2 == 0 { 0.03 } else { -0.03 }).clamp(0.0, 1.0);
        }

        let obj = VaeEncoderObjective::new(
            VarBuilder::from_tensors(weights, DType::F32, &Device::Cpu),
            cfg,
            &orig,
            16,
            16,
        )
        .unwrap();
        let (loss, grad) = obj.loss_gradient(&perturbed).unwrap();
        assert!(loss.is_finite() && loss > 0.0);

        let eps = 1e-3f32;
        for idx in [0, 33, 120] {
            let mut plus = perturbed.clone();
            let mut minus = perturbed.clone();
            plus[idx] += eps;
            minus[idx] -= eps;
            let (lp, _) = obj.loss_gradient(&plus).unwrap();
            let (lm, _) = obj.loss_gradient(&minus).unwrap();
            let fd = (lp - lm) / (2.0 * eps);
            assert!(
                (grad[idx] - fd).abs() < 1e-3,
                "idx {idx}: analytical {} vs fd {fd}",
                grad[idx]
            );
        }
    }
}
