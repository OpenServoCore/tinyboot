# Changelog

Releases up through `v0.4.0` were workspace-wide and tagged `vX.Y.Z`. From `0.4.1` onwards crates ship independently and headers/tags use the form `<crate> X.Y.Z` / `<crate>-vX.Y.Z`.

## [Unreleased]

### Changed

- tinyboot-core: the write path fills its page buffer by index, with the bounds it relies on stated once, instead of through raw pointers. The CH32V003 bootloader with every option is 22 bytes smaller.

## [tinyboot 0.5.2] - 2026-10-20

### Fixed

- A refused reset to the app reports that an update is in progress or no app is flashed, instead of only the former.

## [tinyboot-ch32 0.7.1] - 2026-10-20

### Changed

- `Storage` overrides `app_present()` without the length check, since its app base is always readable flash. The bootloader's reset guard from tinyboot-core 0.6.2 costs 4 bytes instead of 18.

## [tinyboot-core 0.6.2] - 2026-10-20

### Added

- `Storage::app_present()`, provided: the app region's first word is programmed. A platform that knows its region holds a word overrides it without the length check.

### Fixed

- The bootloader refuses `Reset` to the app with `Unsupported` when the app region's first word is erased, as it does mid-update, and stays in the bootloader. A system-flash bootloader hands off by boot mode without checking the app, so a chip with no app flashed jumped into blank flash and hung until a power cycle.

## [tinyboot-protocol 0.5.1] - 2026-10-20

### Changed

- The crate builds for little-endian targets only. The typed payloads (`InfoData`, `EraseData`, `VerifyData`) are padding-free `repr(C)` structs whose in-memory bytes are their wire bytes, so a host may read them straight from a received buffer. Every tinyboot device and host so far is little-endian.

## [tinyboot-core 0.6.1] - 2026-10-20

### Added

- `App::reset(mode, baud)` resets into the bootloader or the app, storing the bootloader's baud first when given. An app with its own protocol uses it to start a firmware update.

### Changed

- The app's `Reset` command goes through `App::reset`, so it skips the metadata write when the baud is already stored.

## [tinyboot 0.5.1] - 2026-10-20

### Fixed

- `tinyboot` on a single wire skips its own request echo even when the echo arrives damaged, instead of taking it for the device's reply and resending a write the device already took.

## [tinyboot 0.5.0] - 2026-10-20

### Added

- `tinyboot discover` lists the addressable devices on a shared bus by unique id, with mode, versions and compatibility key, walking the id tree with `Select`.
- `--uid <hex>` on every device command picks one device by unique id (a unique prefix of whole bytes is enough). Without it the CLI selects the only device, refuses when several answer, and uses a device without addressing as it is.
- `tinyboot baud <rate>` stores the bootloader's baud and resets the device back into its current mode; in bootloader mode it reconnects at the new rate to check the bootloader answers. `tinyboot baud default` restores the build default.

### Changed

- Port auto-detection probes with an empty-prefix `Select` instead of Info, so it finds addressable devices too.
- `tinyboot reset` and `tinyboot flash --reset` wait for the bootloader's reply and report a refused reset to the app.
- `tinyboot flash` writes in chunks of the device's `max_payload` and, when the bootloader has a compatibility key, refuses an image with another key before erasing. `tinyboot info` prints the stored boot baud, the compatibility key and `max_payload`.

## [tinyboot-ch32 0.7.0] - 2026-10-20

### Added

- Addressable devices for a shared bus. `boot::run` takes the bus addressing: `Addressable::new(chip_uid)` keeps the bootloader silent until a host selects it by the chip's 96-bit unique id, `Unaddressed` answers every frame as before. `app::new_addressable_app(ctl, wait_bytes)` does the same in the app. `chip_uid` reads the ESIG unique id, and `Usart` implements `Transport::wait_bytes` from its baud divisor.
- `boot_version!(compat = "name")` and `app_version!(compat = "name")` (re-exported from core): a bootloader with a compatibility key accepts only app images with the same key. The V00x and V103 examples set one. `boot` and `app` also re-export `compat_key` and `pack_version`, for an image that sets its own `version = ...`.
- The bootloader runs its USART at the baud stored in boot metadata, falling back to `UsartConfig::baud` when nothing is stored or `pclk` cannot reach the rate (divisor below 16). Divisors are computed at build time, so there is no runtime divide; the CH32V003 example bootloader grows by 64 bytes.
- `app::BaudRate` re-export for `App::set_baud` / `App::baud`.
- `boot::run_with_payload::<N>` runs the bootloader with an `N`-byte frame payload (at least 18; a Write may span flash pages); `boot::run` uses the 52-byte default.

