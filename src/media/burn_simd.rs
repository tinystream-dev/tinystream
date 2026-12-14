// SPDX-License-Identifier: AGPL-3.0-or-later

//! Dual-architecture (`amd64` + `aarch64`) SIMD/assembly kernels for YUV420P and NV12 subtitle
//! burn-in compositing.
//!
//! SIMD tiers:
//! - `x86_64`: AVX-512BW+VL (32 luma / 32 chroma px/iter), AVX2 (16 luma / 16 chroma px/iter), SSE2
//!   (16 luma / 8 chroma px/iter).
//! - `aarch64`: SVE (scalable vector length), NEON (16 luma / 8 chroma px/iter, with hardware
//!   `ld2`/`st2` NV12 UV deinterleaving).
//! - Portable scalar fallback for tails and other architectures.

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
use core::arch::asm;

#[inline(always)]
pub(crate) fn div255_u16(x: u16) -> u8 {
    // Exact for every x in 0..=65152: ((x + 1 + (x >> 8)) >> 8) == (x + 127) / 255 when x has +127.
    let t = x.wrapping_add(1).wrapping_add(x >> 8);
    (t >> 8) as u8
}

#[inline(always)]
pub(crate) fn blend_u8_scalar(dst: u8, src: u8, alpha: u8) -> u8 {
    let a = alpha as u16;
    let inv = 255u16 - a;
    let x = dst as u16 * inv + src as u16 * a + 127;
    div255_u16(x)
}

#[inline(always)]
pub(crate) fn scale_alpha_scalar(mask: u8, opacity: u8) -> u8 {
    if opacity == 255 {
        return mask;
    }
    div255_u16(mask as u16 * opacity as u16 + 127)
}

/// Scalar reference for constant-color luma row blending.
pub(crate) unsafe fn blend_const_luma_scalar(dst: *mut u8, mask: *const u8, len: usize, src_y: u8, opacity: u8) {
    for i in 0..len {
        let m = unsafe { *mask.add(i) };
        if m == 0 {
            continue;
        }
        let a = scale_alpha_scalar(m, opacity);
        let p = unsafe { dst.add(i) };
        unsafe { *p = blend_u8_scalar(*p, src_y, a) };
    }
}

/// Scalar reference for constant-color YUV420P chroma row blending (2×2 mask averaging).
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn blend_const_chroma_420_scalar(
    dst_u: *mut u8,
    dst_v: *mut u8,
    mask0: *const u8,
    mask1: *const u8,
    chroma_len: usize,
    src_u: u8,
    src_v: u8,
    opacity: u8,
) {
    for cx in 0..chroma_len {
        let i = cx * 2;
        let sum = unsafe {
            *mask0.add(i) as u16 + *mask0.add(i + 1) as u16 + *mask1.add(i) as u16 + *mask1.add(i + 1) as u16
        };
        if sum == 0 {
            continue;
        }
        let avg = ((sum + 2) >> 2) as u8;
        let a = scale_alpha_scalar(avg, opacity);
        unsafe {
            let pu = dst_u.add(cx);
            let pv = dst_v.add(cx);
            *pu = blend_u8_scalar(*pu, src_u, a);
            *pv = blend_u8_scalar(*pv, src_v, a);
        }
    }
}

/// Scalar reference for constant-color NV12 interleaved chroma row blending (2×2 mask averaging).
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn blend_const_chroma_nv12_scalar(
    dst_uv: *mut u8,
    mask0: *const u8,
    mask1: *const u8,
    chroma_len: usize,
    src_u: u8,
    src_v: u8,
    opacity: u8,
) {
    for cx in 0..chroma_len {
        let i = cx * 2;
        let sum = unsafe {
            *mask0.add(i) as u16 + *mask0.add(i + 1) as u16 + *mask1.add(i) as u16 + *mask1.add(i + 1) as u16
        };
        if sum == 0 {
            continue;
        }
        let avg = ((sum + 2) >> 2) as u8;
        let a = scale_alpha_scalar(avg, opacity);
        unsafe {
            let pu = dst_uv.add(cx * 2);
            let pv = pu.add(1);
            *pu = blend_u8_scalar(*pu, src_u, a);
            *pv = blend_u8_scalar(*pv, src_v, a);
        }
    }
}

// ============================================================================
// amd64 (x86_64): SSE2, AVX2, AVX-512BW+VL hand-written assembly kernels
// ============================================================================

#[cfg(target_arch = "x86_64")]
mod x86 {
    use super::*;

    /// SSE2: 16 luma pixels per iteration (two 8×u16 halves).
    pub(super) unsafe fn blend_const_luma_sse2(dst: *mut u8, mask: *const u8, len: usize, src_y: u8, opacity: u8) {
        let chunks = len / 16;
        let done = chunks * 16;

        if chunks > 0 {
            let src_y16 = src_y as u32;
            let op16 = opacity as u32;
            let d = dst;
            let m = mask;
            let n = chunks;

            unsafe {
                asm!(
                    // Broadcast constants as 8×u16:
                    // xmm6 = src_y, xmm7 = opacity, xmm8 = 255, xmm9 = 127, xmm10 = 1, xmm11 = 0
                    "movd xmm6, {src_y:e}",
                    "pshuflw xmm6, xmm6, 0",
                    "pshufd xmm6, xmm6, 0",

                    "movd xmm7, {op:e}",
                    "pshuflw xmm7, xmm7, 0",
                    "pshufd xmm7, xmm7, 0",

                    "mov eax, 0x00ff00ff",
                    "movd xmm8, eax",
                    "pshufd xmm8, xmm8, 0",

                    "mov eax, 0x007f007f",
                    "movd xmm9, eax",
                    "pshufd xmm9, xmm9, 0",

                    "mov eax, 0x00010001",
                    "movd xmm10, eax",
                    "pshufd xmm10, xmm10, 0",

                    "pxor xmm11, xmm11",

                    "2:",
                    "movdqu xmm0, [{mask}]",
                    "movdqu xmm1, [{dst}]",

                    // Low 8 pixels: xmm2 = mask_lo (u16), xmm3 = dst_lo (u16)
                    "movdqa xmm2, xmm0",
                    "punpcklbw xmm2, xmm11",
                    "movdqa xmm3, xmm1",
                    "punpcklbw xmm3, xmm11",

                    // a = div255(mask_lo * opacity + 127)
                    "pmullw xmm2, xmm7",
                    "paddw xmm2, xmm9",
                    "movdqa xmm4, xmm2",
                    "psrlw xmm4, 8",
                    "paddw xmm2, xmm4",
                    "paddw xmm2, xmm10",
                    "psrlw xmm2, 8",

                    // inv = 255 - a; x = dst * inv + src_y * a + 127
                    "movdqa xmm4, xmm8",
                    "psubw xmm4, xmm2",
                    "pmullw xmm3, xmm4",
                    "pmullw xmm2, xmm6",
                    "paddw xmm3, xmm2",
                    "paddw xmm3, xmm9",
                    "movdqa xmm4, xmm3",
                    "psrlw xmm4, 8",
                    "paddw xmm3, xmm4",
                    "paddw xmm3, xmm10",
                    "psrlw xmm3, 8",

                    // High 8 pixels: xmm0 = mask_hi (u16), xmm1 = dst_hi (u16)
                    "punpckhbw xmm0, xmm11",
                    "punpckhbw xmm1, xmm11",

                    "pmullw xmm0, xmm7",
                    "paddw xmm0, xmm9",
                    "movdqa xmm4, xmm0",
                    "psrlw xmm4, 8",
                    "paddw xmm0, xmm4",
                    "paddw xmm0, xmm10",
                    "psrlw xmm0, 8",

                    "movdqa xmm4, xmm8",
                    "psubw xmm4, xmm0",
                    "pmullw xmm1, xmm4",
                    "pmullw xmm0, xmm6",
                    "paddw xmm1, xmm0",
                    "paddw xmm1, xmm9",
                    "movdqa xmm4, xmm1",
                    "psrlw xmm4, 8",
                    "paddw xmm1, xmm4",
                    "paddw xmm1, xmm10",
                    "psrlw xmm1, 8",

                    "packuswb xmm3, xmm1",
                    "movdqu [{dst}], xmm3",

                    "add {mask}, 16",
                    "add {dst}, 16",
                    "dec {n}",
                    "jnz 2b",

                    dst = inout(reg) d => _,
                    mask = inout(reg) m => _,
                    n = inout(reg) n => _,
                    src_y = in(reg) src_y16,
                    op = in(reg) op16,
                    out("eax") _,
                    out("xmm0") _, out("xmm1") _, out("xmm2") _, out("xmm3") _,
                    out("xmm4") _, out("xmm6") _, out("xmm7") _, out("xmm8") _,
                    out("xmm9") _, out("xmm10") _, out("xmm11") _,
                    options(nostack),
                );
            }
        }

        if done < len {
            unsafe { blend_const_luma_scalar(dst.add(done), mask.add(done), len - done, src_y, opacity) };
        }
    }

