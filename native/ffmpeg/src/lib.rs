// SPDX-License-Identifier: AGPL-3.0-or-later

use dav1d_src as _;
#[cfg(all(feature = "nvdec", not(target_vendor = "apple")))]
use ffnvcodec_src as _;
use lame_src as _;
#[cfg(not(any(target_vendor = "apple", windows)))]
use libva_src as _;
use nasm_src as _;
use opus_src as _;
use x264_src as _;
use zimg_src as _;
#[cfg(windows)]
use zlib_src as _;
