# Multi-USB GRUB footer patch

This source patch is for the GRUB 2.04 source bundled in Ventoy 1.1.19. The unmodified source archive remains at `../ventoy-v1.1.19-source.tar.gz` (SHA-256 `5a6569c8303d85c8889d4cea553ed70eda7c483853d531f7fdb8946ce83ceb51`). Apply it from the extracted `Ventoy-1.1.19/GRUB2/MOD_SRC/grub-2.04/grub-core` directory with:

```sh
patch -p1 < /path/to/grub204-theme-loader-no-injected-footer.patch
```

The patch removes a theme-loader-injected `[Unofficial Ventoy]` footer and explicitly terminates the theme buffer. It leaves the upstream source archive, copyright notices, and license text unchanged. The project retains the Ventoy GPL-3.0 license copy at `../../../THIRD_PARTY_LICENSES/Ventoy-GPL-3.0.txt`.

The app's production asset slots in this internal candidate are the BIOS core `android/app/src/main/assets/ventoy/core.img.xz` (SHA-256 `7b88e690bcbe952d95cc264d97fc89be71e703032a3b5b445597a07a5f23e74f`) and UEFI image `android/app/src/main/assets/ventoy/vtoyefi.img.xz` (SHA-256 `c502f86506875bf8edc17cff5ec8ce0b251ee6a01b5b249182831a5f859738fc`). The bundled dark-gold theme and Unicode PFF2 font are separately documented in `android/core/THIRD_PARTY_LICENSES/UNIFONT-PFF2-GENERATION.txt`.

The real app-written Debian 13.8 USB QEMU evidence for this candidate is retained outside this source tree in `/workspace/artifacts/` with `LoopbackPatchV3NotoFirst` in the filenames. It records BIOS xHCI and UEFI xHCI nested-menu and installer-start results. Those QEMU checks do not constitute an Android APK runtime, Windows installer, or WinPE test.