    /// AVX2: 16 luma pixels per iteration in a single 16×u16 YMM vector.
    #[target_feature(enable = "avx2")]
    pub(super) unsafe fn blend_const_luma_avx2(dst: *mut u8, mask: *const u8, len: usize, src_y: u8, opacity: u8) {
        let chunks = len / 16;
        let done = chunks * 16;

        if chunks > 0 {
            let src_y16 = src_y as u32;
            let op16 = opacity as u32;
            let d = dst;
            let m = mask;
            let n = chunks;

            unsafe {
                asm!(
                    "vmovd xmm6, {src_y:e}",
                    "vpbroadcastw ymm6, xmm6",

                    "vmovd xmm7, {op:e}",
                    "vpbroadcastw ymm7, xmm7",

                    "mov eax, 255",
                    "vmovd xmm8, eax",
                    "vpbroadcastw ymm8, xmm8",

                    "mov eax, 127",
                    "vmovd xmm9, eax",
                    "vpbroadcastw ymm9, xmm9",

                    "mov eax, 1",
                    "vmovd xmm10, eax",
                    "vpbroadcastw ymm10, xmm10",

                    "2:",
                    "vpmovzxbw ymm0, [{mask}]",
                    "vpmovzxbw ymm1, [{dst}]",

                    // a = div255(mask * opacity + 127)
                    "vpmullw ymm0, ymm0, ymm7",
                    "vpaddw ymm0, ymm0, ymm9",
                    "vpsrlw ymm2, ymm0, 8",
                    "vpaddw ymm0, ymm0, ymm2",
                    "vpaddw ymm0, ymm0, ymm10",
                    "vpsrlw ymm0, ymm0, 8",

                    // x = dst * (255 - a) + src_y * a + 127
                    "vpsubw ymm2, ymm8, ymm0",
                    "vpmullw ymm1, ymm1, ymm2",
                    "vpmullw ymm0, ymm0, ymm6",
                    "vpaddw ymm1, ymm1, ymm0",
                    "vpaddw ymm1, ymm1, ymm9",
                    "vpsrlw ymm2, ymm1, 8",
                    "vpaddw ymm1, ymm1, ymm2",
                    "vpaddw ymm1, ymm1, ymm10",
                    "vpsrlw ymm1, ymm1, 8",

                    // Pack 16×u16 -> 16×u8 (lane-crossing extract + packuswb)
                    "vextracti128 xmm2, ymm1, 1",
                    "vpackuswb xmm1, xmm1, xmm2",
                    "vmovdqu [{dst}], xmm1",

                    "add {mask}, 16",
                    "add {dst}, 16",
                    "dec {n}",
                    "jnz 2b",

                    dst = inout(reg) d => _,
                    mask = inout(reg) m => _,
                    n = inout(reg) n => _,
                    src_y = in(reg) src_y16,
                    op = in(reg) op16,
                    out("eax") _,
                    out("ymm0") _, out("ymm1") _, out("ymm2") _,
                    out("ymm6") _, out("ymm7") _, out("ymm8") _,
                    out("ymm9") _, out("ymm10") _,
                    options(nostack),
                );
            }
        }

        if done < len {
            unsafe { blend_const_luma_scalar(dst.add(done), mask.add(done), len - done, src_y, opacity) };
        }
    }

    /// AVX-512BW+VL: 32 luma pixels per iteration in a single 32×u16 ZMM vector.
    #[target_feature(enable = "avx512bw,avx512vl")]
    pub(super) unsafe fn blend_const_luma_avx512(dst: *mut u8, mask: *const u8, len: usize, src_y: u8, opacity: u8) {
        let chunks = len / 32;
        let done = chunks * 32;

        if chunks > 0 {
            let src_y16 = src_y as u32;
            let op16 = opacity as u32;
            let d = dst;
            let m = mask;
            let n = chunks;

            unsafe {
                asm!(
                    "vpbroadcastw zmm6, {src_y:e}",
                    "vpbroadcastw zmm7, {op:e}",
                    "mov eax, 255",
                    "vpbroadcastw zmm8, eax",
                    "mov eax, 127",
                    "vpbroadcastw zmm9, eax",
                    "mov eax, 1",
                    "vpbroadcastw zmm10, eax",

                    "2:",
                    "vpmovzxbw zmm0, ymmword ptr [{mask}]",
                    "vpmovzxbw zmm1, ymmword ptr [{dst}]",

                    "vpmullw zmm0, zmm0, zmm7",
                    "vpaddw zmm0, zmm0, zmm9",
                    "vpsrlw zmm2, zmm0, 8",
                    "vpaddw zmm0, zmm0, zmm2",
                    "vpaddw zmm0, zmm0, zmm10",
                    "vpsrlw zmm0, zmm0, 8",

                    "vpsubw zmm2, zmm8, zmm0",
                    "vpmullw zmm1, zmm1, zmm2",
                    "vpmullw zmm0, zmm0, zmm6",
                    "vpaddw zmm1, zmm1, zmm0",
                    "vpaddw zmm1, zmm1, zmm9",
                    "vpsrlw zmm2, zmm1, 8",
                    "vpaddw zmm1, zmm1, zmm2",
                    "vpaddw zmm1, zmm1, zmm10",
                    "vpsrlw zmm1, zmm1, 8",

                    "vpmovwb ymmword ptr [{dst}], zmm1",

                    "add {mask}, 32",
                    "add {dst}, 32",
                    "dec {n}",
                    "jnz 2b",

                    dst = inout(reg) d => _,
                    mask = inout(reg) m => _,
                    n = inout(reg) n => _,
                    src_y = in(reg) src_y16,
                    op = in(reg) op16,
                    out("eax") _,
                    out("zmm0") _, out("zmm1") _, out("zmm2") _,
                    out("zmm6") _, out("zmm7") _, out("zmm8") _,
                    out("zmm9") _, out("zmm10") _,
                    options(nostack),
                );
            }
        }

        if done < len {
            unsafe { blend_const_luma_avx2(dst.add(done), mask.add(done), len - done, src_y, opacity) };
        }
    }

    /// SSE2: 8 chroma pixels per iteration (16 luma mask bytes per row), pure SSE2.
    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn blend_const_chroma_420_sse2(
        dst_u: *mut u8,
        dst_v: *mut u8,
        mask0: *const u8,
        mask1: *const u8,
        chroma_len: usize,
        src_u: u8,
        src_v: u8,
        opacity: u8,
    ) {
        let chunks = chroma_len / 8;
        let done = chunks * 8;

        if chunks > 0 {
            let su16 = src_u as u32;
            let sv16 = src_v as u32;
            let op16 = opacity as u32;
            let du = dst_u;
            let dv = dst_v;
            let m0 = mask0;
            let m1 = mask1;
            let n = chunks;

            unsafe {
                asm!(
                    "movd xmm6, {su:e}",
                    "pshuflw xmm6, xmm6, 0",
                    "pshufd xmm6, xmm6, 0",

                    "movd xmm7, {sv:e}",
                    "pshuflw xmm7, xmm7, 0",
                    "pshufd xmm7, xmm7, 0",

                    "movd xmm8, {op:e}",
                    "pshuflw xmm8, xmm8, 0",
                    "pshufd xmm8, xmm8, 0",

                    "mov eax, 0x00ff00ff",
                    "movd xmm9, eax",
                    "pshufd xmm9, xmm9, 0",

                    "mov eax, 0x007f007f",
                    "movd xmm10, eax",
                    "pshufd xmm10, xmm10, 0",

                    "mov eax, 0x00010001",
                    "movd xmm11, eax",
                    "pshufd xmm11, xmm11, 0",

                    "mov eax, 0x00020002",
                    "movd xmm12, eax",
                    "pshufd xmm12, xmm12, 0",

                    "pxor xmm13, xmm13",

                    "2:",
                    // Load 16 mask bytes from row0 and row1; sum adjacent byte pairs into 8×u16
                    "movdqu xmm0, [{m0}]",
                    "movdqu xmm1, [{m1}]",

                    "movdqa xmm2, xmm0",
                    "pand xmm0, xmm9",
                    "psrlw xmm2, 8",
                    "paddw xmm0, xmm2",

                    "movdqa xmm2, xmm1",
                    "pand xmm1, xmm9",
                    "psrlw xmm2, 8",
                    "paddw xmm1, xmm2",

                    // avg = (row0_pair + row1_pair + 2) >> 2
                    "paddw xmm0, xmm1",
                    "paddw xmm0, xmm12",
                    "psrlw xmm0, 2",

                    // a = div255(avg * opacity + 127)
                    "pmullw xmm0, xmm8",
                    "paddw xmm0, xmm10",
                    "movdqa xmm2, xmm0",
                    "psrlw xmm2, 8",
                    "paddw xmm0, xmm2",
                    "paddw xmm0, xmm11",
                    "psrlw xmm0, 8",

                    // inv = 255 - a
                    "movdqa xmm3, xmm9",
                    "psubw xmm3, xmm0",

                    // Blend 8 U pixels
                    "movq xmm1, [{du}]",
                    "punpcklbw xmm1, xmm13",
                    "pmullw xmm1, xmm3",
                    "movdqa xmm2, xmm0",
                    "pmullw xmm2, xmm6",
                    "paddw xmm1, xmm2",
                    "paddw xmm1, xmm10",
                    "movdqa xmm2, xmm1",
                    "psrlw xmm2, 8",
                    "paddw xmm1, xmm2",
                    "paddw xmm1, xmm11",
                    "psrlw xmm1, 8",
                    "packuswb xmm1, xmm1",
                    "movq [{du}], xmm1",

                    // Blend 8 V pixels
                    "movq xmm1, [{dv}]",
                    "punpcklbw xmm1, xmm13",
                    "pmullw xmm1, xmm3",
                    "pmullw xmm0, xmm7",
                    "paddw xmm1, xmm0",
                    "paddw xmm1, xmm10",
                    "movdqa xmm2, xmm1",
                    "psrlw xmm2, 8",
                    "paddw xmm1, xmm2",
                    "paddw xmm1, xmm11",
                    "psrlw xmm1, 8",
                    "packuswb xmm1, xmm1",
                    "movq [{dv}], xmm1",

                    "add {m0}, 16",
                    "add {m1}, 16",
                    "add {du}, 8",
                    "add {dv}, 8",
                    "dec {n}",
                    "jnz 2b",

                    du = inout(reg) du => _,
                    dv = inout(reg) dv => _,
                    m0 = inout(reg) m0 => _,
                    m1 = inout(reg) m1 => _,
                    n = inout(reg) n => _,
                    su = in(reg) su16,
                    sv = in(reg) sv16,
                    op = in(reg) op16,
                    out("eax") _,
                    out("xmm0") _, out("xmm1") _, out("xmm2") _, out("xmm3") _,
                    out("xmm6") _, out("xmm7") _, out("xmm8") _, out("xmm9") _,
                    out("xmm10") _, out("xmm11") _, out("xmm12") _, out("xmm13") _,
                    options(nostack),
                );
            }
        }

        if done < chroma_len {
            unsafe {
                blend_const_chroma_420_scalar(
                    dst_u.add(done),
                    dst_v.add(done),
                    mask0.add(done * 2),
                    mask1.add(done * 2),
                    chroma_len - done,
                    src_u,
                    src_v,
                    opacity,
                );
            }
        }
    }

