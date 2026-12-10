// SPDX-License-Identifier: AGPL-3.0-or-later

use ffmpeg_src as _;
#[cfg(target_os = "linux")]
use libdisplay_info_src as _;
#[cfg(target_os = "linux")]
use libdrm_src as _;
use libplacebo_src as _;
#[cfg(windows)]
use zlib_src as _;