### Changed

- **Breaking:** `boot::run` and `boot::run_with_payload` take a third argument, the bus addressing (`Unaddressed` for the previous behavior).
- **Breaking:** `BaudRate` is `tinyboot_protocol::BaudRate`, a `u8` index enum with `hz()`, instead of a `u32` enum whose discriminant was the rate.
- **Breaking:** the USART wire and DE pin are chosen by type, and the `half-duplex` cargo feature is gone. `UsartConfig` takes `wire: FullDuplex { rx_pull, drive }` (`PushPull` / `OpenDrain`) or `HalfDuplex { drive }` (`PushPullWhileSending` / `OpenDrain`), and `tx_en: NoTxEn` or `TxEn { pin, tx_level }` (was `Option<TxEnConfig>`). A bootloader builds only the pin switching its setup needs, with each switch precomputed in `Usart::new` (one BSHR store for the DE pin, one CNF0 bit flip for push-pull while sending), and `HalfDuplex { drive: PushPull }` does not compile. Bootloaders shrink: CH32V003 example 40 bytes, CH32V00x 48, CH32V103 68, a half-duplex CH32V006 board 164.
- The DE pin's GPIO clock is enabled in `Usart::new`'s single RCC write, and `set_boot_mode` is shared by the hand-off and Reset paths.
- The DE pin is set to its RX level before it turns output, so it no longer passes through the reset-default low at init.
- **Breaking:** boot metadata is 12 bytes: a `baud` index byte (`0xFF` = build default) and 3 reserved bytes follow `app_size`. Existing metadata reads as the build default.

## [tinyboot-core 0.6.0] - 2026-10-20

### Added

- `addressing`: the `Addressing` trait, `Unaddressed`, and `Addressable::new(uid)` for devices sharing a bus. An addressable device answers `Select` when its id starts with the prefix, after a slot of 0 to 15 byte-times drawn from its id and the host's seed, and any other command only while selected. It never answers a frame it cannot read or another device's reply. `Dispatcher::with_addressing`, `Core::with_addressing` and `App::with_addressing` take it.
- `Transport::wait_bytes(n)`, a wait of about `n` byte-times for the `Select` slot; the default returns at once.
- Compatibility keys. `boot_version!` and `app_version!` take `compat = "name"` (hashed at compile time) or `compat_key = <u32>`, and end the image with a 6-byte tail, `ImageTail { compat, version }`. A `version = <u16>` argument, alone or after the key, replaces the crate's `Cargo.toml` version; `pack_version` is re-exported to build one. A bootloader with a key refuses `Verify` of an image with another key, or none, with `Status::Incompatible` and stays in `Updating`; without a key it carries no check (with LTO the unset key folds away).
- `Reset` with `ResetFlags::BAUD` stores addr byte 0 as the bootloader's baud before resetting, in the bootloader and in `App::poll`.
- `App::baud` returns the stored bootloader baud; `App::set_baud` stores one, skipping the flash write when it is already stored.

### Changed

- **Breaking:** `BootMetaStore` has `baud` and `set_baud`, and `refresh` keeps the stored baud.
- **Breaking:** `Core`, `Dispatcher` and `App` take the frame's payload capacity as a const parameter (default `DEFAULT_PAYLOAD`), and `AppConfig` has `boot_compat`. Info reports the stored boot baud, the bootloader's compatibility key and the payload capacity, in both modes.
- **Breaking:** the image tail is 6 bytes, `[compat u32, version u16]`, read through the `__tb_tail` symbol the macros define. `tb-app.x` starts it word-aligned and exports `__tb_boot_tail` (was `__tb_boot_version_addr`); `tb-boot.x` places it in the last 6 bytes of BOOT. The version stays in the last 2 bytes of each image.
- **Breaking:** writes collect in a one-page buffer instead of a two-page ring buffer, and the `ringbuf` module is gone. `BUF` on `Core` and `Dispatcher` is the storage's write size (was twice it), halving the RAM. The CH32V003 example bootloader shrinks by about 100 bytes.
- The bootloader flushes its `Reset` reply before it resets; the last bytes of the reply used to be cut off.
- `Reset` to the app is refused with `Unsupported` while an update is in progress (`Updating`). Chips that hand off by run mode start the app without the bootloader checking META, so a half-written image used to run. `Reset` with `BOOTLOADER` and `Erase` still restart the update.