    /// AVX2: 16 chroma pixels per iteration (32 luma mask bytes per row) using `vpmaddubsw`.
    #[target_feature(enable = "avx2")]
    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn blend_const_chroma_420_avx2(
        dst_u: *mut u8,
        dst_v: *mut u8,
        mask0: *const u8,
        mask1: *const u8,
        chroma_len: usize,
        src_u: u8,
        src_v: u8,
        opacity: u8,
    ) {
        let chunks = chroma_len / 16;
        let done = chunks * 16;

        if chunks > 0 {
            let su16 = src_u as u32;
            let sv16 = src_v as u32;
            let op16 = opacity as u32;
            let du = dst_u;
            let dv = dst_v;
            let m0 = mask0;
            let m1 = mask1;
            let n = chunks;

            unsafe {
                asm!(
                    "vmovd xmm6, {su:e}",
                    "vpbroadcastw ymm6, xmm6",

                    "vmovd xmm7, {sv:e}",
                    "vpbroadcastw ymm7, xmm7",

                    "vmovd xmm8, {op:e}",
                    "vpbroadcastw ymm8, xmm8",

                    "mov eax, 255",
                    "vmovd xmm9, eax",
                    "vpbroadcastw ymm9, xmm9",

                    "mov eax, 127",
                    "vmovd xmm10, eax",
                    "vpbroadcastw ymm10, xmm10",

                    "mov eax, 1",
                    "vmovd xmm11, eax",
                    "vpbroadcastw ymm11, xmm11",

                    "mov eax, 2",
                    "vmovd xmm12, eax",
                    "vpbroadcastw ymm12, xmm12",

                    "mov eax, 0x01010101",
                    "vmovd xmm13, eax",
                    "vpbroadcastd ymm13, xmm13",

                    "2:",
                    "vmovdqu ymm0, [{m0}]",
                    "vmovdqu ymm1, [{m1}]",
                    // Pairwise sum of unsigned bytes into 16×i16 (max 510)
                    "vpmaddubsw ymm0, ymm0, ymm13",
                    "vpmaddubsw ymm1, ymm1, ymm13",
                    "vpaddw ymm0, ymm0, ymm1",
                    "vpaddw ymm0, ymm0, ymm12",
                    "vpsrlw ymm0, ymm0, 2",

                    // a = div255(avg * opacity + 127)
                    "vpmullw ymm0, ymm0, ymm8",
                    "vpaddw ymm0, ymm0, ymm10",
                    "vpsrlw ymm2, ymm0, 8",
                    "vpaddw ymm0, ymm0, ymm2",
                    "vpaddw ymm0, ymm0, ymm11",
                    "vpsrlw ymm0, ymm0, 8",

                    // inv = 255 - a
                    "vpsubw ymm3, ymm9, ymm0",

                    // Blend 16 U pixels
                    "vpmovzxbw ymm1, [{du}]",
                    "vpmullw ymm1, ymm1, ymm3",
                    "vpmullw ymm2, ymm0, ymm6",
                    "vpaddw ymm1, ymm1, ymm2",
                    "vpaddw ymm1, ymm1, ymm10",
                    "vpsrlw ymm2, ymm1, 8",
                    "vpaddw ymm1, ymm1, ymm2",
                    "vpaddw ymm1, ymm1, ymm11",
                    "vpsrlw ymm1, ymm1, 8",
                    "vextracti128 xmm2, ymm1, 1",
                    "vpackuswb xmm1, xmm1, xmm2",
                    "vmovdqu [{du}], xmm1",

                    // Blend 16 V pixels
                    "vpmovzxbw ymm1, [{dv}]",
                    "vpmullw ymm1, ymm1, ymm3",
                    "vpmullw ymm2, ymm0, ymm7",
                    "vpaddw ymm1, ymm1, ymm2",
                    "vpaddw ymm1, ymm1, ymm10",
                    "vpsrlw ymm2, ymm1, 8",
                    "vpaddw ymm1, ymm1, ymm2",
                    "vpaddw ymm1, ymm1, ymm11",
                    "vpsrlw ymm1, ymm1, 8",
                    "vextracti128 xmm2, ymm1, 1",
                    "vpackuswb xmm1, xmm1, xmm2",
                    "vmovdqu [{dv}], xmm1",

                    "add {m0}, 32",
                    "add {m1}, 32",
                    "add {du}, 16",
                    "add {dv}, 16",
                    "dec {n}",
                    "jnz 2b",

                    du = inout(reg) du => _,
                    dv = inout(reg) dv => _,
                    m0 = inout(reg) m0 => _,
                    m1 = inout(reg) m1 => _,
                    n = inout(reg) n => _,
                    su = in(reg) su16,
                    sv = in(reg) sv16,
                    op = in(reg) op16,
                    out("eax") _,
                    out("ymm0") _, out("ymm1") _, out("ymm2") _, out("ymm3") _,
                    out("ymm6") _, out("ymm7") _, out("ymm8") _, out("ymm9") _,
                    out("ymm10") _, out("ymm11") _, out("ymm12") _, out("ymm13") _,
                    options(nostack),
                );
            }
        }

        if done < chroma_len {
            unsafe {
                blend_const_chroma_420_scalar(
                    dst_u.add(done),
                    dst_v.add(done),
                    mask0.add(done * 2),
                    mask1.add(done * 2),
                    chroma_len - done,
                    src_u,
                    src_v,
                    opacity,
                );
            }
        }
    }

    /// AVX-512BW+VL: 32 chroma pixels per iteration (64 luma mask bytes per row).
    #[target_feature(enable = "avx512bw,avx512vl")]
    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn blend_const_chroma_420_avx512(
        dst_u: *mut u8,
        dst_v: *mut u8,
        mask0: *const u8,
        mask1: *const u8,
        chroma_len: usize,
        src_u: u8,
        src_v: u8,
        opacity: u8,
    ) {
        let chunks = chroma_len / 32;
        let done = chunks * 32;

        if chunks > 0 {
            let su16 = src_u as u32;
            let sv16 = src_v as u32;
            let op16 = opacity as u32;
            let du = dst_u;
            let dv = dst_v;
            let m0 = mask0;
            let m1 = mask1;
            let n = chunks;

            unsafe {
                asm!(
                    "vpbroadcastw zmm6, {su:e}",
                    "vpbroadcastw zmm7, {sv:e}",
                    "vpbroadcastw zmm8, {op:e}",
                    "mov eax, 255",
                    "vpbroadcastw zmm9, eax",
                    "mov eax, 127",
                    "vpbroadcastw zmm10, eax",
                    "mov eax, 1",
                    "vpbroadcastw zmm11, eax",
                    "mov eax, 2",
                    "vpbroadcastw zmm12, eax",
                    "mov eax, 0x01010101",
                    "vpbroadcastd zmm13, eax",

                    "2:",
                    "vmovdqu64 zmm0, [{m0}]",
                    "vmovdqu64 zmm1, [{m1}]",
                    "vpmaddubsw zmm0, zmm0, zmm13",
                    "vpmaddubsw zmm1, zmm1, zmm13",
                    "vpaddw zmm0, zmm0, zmm1",
                    "vpaddw zmm0, zmm0, zmm12",
                    "vpsrlw zmm0, zmm0, 2",

                    "vpmullw zmm0, zmm0, zmm8",
                    "vpaddw zmm0, zmm0, zmm10",
                    "vpsrlw zmm2, zmm0, 8",
                    "vpaddw zmm0, zmm0, zmm2",
                    "vpaddw zmm0, zmm0, zmm11",
                    "vpsrlw zmm0, zmm0, 8",

                    "vpsubw zmm3, zmm9, zmm0",

                    "vpmovzxbw zmm1, ymmword ptr [{du}]",
                    "vpmullw zmm1, zmm1, zmm3",
                    "vpmullw zmm2, zmm0, zmm6",
                    "vpaddw zmm1, zmm1, zmm2",
                    "vpaddw zmm1, zmm1, zmm10",
                    "vpsrlw zmm2, zmm1, 8",
                    "vpaddw zmm1, zmm1, zmm2",
                    "vpaddw zmm1, zmm1, zmm11",
                    "vpsrlw zmm1, zmm1, 8",
                    "vpmovwb ymmword ptr [{du}], zmm1",

                    "vpmovzxbw zmm1, ymmword ptr [{dv}]",
                    "vpmullw zmm1, zmm1, zmm3",
                    "vpmullw zmm2, zmm0, zmm7",
                    "vpaddw zmm1, zmm1, zmm2",
                    "vpaddw zmm1, zmm1, zmm10",
                    "vpsrlw zmm2, zmm1, 8",
                    "vpaddw zmm1, zmm1, zmm2",
                    "vpaddw zmm1, zmm1, zmm11",
                    "vpsrlw zmm1, zmm1, 8",
                    "vpmovwb ymmword ptr [{dv}], zmm1",

                    "add {m0}, 64",
                    "add {m1}, 64",
                    "add {du}, 32",
                    "add {dv}, 32",
                    "dec {n}",
                    "jnz 2b",

                    du = inout(reg) du => _,
                    dv = inout(reg) dv => _,
                    m0 = inout(reg) m0 => _,
                    m1 = inout(reg) m1 => _,
                    n = inout(reg) n => _,
                    su = in(reg) su16,
                    sv = in(reg) sv16,
                    op = in(reg) op16,
                    out("eax") _,
                    out("zmm0") _, out("zmm1") _, out("zmm2") _, out("zmm3") _,
                    out("zmm6") _, out("zmm7") _, out("zmm8") _, out("zmm9") _,
                    out("zmm10") _, out("zmm11") _, out("zmm12") _, out("zmm13") _,
                    options(nostack),
                );
            }
        }

        if done < chroma_len {
            unsafe {
                blend_const_chroma_420_avx2(
                    dst_u.add(done),
                    dst_v.add(done),
                    mask0.add(done * 2),
                    mask1.add(done * 2),
                    chroma_len - done,
                    src_u,
                    src_v,
                    opacity,
                );
            }
        }
    }

