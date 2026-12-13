# Cobia for Windows

The desktop app for [cobia](https://github.com/getcobia/cobia), a small self-hosted
media server for your shows, movies, music and books. It needs a Cobia server to connect to.

## Installing

The release's `-setup.exe` installs the app for you alone, without asking for an administrator: it
shows up in the Start menu, `cobia://` links (Watch Together invites, for one) open in it, and
Settings → Apps → Installed apps can uninstall it again.

The zip needs no installing: unzip it wherever you like and open `cobia-desktop.exe`. The first
start teaches Windows to open `cobia://` links in it, from wherever the folder is then.

Your servers and settings are in `%APPDATA%\cobia` and `%LOCALAPPDATA%\cobia`; sign-ins
are in Credential Manager, under `cobia/server-…`.

## Requirements

- 64-bit Windows 10 (version 1903 or later) or Windows 11.
- A Vulkan driver, which current drivers for AMD, Intel and NVIDIA graphics all include.
- For hardware decoding, NVIDIA's driver (CUDA) on NVIDIA, and DXVA2 on AMD and Intel.

## Licenses

Cobia is free software under the GNU Affero General Public License version 3 or later; see
`LICENSE`. `THIRD_PARTY_LICENSES` has the notices of everything it's built with, and where to get
their source.
