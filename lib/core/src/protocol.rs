use crate::addressing::{self, Addressing, Unaddressed};
use crate::platform::Platform;
use crate::traits::{BootCtl, BootMetaStore, BootState, RunMode, Storage, Transport};
use tinyboot_protocol::crc::{CRC_INIT, crc16};
use tinyboot_protocol::frame::{DEFAULT_PAYLOAD, Frame, InfoData, VerifyData};
use tinyboot_protocol::{COMPAT_UNSET, Cmd, ReadError, ResetFlags, Status, WriteFlags};

/// Protocol dispatcher with write buffering.
///
/// Writes are accumulated in a page buffer and written a page at a time.
/// The host sets [`WriteFlags::FLUSH`] on the last write of each contiguous
/// region to commit the trailing partial page. `BUF` is the page, the
/// storage's write size; `P` is the frame's data capacity, reported by Info.
pub struct Dispatcher<
    'a,
    T: Transport,
    S: Storage,
    B: BootMetaStore,
    C: BootCtl,
    const BUF: usize,
    const P: usize = DEFAULT_PAYLOAD,
    A: Addressing = Unaddressed,
> {
    /// Platform peripherals.
    pub platform: &'a mut Platform<T, S, B, C>,
    /// Reusable frame buffer.
    pub frame: Frame<P>,
    /// Page being filled; `fill` bytes, ending just before `next`.
    page: Page<BUF>,
    fill: usize,
    /// Address of the next sequential write; [`ANY`] after a flush.
    next: u32,
    /// Bus addressing: [`Unaddressed`] or [`Addressable`](crate::addressing::Addressable).
    pub addressing: A,
}

/// No write is pending: the next may start at any page-aligned address.
const ANY: u32 = u32::MAX;

#[repr(align(4))]
struct Page<const N: usize>([core::mem::MaybeUninit<u8>; N]);

impl<'a, T: Transport, S: Storage, B: BootMetaStore, C: BootCtl, const BUF: usize, const P: usize>
    Dispatcher<'a, T, S, B, C, BUF, P, Unaddressed>
{
    /// Create an unaddressed dispatcher over the given platform.
    pub fn new(platform: &'a mut Platform<T, S, B, C>) -> Self {
        Self::with_addressing(platform, Unaddressed)
    }
}

impl<
    'a,
    T: Transport,
    S: Storage,
    B: BootMetaStore,
    C: BootCtl,
    const BUF: usize,
    const P: usize,
    A: Addressing,