    /// SSE2: 8 NV12 UV pairs (16 bytes) per iteration.
    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn blend_const_chroma_nv12_sse2(
        dst_uv: *mut u8,
        mask0: *const u8,
        mask1: *const u8,
        chroma_len: usize,
        src_u: u8,
        src_v: u8,
        opacity: u8,
    ) {
        let chunks = chroma_len / 8;
        let done = chunks * 8;

        if chunks > 0 {
            // Packed [src_u as u16, src_v as u16] in 32-bit dword
            let suv32 = (src_u as u32) | ((src_v as u32) << 16);
            let op16 = opacity as u32;
            let duv = dst_uv;
            let m0 = mask0;
            let m1 = mask1;
            let n = chunks;

            unsafe {
                asm!(
                    "movd xmm6, {suv:e}",
                    "pshufd xmm6, xmm6, 0",

                    "movd xmm7, {op:e}",
                    "pshuflw xmm7, xmm7, 0",
                    "pshufd xmm7, xmm7, 0",

                    "mov eax, 0x00ff00ff",
                    "movd xmm8, eax",
                    "pshufd xmm8, xmm8, 0",

                    "mov eax, 0x007f007f",
                    "movd xmm9, eax",
                    "pshufd xmm9, xmm9, 0",

                    "mov eax, 0x00010001",
                    "movd xmm10, eax",
                    "pshufd xmm10, xmm10, 0",

                    "mov eax, 0x00020002",
                    "movd xmm11, eax",
                    "pshufd xmm11, xmm11, 0",

                    "pxor xmm12, xmm12",

                    "2:",
                    "movdqu xmm0, [{m0}]",
                    "movdqu xmm1, [{m1}]",

                    "movdqa xmm2, xmm0",
                    "pand xmm0, xmm8",
                    "psrlw xmm2, 8",
                    "paddw xmm0, xmm2",

                    "movdqa xmm2, xmm1",
                    "pand xmm1, xmm8",
                    "psrlw xmm2, 8",
                    "paddw xmm1, xmm2",

                    "paddw xmm0, xmm1",
                    "paddw xmm0, xmm11",
                    "psrlw xmm0, 2",

                    // 8×u16 alpha: [a0, a1, a2, a3, a4, a5, a6, a7]
                    "pmullw xmm0, xmm7",
                    "paddw xmm0, xmm9",
                    "movdqa xmm2, xmm0",
                    "psrlw xmm2, 8",
                    "paddw xmm0, xmm2",
                    "paddw xmm0, xmm10",
                    "psrlw xmm0, 8",

                    // Duplicate each alpha for U and V:
                    // xmm3 = [a0, a0, a1, a1, a2, a2, a3, a3]
                    // xmm4 = [a4, a4, a5, a5, a6, a6, a7, a7]
                    "movdqa xmm3, xmm0",
                    "punpcklwd xmm3, xmm0",
                    "movdqa xmm4, xmm0",
                    "punpckhwd xmm4, xmm0",

                    "movdqu xmm1, [{duv}]",
                    "movdqa xmm5, xmm1",
                    "punpcklbw xmm1, xmm12",
                    "punpckhbw xmm5, xmm12",

                    // Low 4 UV pairs
                    "movdqa xmm2, xmm8",
                    "psubw xmm2, xmm3",
                    "pmullw xmm1, xmm2",
                    "pmullw xmm3, xmm6",
                    "paddw xmm1, xmm3",
                    "paddw xmm1, xmm9",
                    "movdqa xmm2, xmm1",
                    "psrlw xmm2, 8",
                    "paddw xmm1, xmm2",
                    "paddw xmm1, xmm10",
                    "psrlw xmm1, 8",

                    // High 4 UV pairs
                    "movdqa xmm2, xmm8",
                    "psubw xmm2, xmm4",
                    "pmullw xmm5, xmm2",
                    "pmullw xmm4, xmm6",
                    "paddw xmm5, xmm4",
                    "paddw xmm5, xmm9",
                    "movdqa xmm2, xmm5",
                    "psrlw xmm2, 8",
                    "paddw xmm5, xmm2",
                    "paddw xmm5, xmm10",
                    "psrlw xmm5, 8",

                    "packuswb xmm1, xmm5",
                    "movdqu [{duv}], xmm1",

                    "add {m0}, 16",
                    "add {m1}, 16",
                    "add {duv}, 16",
                    "dec {n}",
                    "jnz 2b",

                    duv = inout(reg) duv => _,
                    m0 = inout(reg) m0 => _,
                    m1 = inout(reg) m1 => _,
                    n = inout(reg) n => _,
                    suv = in(reg) suv32,
                    op = in(reg) op16,
                    out("eax") _,
                    out("xmm0") _, out("xmm1") _, out("xmm2") _, out("xmm3") _,
                    out("xmm4") _, out("xmm5") _, out("xmm6") _, out("xmm7") _,
                    out("xmm8") _, out("xmm9") _, out("xmm10") _, out("xmm11") _,
                    out("xmm12") _,
                    options(nostack),
                );
            }
        }

        if done < chroma_len {
            unsafe {
                blend_const_chroma_nv12_scalar(
                    dst_uv.add(done * 2),
                    mask0.add(done * 2),
                    mask1.add(done * 2),
                    chroma_len - done,
                    src_u,
                    src_v,
                    opacity,
                );
            }
        }
    }

