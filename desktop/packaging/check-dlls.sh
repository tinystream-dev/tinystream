#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Fails unless every DLL <exe> imports comes with Windows, since the zip brings none of its own:
# mingw's C++ runtime and threads are linked statically. GPU drivers, Vulkan and webauthn.dll are
# loaded at runtime or ship with Windows 10 and later.
#
#   desktop/packaging/check-dlls.sh <exe>

set -eu

exe=$1
status=0
dlls=$(x86_64-w64-mingw32-objdump -p "$exe" | sed -n 's/^\tDLL Name: //p' | tr '[:upper:]' '[:lower:]' | sort -u)

for dll in $dlls; do
    case "$dll" in
        api-ms-win-*.dll) ;;
        advapi32.dll | avrt.dll | bcrypt.dll | bcryptprimitives.dll | combase.dll | crypt32.dll | dbghelp.dll) ;;
        dwmapi.dll | dxgi.dll | gdi32.dll | imm32.dll | iphlpapi.dll | kernel32.dll | msvcrt.dll | ntdll.dll) ;;
        ole32.dll | oleaut32.dll | opengl32.dll | propsys.dll | rpcrt4.dll | secur32.dll | setupapi.dll) ;;
        shell32.dll | shlwapi.dll | user32.dll | userenv.dll | uxtheme.dll | version.dll | webauthn.dll) ;;
        winmm.dll | ws2_32.dll | mswsock.dll | ncrypt.dll | comctl32.dll | comdlg32.dll | d3d11.dll | d3d9.dll) ;;
        mfplat.dll | mf.dll | mfreadwrite.dll | dxva2.dll | hid.dll | cfgmgr32.dll | powrprof.dll) ;;
        *)
            echo "$exe imports $dll, which doesn't come with Windows" >&2
            status=1
            ;;
    esac
done

echo "$exe imports:"
printf '  %s\n' $dlls
exit $status