> Dispatcher<'a, T, S, B, C, BUF, P, A>
{
    /// Create a dispatcher over the given platform and bus addressing.
    pub fn with_addressing(platform: &'a mut Platform<T, S, B, C>, addressing: A) -> Self {
        Self {
            platform,
            frame: Frame::default(),
            page: Page([const { core::mem::MaybeUninit::uninit() }; BUF]),
            fill: 0,
            next: ANY,
            addressing,
        }
    }

    fn write_page(&mut self, end: u32, n: usize) {
        // SAFETY: the first n <= BUF bytes were filled.
        let data = unsafe { core::slice::from_raw_parts(self.page.0.as_ptr().cast::<u8>(), n) };
        if self.platform.storage.write(end - n as u32, data).is_err() {
            self.frame.status = Status::WriteError;
        }
    }

    #[inline(always)]
    fn cmd_write(
        &mut self,
        addr: u32,
        data_len: usize,
        flags: WriteFlags,
        capacity: u32,
        state: BootState,
    ) {
        const { assert!(BUF == S::WRITE_SIZE) };
        if state != BootState::Updating {
            self.frame.status = Status::Unsupported;
            return;
        }

        let mut fill = self.fill;
        if addr + data_len as u32 > capacity
            || if self.next == ANY {
                !addr.is_multiple_of(BUF as u32)
            } else {
                addr != self.next
            }
        {
            self.frame.status = Status::AddrOutOfBounds;
            return;
        }

        let mut next = addr;
        // SAFETY: frame.read() validated data_len <= P, and fill < BUF holds
        // between calls: a full page is written out and fill reset at once.
        unsafe { core::hint::assert_unchecked(data_len <= P && fill < BUF) };
        for i in 0..data_len {
            // SAFETY: the payload union is plain bytes.
            self.page.0[fill].write(unsafe { self.frame.data.raw[i] });
            fill += 1;
            next += 1;
            if fill == BUF {
                self.write_page(next, BUF);
                fill = 0;
            }
        }
        if flags.contains(WriteFlags::FLUSH) {
            if fill != 0 {
                self.write_page(next, fill);
                fill = 0;
            }
            next = ANY;
        }
        self.fill = fill;
        self.next = next;
    }

    #[inline(always)]
    fn cmd_erase(&mut self, addr: u32, capacity: u32, state: BootState) {
        let erase_size = S::ERASE_SIZE as u32;
        let byte_count = unsafe { self.frame.data.erase }.byte_count as u32;

        if !addr.is_multiple_of(erase_size)
            || !byte_count.is_multiple_of(erase_size)
            || byte_count == 0
            || addr + byte_count > capacity
        {
            self.frame.status = Status::AddrOutOfBounds;
            return;
        }

        match state {
            BootState::Idle => {
                if self.platform.boot_meta.advance().is_err() {
                    self.frame.status = Status::WriteError;
                }
            }
            BootState::Validating => {
                if self
                    .platform
                    .boot_meta
                    .refresh(0xFFFF, BootState::Updating, 0xFFFF_FFFF)
                    .is_err()
                {
                    self.frame.status = Status::WriteError;
                }
            }
            BootState::Updating => {}
        }

        if self.frame.status == Status::Ok
            && self
                .platform
                .storage
                .erase(addr, addr + byte_count)
                .is_err()
        {
            self.frame.status = Status::WriteError;
        }
    }

    // Out of line: smaller, as LLVM spills around it when inlined.
    #[inline(never)]
    fn cmd_info(&mut self, capacity: u32) {
        let app_sz = self.platform.boot_meta.app_size();
        let app_ver = if app_sz != 0xFFFF_FFFF {
            // SAFETY: non-default app_size implies Verify bounded it.
            let base = self.platform.storage.as_slice().as_ptr();
            unsafe { base.add(app_sz as usize - 2).cast::<u16>().read_volatile() }
        } else {
            0xFFFF
        };
        self.frame.len = InfoData::SIZE;
        self.frame.data.info = InfoData {
            capacity,
            erase_size: S::ERASE_SIZE as u16,
            boot_version: crate::tinyboot_version(),
            app_version: app_ver,
            mode: 0,
            boot_baud: self.platform.boot_meta.baud(),
            compat: crate::tinyboot_compat(),
            max_payload: P as u16,
        };
    }

    #[inline(always)]
    fn cmd_verify(&mut self, addr: u32, capacity: u32, state: BootState) {
        if state != BootState::Updating {
            self.frame.status = Status::Unsupported;
            return;
        }

        let app_size = addr;
        let sz = app_size as usize;
        if sz == 0 || sz > capacity as usize {
            self.frame.status = Status::AddrOutOfBounds;
            return;
        }

        let key = crate::tinyboot_compat();
        if key != COMPAT_UNSET {
            // The image tail starts word-aligned, so a tagged image ends 2
            // bytes past a word with its key just before the version.
            let base = self.platform.storage.as_slice().as_ptr();
            // Wraps above capacity when sz < 6.
            let at = sz.wrapping_sub(6);
            // SAFETY: at < capacity and word-aligned.
            if at & 3 != 0
                || at >= capacity as usize
                || unsafe { base.add(at).cast::<u32>().read_volatile() } != key
            {
                self.frame.status = Status::Incompatible;
                return;
            }
        }

        // SAFETY: sz bounded against capacity above.
        let crc = crc16(CRC_INIT, unsafe {
            self.platform.storage.as_slice().get_unchecked(..sz)
        });
        self.frame.len = 2;
        self.frame.data.verify = VerifyData { crc };
        if self
            .platform
            .boot_meta
            .refresh(crc, BootState::Validating, app_size)
            .is_err()
        {
            self.frame.status = Status::WriteError;
        }
    }

    #[inline(always)]
    fn cmd_reset(&mut self, addr: u32, flags: ResetFlags) -> ! {
        if flags.contains(ResetFlags::BAUD) && self.platform.boot_meta.set_baud(addr as u8).is_err()
        {
            self.frame.status = Status::WriteError;
        }
        let _ = self.frame.send(&mut self.platform.transport);
        // Flush: a reset cuts off the bytes still in the transmitter.
        let _ = embedded_io::Write::flush(&mut self.platform.transport);
        let mode = if flags.contains(ResetFlags::BOOTLOADER) {
            RunMode::Service
        } else {
            RunMode::HandOff
        };
        self.platform.ctl.set_run_mode(mode);
        self.platform.ctl.reset()
    }

    /// Read a frame, dispatch, send the response. Err only on transport IO;
    /// frame-level errors (bad CRC) are silently skipped. An addressable
    /// device replies only to a `Select` matching it and, while selected,
    /// to other requests; it never answers a frame it cannot read or
    /// another device's reply.
    pub fn dispatch(&mut self) -> Result<(), ReadError> {
        let status = self.frame.read_request(&mut self.platform.transport)?;

        let reply = if A::ADDRESSABLE {
            if status != Status::Ok || self.frame.status != Status::Request {
                false
            } else if self.frame.cmd == Cmd::Select {
                let transport = &mut self.platform.transport;
                addressing::select(&mut self.addressing, &mut self.frame, |n| {
                    transport.wait_bytes(n)
                })
            } else if self.addressing.selected() {
                self.handle_cmd();
                true
            } else {
                false
            }
        } else if status == Status::Request {
            // Another device's reply.
            false
        } else if status != Status::Ok {
            self.frame.len = 0;
            self.frame.status = status;
            true
        } else {
            self.handle_cmd();
            true
        };

        if !reply {
            return Ok(());
        }
        self.frame
            .send(&mut self.platform.transport)
            .map_err(|_| ReadError)?;

        embedded_io::Write::flush(&mut self.platform.transport).map_err(|_| ReadError)
    }

    #[inline(always)]
    fn handle_cmd(&mut self) {
        let data_len = self.frame.len as usize;
        let addr = self.frame.addr();
        let flags = self.frame.flags;
        let capacity = self.platform.storage.capacity() as u32;
        let state = self.platform.boot_meta.boot_state();
        self.frame.len = 0;
        self.frame.status = Status::Ok;

        let cmd = self.frame.cmd;
        if cmd == Cmd::Write {
            // SAFETY: cmd is Write, so flags.write is the active variant.
            self.cmd_write(addr, data_len, unsafe { flags.write }, capacity, state);
        } else if cmd == Cmd::Erase {
            self.cmd_erase(addr, capacity, state);
        } else if cmd == Cmd::Info {
            self.cmd_info(capacity);
        } else if cmd == Cmd::Verify {
            self.cmd_verify(addr, capacity, state);
        } else if A::ADDRESSABLE || cmd == Cmd::Reset {
            // SAFETY: cmd is Reset (an addressable device took Select
            // above), so flags.reset is the active variant.
            let flags = unsafe { flags.reset };
            // A reset to the app skips the bootloader's META check on
            // chips that hand off by run mode, so a half-written image
            // would run and an erased app region would hang the chip.
            if !flags.contains(ResetFlags::BOOTLOADER)
                && (state == BootState::Updating || !self.platform.storage.app_present())
            {
                self.frame.status = Status::Unsupported;
            } else {
                self.cmd_reset(addr, flags);
            }
        } else {
            self.frame.status = Status::Unsupported;
        }
    }
}