    /// AVX2: 8 NV12 UV pairs (16 bytes) per iteration in a single 16×u16 YMM vector.
    #[target_feature(enable = "avx2")]
    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn blend_const_chroma_nv12_avx2(
        dst_uv: *mut u8,
        mask0: *const u8,
        mask1: *const u8,
        chroma_len: usize,
        src_u: u8,
        src_v: u8,
        opacity: u8,
    ) {
        let chunks = chroma_len / 8;
        let done = chunks * 8;

        if chunks > 0 {
            let suv32 = (src_u as u32) | ((src_v as u32) << 16);
            let op16 = opacity as u32;
            let duv = dst_uv;
            let m0 = mask0;
            let m1 = mask1;
            let n = chunks;

            unsafe {
                asm!(
                    "vmovd xmm6, {suv:e}",
                    "vpbroadcastd ymm6, xmm6",

                    "vmovd xmm7, {op:e}",
                    "vpbroadcastw ymm7, xmm7",

                    "mov eax, 255",
                    "vmovd xmm8, eax",
                    "vpbroadcastw ymm8, xmm8",

                    "mov eax, 127",
                    "vmovd xmm9, eax",
                    "vpbroadcastw ymm9, xmm9",

                    "mov eax, 1",
                    "vmovd xmm10, eax",
                    "vpbroadcastw ymm10, xmm10",

                    "mov eax, 2",
                    "vmovd xmm11, eax",
                    "vpbroadcastw ymm11, xmm11",

                    "mov eax, 0x01010101",
                    "vmovd xmm12, eax",
                    "vpbroadcastd xmm12, xmm12",

                    "2:",
                    "vmovdqu xmm0, [{m0}]",
                    "vmovdqu xmm1, [{m1}]",
                    "vpmaddubsw xmm0, xmm0, xmm12",
                    "vpmaddubsw xmm1, xmm1, xmm12",
                    "vpaddw xmm0, xmm0, xmm1",
                    "vpaddw xmm0, xmm0, xmm11",
                    "vpsrlw xmm0, xmm0, 2",

                    // 8×u16 alpha -> duplicate each into 16×u16 YMM: [a0,a0,a1,a1,...,a7,a7]
                    "vpunpcklwd xmm2, xmm0, xmm0",
                    "vpunpckhwd xmm3, xmm0, xmm0",
                    "vinserti128 ymm0, ymm2, xmm3, 1",

                    "vpmullw ymm0, ymm0, ymm7",
                    "vpaddw ymm0, ymm0, ymm9",
                    "vpsrlw ymm2, ymm0, 8",
                    "vpaddw ymm0, ymm0, ymm2",
                    "vpaddw ymm0, ymm0, ymm10",
                    "vpsrlw ymm0, ymm0, 8",

                    "vpmovzxbw ymm1, [{duv}]",
                    "vpsubw ymm2, ymm8, ymm0",
                    "vpmullw ymm1, ymm1, ymm2",
                    "vpmullw ymm0, ymm0, ymm6",
                    "vpaddw ymm1, ymm1, ymm0",
                    "vpaddw ymm1, ymm1, ymm9",
                    "vpsrlw ymm2, ymm1, 8",
                    "vpaddw ymm1, ymm1, ymm2",
                    "vpaddw ymm1, ymm1, ymm10",
                    "vpsrlw ymm1, ymm1, 8",

                    "vextracti128 xmm2, ymm1, 1",
                    "vpackuswb xmm1, xmm1, xmm2",
                    "vmovdqu [{duv}], xmm1",

                    "add {m0}, 16",
                    "add {m1}, 16",
                    "add {duv}, 16",
                    "dec {n}",
                    "jnz 2b",

                    duv = inout(reg) duv => _,
                    m0 = inout(reg) m0 => _,
                    m1 = inout(reg) m1 => _,
                    n = inout(reg) n => _,
                    suv = in(reg) suv32,
                    op = in(reg) op16,
                    out("eax") _,
                    out("ymm0") _, out("ymm1") _, out("ymm2") _, out("ymm3") _,
                    out("ymm6") _, out("ymm7") _, out("ymm8") _, out("ymm9") _,
                    out("ymm10") _, out("ymm11") _, out("ymm12") _,
                    options(nostack),
                );
            }
        }

        if done < chroma_len {
            unsafe {
                blend_const_chroma_nv12_scalar(
                    dst_uv.add(done * 2),
                    mask0.add(done * 2),
                    mask1.add(done * 2),
                    chroma_len - done,
                    src_u,
                    src_v,
                    opacity,
                );
            }
        }
    }

    /// AVX-512BW+VL: 16 NV12 UV pairs (32 bytes) per iteration in a single 32×u16 ZMM vector.
    #[target_feature(enable = "avx512bw,avx512vl")]
    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn blend_const_chroma_nv12_avx512(
        dst_uv: *mut u8,
        mask0: *const u8,
        mask1: *const u8,
        chroma_len: usize,
        src_u: u8,
        src_v: u8,
        opacity: u8,
    ) {
        let chunks = chroma_len / 16;
        let done = chunks * 16;

        if chunks > 0 {
            let suv32 = (src_u as u32) | ((src_v as u32) << 16);
            let op16 = opacity as u32;
            let duv = dst_uv;
            let m0 = mask0;
            let m1 = mask1;
            let n = chunks;

            unsafe {
                asm!(
                    "vpbroadcastd zmm6, {suv:e}",
                    "vpbroadcastw zmm7, {op:e}",
                    "mov eax, 255",
                    "vpbroadcastw zmm8, eax",
                    "mov eax, 127",
                    "vpbroadcastw zmm9, eax",
                    "mov eax, 1",
                    "vpbroadcastw zmm10, eax",
                    "mov eax, 2",
                    "vpbroadcastw ymm11, eax",
                    "mov eax, 0x01010101",
                    "vpbroadcastd ymm12, eax",

                    "2:",
                    "vmovdqu ymm0, [{m0}]",
                    "vmovdqu ymm1, [{m1}]",
                    "vpmaddubsw ymm0, ymm0, ymm12",
                    "vpmaddubsw ymm1, ymm1, ymm12",
                    "vpaddw ymm0, ymm0, ymm1",
                    "vpaddw ymm0, ymm0, ymm11",
                    "vpsrlw ymm0, ymm0, 2",

                    // Expand 16×u16 alpha -> 32×u16 ZMM duplicating each alpha for U and V
                    // Lane 0 (0..8) -> low 256, Lane 1 (8..16) -> high 256
                    "vextracti128 xmm3, ymm0, 1",
                    "vpunpcklwd xmm2, xmm0, xmm0",
                    "vpunpckhwd xmm4, xmm0, xmm0",
                    "vinserti128 ymm2, ymm2, xmm4, 1",
                    "vpunpcklwd xmm4, xmm3, xmm3",
                    "vpunpckhwd xmm5, xmm3, xmm3",
                    "vinserti128 ymm4, ymm4, xmm5, 1",
                    "vinserti64x4 zmm0, zmm2, ymm4, 1",

                    "vpmullw zmm0, zmm0, zmm7",
                    "vpaddw zmm0, zmm0, zmm9",
                    "vpsrlw zmm2, zmm0, 8",
                    "vpaddw zmm0, zmm0, zmm2",
                    "vpaddw zmm0, zmm0, zmm10",
                    "vpsrlw zmm0, zmm0, 8",

                    "vpmovzxbw zmm1, ymmword ptr [{duv}]",
                    "vpsubw zmm2, zmm8, zmm0",
                    "vpmullw zmm1, zmm1, zmm2",
                    "vpmullw zmm0, zmm0, zmm6",
                    "vpaddw zmm1, zmm1, zmm0",
                    "vpaddw zmm1, zmm1, zmm9",
                    "vpsrlw zmm2, zmm1, 8",
                    "vpaddw zmm1, zmm1, zmm2",
                    "vpaddw zmm1, zmm1, zmm10",
                    "vpsrlw zmm1, zmm1, 8",

                    "vpmovwb ymmword ptr [{duv}], zmm1",

                    "add {m0}, 32",
                    "add {m1}, 32",
                    "add {duv}, 32",
                    "dec {n}",
                    "jnz 2b",

                    duv = inout(reg) duv => _,
                    m0 = inout(reg) m0 => _,
                    m1 = inout(reg) m1 => _,
                    n = inout(reg) n => _,
                    suv = in(reg) suv32,
                    op = in(reg) op16,
                    out("eax") _,
                    out("zmm0") _, out("zmm1") _, out("zmm2") _, out("zmm3") _,
                    out("zmm4") _, out("zmm5") _, out("zmm6") _, out("zmm7") _,
                    out("zmm8") _, out("zmm9") _, out("zmm10") _, out("ymm11") _,
                    out("ymm12") _,
                    options(nostack),
                );
            }
        }

        if done < chroma_len {
            unsafe {
                blend_const_chroma_nv12_avx2(
                    dst_uv.add(done * 2),
                    mask0.add(done * 2),
                    mask1.add(done * 2),
                    chroma_len - done,
                    src_u,
                    src_v,
                    opacity,
                );
            }
        }
    }
}

// ============================================================================
// aarch64: NEON and SVE hand-written assembly kernels
// ============================================================================

#[cfg(target_arch = "aarch64")]
mod arm64 {
    use super::*;

    /// NEON: 16 luma pixels per iteration using caller-saved v0..v7, v16..v23.
    pub(super) unsafe fn blend_const_luma_neon(dst: *mut u8, mask: *const u8, len: usize, src_y: u8, opacity: u8) {
        let chunks = len / 16;
        let done = chunks * 16;

        if chunks > 0 {
            let src_y16 = src_y as u32;
            let op16 = opacity as u32;
            let d = dst;
            let m = mask;
            let n = chunks;

            unsafe {
                asm!(
                    "dup v16.8h, {src_y:w}",
                    "dup v17.8h, {op:w}",
                    "mov w9, #255",
                    "dup v18.8h, w9",
                    "mov w9, #127",
                    "dup v19.8h, w9",
                    "mov w9, #1",
                    "dup v20.8h, w9",

                    "2:",
                    "ld1 {{v0.16b}}, [{mask}], #16",
                    "ld1 {{v1.16b}}, [{dst}]",

                    // Low 8 pixels
                    "uxtl v2.8h, v0.8b",
                    "uxtl v3.8h, v1.8b",
                    "mul v2.8h, v2.8h, v17.8h",
                    "add v2.8h, v2.8h, v19.8h",
                    "ushr v4.8h, v2.8h, #8",
                    "add v2.8h, v2.8h, v4.8h",
                    "add v2.8h, v2.8h, v20.8h",
                    "ushr v2.8h, v2.8h, #8",

                    "sub v4.8h, v18.8h, v2.8h",
                    "mul v3.8h, v3.8h, v4.8h",
                    "mla v3.8h, v2.8h, v16.8h",
                    "add v3.8h, v3.8h, v19.8h",
                    "ushr v4.8h, v3.8h, #8",
                    "add v3.8h, v3.8h, v4.8h",
                    "add v3.8h, v3.8h, v20.8h",
                    "ushr v3.8h, v3.8h, #8",

                    // High 8 pixels
                    "uxtl2 v5.8h, v0.16b",
                    "uxtl2 v6.8h, v1.16b",
                    "mul v5.8h, v5.8h, v17.8h",
                    "add v5.8h, v5.8h, v19.8h",
                    "ushr v4.8h, v5.8h, #8",
                    "add v5.8h, v5.8h, v4.8h",
                    "add v5.8h, v5.8h, v20.8h",
                    "ushr v5.8h, v5.8h, #8",

                    "sub v4.8h, v18.8h, v5.8h",
                    "mul v6.8h, v6.8h, v4.8h",
                    "mla v6.8h, v5.8h, v16.8h",
                    "add v6.8h, v6.8h, v19.8h",
                    "ushr v4.8h, v6.8h, #8",
                    "add v6.8h, v6.8h, v4.8h",
                    "add v6.8h, v6.8h, v20.8h",
                    "ushr v6.8h, v6.8h, #8",

                    "xtn v3.8b, v3.8h",
                    "xtn2 v3.16b, v6.8h",
                    "st1 {{v3.16b}}, [{dst}], #16",

                    "subs {n}, {n}, #1",
                    "b.ne 2b",

                    dst = inout(reg) d => _,
                    mask = inout(reg) m => _,
                    n = inout(reg) n => _,
                    src_y = in(reg) src_y16,
                    op = in(reg) op16,
                    out("w9") _,
                    out("v0") _, out("v1") _, out("v2") _, out("v3") _,
                    out("v4") _, out("v5") _, out("v6") _,
                    out("v16") _, out("v17") _, out("v18") _, out("v19") _, out("v20") _,
                    options(nostack),
                );
            }
        }

        if done < len {
            unsafe { blend_const_luma_scalar(dst.add(done), mask.add(done), len - done, src_y, opacity) };
        }
    }