## [tinyboot-protocol 0.5.0] - 2026-10-20

### Added

- `Cmd::Select` (0x05), data `[seed, prefix_len, prefix..]`: selects every addressable device whose unique id starts with the prefix, and deselects the rest.
- `Frame<N>` and `Data<N>` take the payload capacity as a const parameter, `DEFAULT_PAYLOAD` = 52 so a whole frame fits one 64-byte USB full-speed packet.
- `Status::Incompatible` (0x07), `COMPAT_UNSET` and `compat_key(name)`, a compile-time 32-bit FNV-1a hash that never returns `COMPAT_UNSET`.
- `BaudRate`, the 14 rates from 9600 to 3M as append-only `u8` indices, with `hz`, `from_u8`, `from_hz` and `ALL`.
- `ResetFlags::BAUD`: store addr byte 0 as the bootloader's baud before resetting.

### Changed

- **Breaking:** Info is 18 bytes: `mode` shrinks to a `u8`, followed by `boot_baud` (stored bootloader baud index), `compat` (the bootloader's compatibility key) and `max_payload`. `MAX_PAYLOAD` (64) is replaced by the `Frame<N>` capacity.

## [tinyboot-protocol 0.4.1] - 2026-10-19

### Fixed

- `Frame::default` writes the header fields in place and leaves `data` uninitialized. It used to `assume_init` the whole frame and assign fields, which is undefined behavior for the enum fields and let LLVM build the frame with a 64-byte `memcpy` of the payload. Images that pulled in `memcpy` for it shrink (a CH32V006 bootloader by 472 bytes); the example images are byte-identical.

## [tinyboot-ch32 0.6.0] - 2026-10-19

### Changed

- `tinyboot-ch32` now depends on `ch32-metapac` 0.1.2 from crates.io instead of git, and is published to crates.io. Boot images are byte-identical to 0.5.0 builds against the git pin.
- Requires `tinyboot-core` 0.5.0 (`__tb_app_capacity`).

### Fixed

- The app region is `LENGTH(APP)` instead of `ORIGIN(META) - ORIGIN(APP)`. On a `memory.x` with regions between `APP` and `META` (app settings, calibration), Info reported the larger span as `capacity` and Erase/Write accepted it, so `tinyboot flash` and `tinyboot erase` wiped those regions. Maps where `APP` ends at `META` are unchanged.

## [tinyboot-core 0.5.0] - 2026-10-19

### Added

- `tb-boot.x` defines `__tb_app_capacity = LENGTH(APP)` and fails the link when `APP` overlaps `META`.

### Fixed

- `tb-app.x` anchors `.tb_version` at the end of `.data`'s load image instead of the location counter, which after `.data` is a RAM address: with qingke-rt 0.8 the version tag landed in RAM and the app failed to link.

### Removed

- **Breaking:** `tb-app.x` no longer collects `.vector_table.interrupts` / `.vector_table.external_interrupts` into `.tb_vectors`; qingke-rt 0.8 keeps every vector inside `.vector_table`. Apps need qingke-rt 0.8.

## [tinyboot-ch32 0.5.0] - 2026-07-11

### Changed

- **Breaking:** `tinyboot-ch32`: duplex selection moved from runtime config to compile time. The `Duplex` enum and `UsartConfig::duplex` are gone; enable the new `half-duplex` cargo feature for single-wire operation (full duplex is the default, and `rx_pull` only exists without the feature). Half-duplex now uses a shared-bus drive discipline: the wire parks open-drain while idle and drives push-pull only around writes, so an idle node never contends with the wire's other talkers — **an external pull-up on the wire is now a hardware requirement** (it owns the idle mark level). Costs ~130 bytes over full duplex; full-duplex binaries are byte-identical to before.

### Fixed

- `tinyboot-ch32`: half-duplex raises HDSEL before TE — the reverse order latched the TX output LOW until the first own transmission, clamping the wire from init (measured on CH32V006).

## [tinyboot-ch32-rt 0.4.1] - 2026-05-08

### Fixed

- Trim `link.x` to drop unused vector-table / exception / trap KEEPs the bootloader never produces. Boot binaries are now tolerant of downstream PACs (e.g. `ch32-metapac` with the `rt` feature) emitting `__EXTERNAL_INTERRUPTS` under cargo feature unification — `--gc-sections` drops the unreferenced static. Bootloader flash size is unchanged.

## [tinyboot-ch32 0.4.1] - 2026-05-07

### Added

- Re-export `ch32-metapac` as `tinyboot_ch32::pac` so bootloader binaries can do register-level customization (e.g. clock or flash-latency setup before `boot::run`) without a separate metapac dep.
- `BaudRate` enum extended up to 3 Mbps (`B500000`, `B750000`, `B1000000`, `B1500000`, `B2000000`, `B3000000`).

## [tinyboot 0.4.1] - 2026-05-07

### Changed

- On a single-wire bus the host hears its own request frame back; the client now skips frames whose status is `Request` so single-wire / DXL TTL setups work without extra flags.

## [v0.4.0] - 2026-04-19

### Added

- **CH32V00x support** — full bootloader and app support for CH32V002/V004/V005/V006/V007 (system flash at `0x1FFF0000`, 3KB + 256B).
- `tinyboot-ch32-rt` crate: minimal `_start` + `link.x` for bootloader binaries that can't afford full `qingke-rt`.
- V103 split BOOT/BOOT2 system-flash regions: UART transport placed in `.text2` (second region) so all features fit.
- `tx_en` support in the CH32V00x example app for RS-485 / DXL TTL loopback.

### Changed

- **Breaking:** protocol address reduced to 24 bits; addr byte 3 is now a per-command `Flags` byte. `WriteFlags::FLUSH` replaces the standalone `Cmd::Flush`; `ResetFlags::BOOTLOADER` replaces `addr=1` signaling on Reset.
- **Breaking:** `Frame::addr: u32` split into `addr_lo: u16` + `addr_hi: u8` + `flags: Flags` union; use `Frame::addr()` / `Frame::set_addr()` accessors.
- **Breaking:** merged `tinyboot-ch32-hal`, `tinyboot-ch32-boot`, and `tinyboot-ch32-app` into a single `tinyboot-ch32` crate (`::boot`, `::app`, `::hal` modules).
- **Breaking:** replaced `BootMode` with `RunMode { HandOff, Service }`, and reshaped `BootCtl` around `run_mode()`/`set_run_mode()`, `reset()`, and `hand_off()`.
- **Breaking:** `tinyboot_core::traits` flattened; `BootClient` gone, app behaviour moved to `tinyboot_core::app::App`.
- **Breaking:** V103 + `system-flash` `BootCtl::new` now takes `(Pin, Level, u32)` for the external BOOT0 circuit; other combinations stay unit-arg.
- **Breaking:** removed `Storage::unlock()` — flash lock/unlock is now scoped per operation inside the HAL.
- Switched `ch32-metapac` to git for V00x support.
- Run-mode persistence split into variant-specific backends (`BOOT_MODE` register on V003 system-flash, RAM magic word elsewhere, placed at the last 4 bytes of RAM to avoid colliding with `qingke-rt`'s highcode-init flag).
- Non-HAL `bool` parameters converted to enums (`Duplex`, `Level`, `Pull`, `RunMode`, `BootSrc`).
- Dispatcher refactored for readability and reduced size (eliminated `.rodata` jump table; shared `frame.send` path).

### Fixed

- Dispatcher now flushes the transport after send — required for RS-485 / DXL TTL half-duplex.
- Ring buffer properly reset after flush.

## [v0.3.0] - 2026-04-15

### Added

- **CH32V103 support** — full bootloader and app support for CH32V103 (Qingke V3A core), including system-flash and user-flash modes with GPIO-controlled boot mode selection
- **Decoupled protocol frame size from flash page size** — ring buffer accumulates writes and flushes full pages, with new Flush command and fast write support
- **CLI retry on CRC mismatch** — automatic retry from page boundary on corrupted response frames

### Changed

- **Breaking:** reorganized into multi-workspace structure (lib/, ch32/, cli/, examples/)
- **Breaking:** `tinyboot` crate renamed to `tinyboot-core`; CLI crate renamed from `tinyboot-cli` to `tinyboot`
- **Breaking:** boot metadata moved from option bytes to last page of user flash
- Switched to OpenServoCore fork of qingke/qingke-rt — fixes mtvec, adds V3A support; removed `fix_mtvec!()` workaround
- Removed defmt and `tinyboot-macros` from bootloader
- Multi-chip CI coverage for all CH32V003 and CH32V103 variants

### Fixed

- Protocol write alignment check only on first write
- UB in boot metadata reads

## [v0.2.1] - 2026-03-25

### Fixed

- **UB in boot metadata reads** — fixed memory alignment issue by using `u32` buffer and casting back to `u8` array
- **App version display** — fixed `app_version` read and app boot for user-flash example
- **mtvec for apps behind bootloader** — `qingke-rt` hardcodes `mtvec = 0x0`, breaking interrupts in apps loaded at non-zero addresses; added `fix_mtvec!` macro to `tinyboot-ch32-app` that wraps `_setup_interrupts` via linker `--wrap` to rewrite `mtvec` to the actual vector table base
- **Peripheral cleanup before app jump** — properly reset APB2 peripherals (`rcc::reset_apb2`) before jumping to app, preventing stale peripheral state from leaking into the application
- **defmt panics on app→bootloader reset** — split bootloader runtime into `v2.S` (minimal, no .data/.bss init) and `v2_full.S` (full init for defmt); the `defmt` feature selects the appropriate startup

### Added

- **CLI logging** — `env_logger` support; set `RUST_LOG=debug` for protocol-level diagnostics

### Optimized

- ~180 bytes saved in system-flash bootloader via aggressive inlining, CRC/payload merge, batched RCC enable, custom `read_exact`/`write_all` overrides, and boot version cleanup
- All CH32V003 chip variants added with CI coverage

## [v0.2.0] - 2026-03-20

### Changed

- **Breaking:** Verify command now carries `app_size` in the addr field
- **Breaking:** `BootMetaStore` trait: `trials_remaining()` replaced by `has_trials() -> bool`; `refresh()` takes an additional `app_size` parameter
- **Breaking:** `BootMetaStore::new()` replaced by `Default` impl (`BootMetaStore::default()`)
- **Breaking:** `BootCtl::system_reset()` takes `BootMode` enum (`App` / `Bootloader`) instead of `bool`
- CRC16 validation now covers only actual firmware bytes, not the entire flash region
- CLI only writes actual firmware data — no more 0xFF padding to fill the region
- App version read from end of binary (`flash[app_size-2..app_size]`) instead of end of flash region
- Linker script places `.tinyboot_version` after all other flash content (end of binary) instead of at end of flash region
- OB metadata expanded from 8 to 16 bytes (added app_size u32 field)
- System flash memory.x corrected to LENGTH=1920 (actual system flash size)

### Added

- `iwdg::feed()` in HAL — feeds the independent watchdog timer before OB erase in app-side `confirm()` to prevent watchdog reset during the critical OB erase+rewrite window
- `BootMode` enum (`App` / `Bootloader`) — replaces bare `bool` in boot control APIs
- `has_trials() -> bool` on `BootMetaStore` trait — simpler and avoids software popcount on targets without hardware support

### Optimized

- Startup assembly stripped to 20 bytes (from 88) — removed .data copy loop, .bss zero loop, and alignment padding since the bootloader uses no mutable statics
- Flash time reduced proportionally to firmware size (e.g. 5KB app on 16KB chip: ~8s vs full-region flash)
- CRC verification faster — only covers firmware bytes

## [v0.1.0] - 2026-03-20

Initial release.