    /// SVE: scalable vector-length luma row blending (processes VL/2 pixels per loop iteration).
    #[target_feature(enable = "sve")]
    pub(super) unsafe fn blend_const_luma_sve(dst: *mut u8, mask: *const u8, len: usize, src_y: u8, opacity: u8) {
        if len == 0 {
            return;
        }
        let src_y16 = src_y as u32;
        let op16 = opacity as u32;
        let i: usize = 0;

        unsafe {
            asm!(
                "ptrue p1.h",
                "dup z16.h, {src_y:w}",
                "dup z17.h, {op:w}",
                "mov w9, #255",
                "dup z18.h, w9",
                "mov w9, #127",
                "dup z19.h, w9",
                "mov w9, #1",
                "dup z20.h, w9",

                "2:",
                "whilelo p0.h, {i}, {len}",
                "b.none 3f",

                // Zero-extending byte load directly into 16-bit lanes
                "ld1b z0.h, p0/z, [{mask}, {i}]",
                "ld1b z1.h, p0/z, [{dst}, {i}]",

                // a = div255(mask * opacity + 127)
                "mul z0.h, p1/m, z0.h, z17.h",
                "add z0.h, z0.h, z19.h",
                "lsr z2.h, z0.h, #8",
                "add z0.h, z0.h, z2.h",
                "add z0.h, z0.h, z20.h",
                "lsr z0.h, z0.h, #8",

                // x = dst * (255 - a) + src_y * a + 127
                "sub z2.h, z18.h, z0.h",
                "mul z1.h, p1/m, z1.h, z2.h",
                "mla z1.h, p1/m, z0.h, z16.h",
                "add z1.h, z1.h, z19.h",
                "lsr z2.h, z1.h, #8",
                "add z1.h, z1.h, z2.h",
                "add z1.h, z1.h, z20.h",
                "lsr z1.h, z1.h, #8",

                "st1b z1.h, p0, [{dst}, {i}]",
                "inch {i}",
                "b 2b",
                "3:",

                dst = in(reg) dst,
                mask = in(reg) mask,
                len = in(reg) len,
                i = inout(reg) i => _,
                src_y = in(reg) src_y16,
                op = in(reg) op16,
                out("w9") _,
                out("p0") _, out("p1") _,
                out("z0") _, out("z1") _, out("z2") _,
                out("z16") _, out("z17") _, out("z18") _, out("z19") _, out("z20") _,
                options(nostack),
            );
        }
    }

    /// NEON: 8 YUV420P chroma pixels per iteration (16 mask bytes per row) using `uaddlp` +
    /// `urshr`.
    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn blend_const_chroma_420_neon(
        dst_u: *mut u8,
        dst_v: *mut u8,
        mask0: *const u8,
        mask1: *const u8,
        chroma_len: usize,
        src_u: u8,
        src_v: u8,
        opacity: u8,
    ) {
        let chunks = chroma_len / 8;
        let done = chunks * 8;

        if chunks > 0 {
            let su16 = src_u as u32;
            let sv16 = src_v as u32;
            let op16 = opacity as u32;
            let du = dst_u;
            let dv = dst_v;
            let m0 = mask0;
            let m1 = mask1;
            let n = chunks;

            unsafe {
                asm!(
                    "dup v16.8h, {su:w}",
                    "dup v17.8h, {sv:w}",
                    "dup v18.8h, {op:w}",
                    "mov w9, #255",
                    "dup v19.8h, w9",
                    "mov w9, #127",
                    "dup v20.8h, w9",
                    "mov w9, #1",
                    "dup v21.8h, w9",

                    "2:",
                    "ld1 {{v0.16b}}, [{m0}], #16",
                    "ld1 {{v1.16b}}, [{m1}], #16",
                    "uaddlp v0.8h, v0.16b",
                    "uaddlp v1.8h, v1.16b",
                    "add v0.8h, v0.8h, v1.8h",
                    "urshr v0.8h, v0.8h, #2",

                    // a = div255(avg * opacity + 127)
                    "mul v0.8h, v0.8h, v18.8h",
                    "add v0.8h, v0.8h, v20.8h",
                    "ushr v2.8h, v0.8h, #8",
                    "add v0.8h, v0.8h, v2.8h",
                    "add v0.8h, v0.8h, v21.8h",
                    "ushr v0.8h, v0.8h, #8",

                    "sub v3.8h, v19.8h, v0.8h",

                    // Blend 8 U pixels
                    "ld1 {{v1.8b}}, [{du}]",
                    "uxtl v1.8h, v1.8b",
                    "mul v1.8h, v1.8h, v3.8h",
                    "mla v1.8h, v0.8h, v16.8h",
                    "add v1.8h, v1.8h, v20.8h",
                    "ushr v2.8h, v1.8h, #8",
                    "add v1.8h, v1.8h, v2.8h",
                    "add v1.8h, v1.8h, v21.8h",
                    "ushr v1.8h, v1.8h, #8",
                    "xtn v1.8b, v1.8h",
                    "st1 {{v1.8b}}, [{du}], #8",

                    // Blend 8 V pixels
                    "ld1 {{v1.8b}}, [{dv}]",
                    "uxtl v1.8h, v1.8b",
                    "mul v1.8h, v1.8h, v3.8h",
                    "mla v1.8h, v0.8h, v17.8h",
                    "add v1.8h, v1.8h, v20.8h",
                    "ushr v2.8h, v1.8h, #8",
                    "add v1.8h, v1.8h, v2.8h",
                    "add v1.8h, v1.8h, v21.8h",
                    "ushr v1.8h, v1.8h, #8",
                    "xtn v1.8b, v1.8h",
                    "st1 {{v1.8b}}, [{dv}], #8",

                    "subs {n}, {n}, #1",
                    "b.ne 2b",

                    du = inout(reg) du => _,
                    dv = inout(reg) dv => _,
                    m0 = inout(reg) m0 => _,
                    m1 = inout(reg) m1 => _,
                    n = inout(reg) n => _,
                    su = in(reg) su16,
                    sv = in(reg) sv16,
                    op = in(reg) op16,
                    out("w9") _,
                    out("v0") _, out("v1") _, out("v2") _, out("v3") _,
                    out("v16") _, out("v17") _, out("v18") _, out("v19") _,
                    out("v20") _, out("v21") _,
                    options(nostack),
                );
            }
        }

        if done < chroma_len {
            unsafe {
                blend_const_chroma_420_scalar(
                    dst_u.add(done),
                    dst_v.add(done),
                    mask0.add(done * 2),
                    mask1.add(done * 2),
                    chroma_len - done,
                    src_u,
                    src_v,
                    opacity,
                );
            }
        }
    }

    /// NEON: 8 NV12 UV pairs (16 bytes) per iteration using hardware `ld2`/`st2` deinterleaving!
    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn blend_const_chroma_nv12_neon(
        dst_uv: *mut u8,
        mask0: *const u8,
        mask1: *const u8,
        chroma_len: usize,
        src_u: u8,
        src_v: u8,
        opacity: u8,
    ) {
        let chunks = chroma_len / 8;
        let done = chunks * 8;

        if chunks > 0 {
            let su16 = src_u as u32;
            let sv16 = src_v as u32;
            let op16 = opacity as u32;
            let duv = dst_uv;
            let m0 = mask0;
            let m1 = mask1;
            let n = chunks;

            unsafe {
                asm!(
                    "dup v16.8h, {su:w}",
                    "dup v17.8h, {sv:w}",
                    "dup v18.8h, {op:w}",
                    "mov w9, #255",
                    "dup v19.8h, w9",
                    "mov w9, #127",
                    "dup v20.8h, w9",
                    "mov w9, #1",
                    "dup v21.8h, w9",

                    "2:",
                    "ld1 {{v0.16b}}, [{m0}], #16",
                    "ld1 {{v1.16b}}, [{m1}], #16",
                    "uaddlp v0.8h, v0.16b",
                    "uaddlp v1.8h, v1.16b",
                    "add v0.8h, v0.8h, v1.8h",
                    "urshr v0.8h, v0.8h, #2",

                    "mul v0.8h, v0.8h, v18.8h",
                    "add v0.8h, v0.8h, v20.8h",
                    "ushr v2.8h, v0.8h, #8",
                    "add v0.8h, v0.8h, v2.8h",
                    "add v0.8h, v0.8h, v21.8h",
                    "ushr v0.8h, v0.8h, #8",

                    "sub v3.8h, v19.8h, v0.8h",

                    // Hardware deinterleave 8 UV pairs -> v4.8b (U), v5.8b (V)
                    "ld2 {{v4.8b, v5.8b}}, [{duv}]",
                    "uxtl v4.8h, v4.8b",
                    "uxtl v5.8h, v5.8b",

                    "mul v4.8h, v4.8h, v3.8h",
                    "mla v4.8h, v0.8h, v16.8h",
                    "add v4.8h, v4.8h, v20.8h",
                    "ushr v2.8h, v4.8h, #8",
                    "add v4.8h, v4.8h, v2.8h",
                    "add v4.8h, v4.8h, v21.8h",
                    "ushr v4.8h, v4.8h, #8",

                    "mul v5.8h, v5.8h, v3.8h",
                    "mla v5.8h, v0.8h, v17.8h",
                    "add v5.8h, v5.8h, v20.8h",
                    "ushr v2.8h, v5.8h, #8",
                    "add v5.8h, v5.8h, v2.8h",
                    "add v5.8h, v5.8h, v21.8h",
                    "ushr v5.8h, v5.8h, #8",

                    "xtn v4.8b, v4.8h",
                    "xtn v5.8b, v5.8h",
                    "st2 {{v4.8b, v5.8b}}, [{duv}], #16",

                    "subs {n}, {n}, #1",
                    "b.ne 2b",

                    duv = inout(reg) duv => _,
                    m0 = inout(reg) m0 => _,
                    m1 = inout(reg) m1 => _,
                    n = inout(reg) n => _,
                    su = in(reg) su16,
                    sv = in(reg) sv16,
                    op = in(reg) op16,
                    out("w9") _,
                    out("v0") _, out("v1") _, out("v2") _, out("v3") _,
                    out("v4") _, out("v5") _,
                    out("v16") _, out("v17") _, out("v18") _, out("v19") _,
                    out("v20") _, out("v21") _,
                    options(nostack),
                );
            }
        }

        if done < chroma_len {
            unsafe {
                blend_const_chroma_nv12_scalar(
                    dst_uv.add(done * 2),
                    mask0.add(done * 2),
                    mask1.add(done * 2),
                    chroma_len - done,
                    src_u,
                    src_v,
                    opacity,
                );
            }
        }
    }

    /// SVE: scalable YUV420P chroma blending using `ld2b` to split even/odd mask columns.
    #[target_feature(enable = "sve")]
    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn blend_const_chroma_420_sve(
        dst_u: *mut u8,
        dst_v: *mut u8,
        mask0: *const u8,
        mask1: *const u8,
        chroma_len: usize,
        src_u: u8,
        src_v: u8,
        opacity: u8,
    ) {
        if chroma_len == 0 {
            return;
        }
        let su16 = src_u as u32;
        let sv16 = src_v as u32;
        let op16 = opacity as u32;
        let i: usize = 0;

        unsafe {
            asm!(
                "ptrue p1.h",
                "dup z16.h, {su:w}",
                "dup z17.h, {sv:w}",
                "dup z18.h, {op:w}",
                "mov w9, #255",
                "dup z19.h, w9",
                "mov w9, #127",
                "dup z20.h, w9",
                "mov w9, #1",
                "dup z21.h, w9",
                "mov w9, #2",
                "dup z22.h, w9",

                "2:",
                "whilelo p0.h, {i}, {len}",
                "b.none 3f",

                // Load 2*i offset as 16-bit halfwords (low byte = even col, high byte = odd col)
                "ld1h z0.h, p0/z, [{m0}, {i}, lsl #1]",
                "ld1h z1.h, p0/z, [{m1}, {i}, lsl #1]",

                "and z2.d, z0.d, z19.d",
                "lsr z0.h, z0.h, #8",
                "add z0.h, z0.h, z2.h",

                "and z2.d, z1.d, z19.d",
                "lsr z1.h, z1.h, #8",
                "add z1.h, z1.h, z2.h",

                "add z0.h, z0.h, z1.h",
                "add z0.h, z0.h, z22.h",
                "lsr z0.h, z0.h, #2",

                // a = div255(avg * opacity + 127)
                "mul z0.h, p1/m, z0.h, z18.h",
                "add z0.h, z0.h, z20.h",
                "lsr z2.h, z0.h, #8",
                "add z0.h, z0.h, z2.h",
                "add z0.h, z0.h, z21.h",
                "lsr z0.h, z0.h, #8",

                "sub z3.h, z19.h, z0.h",

                // U
                "ld1b z1.h, p0/z, [{du}, {i}]",
                "mul z1.h, p1/m, z1.h, z3.h",
                "mla z1.h, p1/m, z0.h, z16.h",
                "add z1.h, z1.h, z20.h",
                "lsr z2.h, z1.h, #8",
                "add z1.h, z1.h, z2.h",
                "add z1.h, z1.h, z21.h",
                "lsr z1.h, z1.h, #8",
                "st1b z1.h, p0, [{du}, {i}]",

                // V
                "ld1b z1.h, p0/z, [{dv}, {i}]",
                "mul z1.h, p1/m, z1.h, z3.h",
                "mla z1.h, p1/m, z0.h, z17.h",
                "add z1.h, z1.h, z20.h",
                "lsr z2.h, z1.h, #8",
                "add z1.h, z1.h, z2.h",
                "add z1.h, z1.h, z21.h",
                "lsr z1.h, z1.h, #8",
                "st1b z1.h, p0, [{dv}, {i}]",

                "inch {i}",
                "b 2b",
                "3:",

                du = in(reg) dst_u,
                dv = in(reg) dst_v,
                m0 = in(reg) mask0,
                m1 = in(reg) mask1,
                len = in(reg) chroma_len,
                i = inout(reg) i => _,
                su = in(reg) su16,
                sv = in(reg) sv16,
                op = in(reg) op16,
                out("w9") _,
                out("p0") _, out("p1") _,
                out("z0") _, out("z1") _, out("z2") _, out("z3") _,
                out("z16") _, out("z17") _, out("z18") _, out("z19") _,
                out("z20") _, out("z21") _, out("z22") _,
                options(nostack),
            );
        }
    }

    /// SVE: scalable NV12 chroma blending using halfword loads (low byte = U, high byte = V).
    #[target_feature(enable = "sve")]
    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn blend_const_chroma_nv12_sve(
        dst_uv: *mut u8,
        mask0: *const u8,
        mask1: *const u8,
        chroma_len: usize,
        src_u: u8,
        src_v: u8,
        opacity: u8,
    ) {
        if chroma_len == 0 {
            return;
        }
        let su16 = src_u as u32;
        let sv16 = src_v as u32;
        let op16 = opacity as u32;
        let i: usize = 0;

        unsafe {
            asm!(
                "ptrue p1.h",
                "dup z16.h, {su:w}",
                "dup z17.h, {sv:w}",
                "dup z18.h, {op:w}",
                "mov w9, #255",
                "dup z19.h, w9",
                "mov w9, #127",
                "dup z20.h, w9",
                "mov w9, #1",
                "dup z21.h, w9",
                "mov w9, #2",
                "dup z22.h, w9",

                "2:",
                "whilelo p0.h, {i}, {len}",
                "b.none 3f",

                "ld1h z0.h, p0/z, [{m0}, {i}, lsl #1]",
                "ld1h z1.h, p0/z, [{m1}, {i}, lsl #1]",

                "and z2.d, z0.d, z19.d",
                "lsr z0.h, z0.h, #8",
                "add z0.h, z0.h, z2.h",

                "and z2.d, z1.d, z19.d",
                "lsr z1.h, z1.h, #8",
                "add z1.h, z1.h, z2.h",

                "add z0.h, z0.h, z1.h",
                "add z0.h, z0.h, z22.h",
                "lsr z0.h, z0.h, #2",

                "mul z0.h, p1/m, z0.h, z18.h",
                "add z0.h, z0.h, z20.h",
                "lsr z2.h, z0.h, #8",
                "add z0.h, z0.h, z2.h",
                "add z0.h, z0.h, z21.h",
                "lsr z0.h, z0.h, #8",

                "sub z3.h, z19.h, z0.h",

                // Load interleaved UV as 16-bit halfwords: low byte = U, high byte = V
                "ld1h z4.h, p0/z, [{duv}, {i}, lsl #1]",
                "and z1.d, z4.d, z19.d",
                "lsr z4.h, z4.h, #8",

                // Blend U (z1)
                "mul z1.h, p1/m, z1.h, z3.h",
                "mla z1.h, p1/m, z0.h, z16.h",
                "add z1.h, z1.h, z20.h",
                "lsr z2.h, z1.h, #8",
                "add z1.h, z1.h, z2.h",
                "add z1.h, z1.h, z21.h",
                "lsr z1.h, z1.h, #8",

                // Blend V (z4)
                "mul z4.h, p1/m, z4.h, z3.h",
                "mla z4.h, p1/m, z0.h, z17.h",
                "add z4.h, z4.h, z20.h",
                "lsr z2.h, z4.h, #8",
                "add z4.h, z4.h, z2.h",
                "add z4.h, z4.h, z21.h",
                "lsr z4.h, z4.h, #8",

                // Repack UV halfword: U | (V << 8)
                "lsl z4.h, z4.h, #8",
                "orr z1.h, p1/m, z1.h, z4.h",
                "st1h z1.h, p0, [{duv}, {i}, lsl #1]",

                "inch {i}",
                "b 2b",
                "3:",

                duv = in(reg) dst_uv,
                m0 = in(reg) mask0,
                m1 = in(reg) mask1,
                len = in(reg) chroma_len,
                i = inout(reg) i => _,
                su = in(reg) su16,
                sv = in(reg) sv16,
                op = in(reg) op16,
                out("w9") _,
                out("p0") _, out("p1") _,
                out("z0") _, out("z1") _, out("z2") _, out("z3") _, out("z4") _,
                out("z16") _, out("z17") _, out("z18") _, out("z19") _,
                out("z20") _, out("z21") _, out("z22") _,
                options(nostack),
            );
        }
    }
}

// ============================================================================
// Runtime SIMD dispatch table (initialized once, zero overhead per row)
// ============================================================================

type LumaFn = unsafe fn(*mut u8, *const u8, usize, u8, u8);
type Chroma420Fn = unsafe fn(*mut u8, *mut u8, *const u8, *const u8, usize, u8, u8, u8);
type ChromaNv12Fn = unsafe fn(*mut u8, *const u8, *const u8, usize, u8, u8, u8);

pub(crate) struct Dispatch {
    #[cfg_attr(not(test), allow(dead_code))]
    pub name: &'static str,
    pub luma: LumaFn,
    pub chroma_420: Chroma420Fn,
    pub chroma_nv12: ChromaNv12Fn,
}

pub(crate) fn dispatch() -> &'static Dispatch {
    static DISPATCH: std::sync::LazyLock<Dispatch> = std::sync::LazyLock::new(select_dispatch);
    &DISPATCH
}

fn select_dispatch() -> Dispatch {
    #[cfg(target_arch = "x86_64")]
    {
        if std::arch::is_x86_feature_detected!("avx512bw") && std::arch::is_x86_feature_detected!("avx512vl") {
            return Dispatch {
                name: "x86_64/avx512bw",
                luma: x86::blend_const_luma_avx512,
                chroma_420: x86::blend_const_chroma_420_avx512,
                chroma_nv12: x86::blend_const_chroma_nv12_avx512,
            };
        }
        if std::arch::is_x86_feature_detected!("avx2") {
            return Dispatch {
                name: "x86_64/avx2",
                luma: x86::blend_const_luma_avx2,
                chroma_420: x86::blend_const_chroma_420_avx2,
                chroma_nv12: x86::blend_const_chroma_nv12_avx2,
            };
        }
        return Dispatch {
            name: "x86_64/sse2",
            luma: x86::blend_const_luma_sse2,
            chroma_420: x86::blend_const_chroma_420_sse2,
            chroma_nv12: x86::blend_const_chroma_nv12_sse2,
        };
    }

    #[cfg(target_arch = "aarch64")]
    {
        if std::arch::is_aarch64_feature_detected!("sve") {
            return Dispatch {
                name: "aarch64/sve",
                luma: arm64::blend_const_luma_sve,
                chroma_420: arm64::blend_const_chroma_420_sve,
                chroma_nv12: arm64::blend_const_chroma_nv12_sve,
            };
        }
        return Dispatch {
            name: "aarch64/neon",
            luma: arm64::blend_const_luma_neon,
            chroma_420: arm64::blend_const_chroma_420_neon,
            chroma_nv12: arm64::blend_const_chroma_nv12_neon,
        };
    }

    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    Dispatch {
        name: "scalar",
        luma: blend_const_luma_scalar,
        chroma_420: blend_const_chroma_420_scalar,
        chroma_nv12: blend_const_chroma_nv12_scalar,
    }
}

/// Fixed-point BT.709 RGB → limited-range (Y, U, V) in u8, matching `burn::yuv` within ±1.
#[inline(always)]
pub(crate) fn rgb_to_yuv_fixed(r: u8, g: u8, b: u8) -> (u8, u8, u8) {
    let (r, g, b) = (r as i32, g as i32, b as i32);
    let y = 16 + ((47 * r + 157 * g + 16 * b + 128) >> 8);
    let u = 128 + ((-26 * r - 87 * g + 112 * b + 128) >> 8);
    let v = 128 + ((112 * r - 102 * g - 10 * b + 128) >> 8);
    (y.clamp(0, 255) as u8, u.clamp(0, 255) as u8, v.clamp(0, 255) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simd_matches_scalar_across_all_lengths_and_opacities() {
        let d = dispatch();
        for len in [0usize, 1, 7, 8, 15, 16, 17, 31, 32, 33, 63, 64, 65, 137] {
            for opacity in [0u8, 1, 127, 230, 255] {
                let mask: Vec<u8> = (0..len).map(|i| ((i * 37 + 11) & 255) as u8).collect();
                let mut dst_ref: Vec<u8> = (0..len).map(|i| ((i * 53 + 29) & 255) as u8).collect();
                let mut dst_simd = dst_ref.clone();

                unsafe {
                    blend_const_luma_scalar(dst_ref.as_mut_ptr(), mask.as_ptr(), len, 210, opacity);
                    (d.luma)(dst_simd.as_mut_ptr(), mask.as_ptr(), len, 210, opacity);
                }
                assert_eq!(dst_simd, dst_ref, "luma mismatch ({}, len={len}, op={opacity})", d.name);

                // Also verify SSE2 explicitly on x86_64
                #[cfg(target_arch = "x86_64")]
                {
                    let mut dst_sse2: Vec<u8> = (0..len).map(|i| ((i * 53 + 29) & 255) as u8).collect();
                    unsafe { x86::blend_const_luma_sse2(dst_sse2.as_mut_ptr(), mask.as_ptr(), len, 210, opacity) };
                    assert_eq!(dst_sse2, dst_ref, "sse2 luma mismatch (len={len}, op={opacity})");
                }
            }
        }
    }

    #[test]
    fn simd_chroma_matches_scalar_yuv420p_and_nv12() {
        let d = dispatch();
        for clen in [0usize, 1, 7, 8, 9, 15, 16, 17, 31, 32, 33, 65] {
            for opacity in [0u8, 64, 230, 255] {
                let m0: Vec<u8> = (0..clen * 2).map(|i| ((i * 29 + 7) & 255) as u8).collect();
                let m1: Vec<u8> = (0..clen * 2).map(|i| ((i * 43 + 19) & 255) as u8).collect();

                let mut u_ref: Vec<u8> = (0..clen).map(|i| ((i * 17 + 80) & 255) as u8).collect();
                let mut v_ref: Vec<u8> = (0..clen).map(|i| ((i * 23 + 140) & 255) as u8).collect();
                let (mut u_simd, mut v_simd) = (u_ref.clone(), v_ref.clone());

                unsafe {
                    blend_const_chroma_420_scalar(
                        u_ref.as_mut_ptr(),
                        v_ref.as_mut_ptr(),
                        m0.as_ptr(),
                        m1.as_ptr(),
                        clen,
                        92,
                        164,
                        opacity,
                    );
                    (d.chroma_420)(
                        u_simd.as_mut_ptr(),
                        v_simd.as_mut_ptr(),
                        m0.as_ptr(),
                        m1.as_ptr(),
                        clen,
                        92,
                        164,
                        opacity,
                    );
                }
                assert_eq!(u_simd, u_ref, "420 U mismatch ({}, clen={clen}, op={opacity})", d.name);
                assert_eq!(v_simd, v_ref, "420 V mismatch ({}, clen={clen}, op={opacity})", d.name);

                let mut uv_ref: Vec<u8> = (0..clen * 2).map(|i| ((i * 31 + 60) & 255) as u8).collect();
                let mut uv_simd = uv_ref.clone();
                unsafe {
                    blend_const_chroma_nv12_scalar(
                        uv_ref.as_mut_ptr(),
                        m0.as_ptr(),
                        m1.as_ptr(),
                        clen,
                        92,
                        164,
                        opacity,
                    );
                    (d.chroma_nv12)(uv_simd.as_mut_ptr(), m0.as_ptr(), m1.as_ptr(), clen, 92, 164, opacity);
                }
                assert_eq!(uv_simd, uv_ref, "NV12 mismatch ({}, clen={clen}, op={opacity})", d.name);

                #[cfg(target_arch = "x86_64")]
                {
                    let mut u_sse2: Vec<u8> = (0..clen).map(|i| ((i * 17 + 80) & 255) as u8).collect();
                    let mut v_sse2: Vec<u8> = (0..clen).map(|i| ((i * 23 + 140) & 255) as u8).collect();
                    let mut uv_sse2: Vec<u8> = (0..clen * 2).map(|i| ((i * 31 + 60) & 255) as u8).collect();
                    unsafe {
                        x86::blend_const_chroma_420_sse2(
                            u_sse2.as_mut_ptr(),
                            v_sse2.as_mut_ptr(),
                            m0.as_ptr(),
                            m1.as_ptr(),
                            clen,
                            92,
                            164,
                            opacity,
                        );
                        x86::blend_const_chroma_nv12_sse2(
                            uv_sse2.as_mut_ptr(),
                            m0.as_ptr(),
                            m1.as_ptr(),
                            clen,
                            92,
                            164,
                            opacity,
                        );
                    }
                    assert_eq!(u_sse2, u_ref, "sse2 420 U mismatch");
                    assert_eq!(v_sse2, v_ref, "sse2 420 V mismatch");
                    assert_eq!(uv_sse2, uv_ref, "sse2 NV12 mismatch");
                }
            }
        }
    }
}
