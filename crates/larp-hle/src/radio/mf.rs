//! The few calls of Media Foundation the music needs, declared here instead of asked of the
//! `windows` crate: one feature more there gives new names to every function of the crates that use
//! it, and the profile the release builds are optimised with (PGO) no longer knows them.
//!
//! Each number is a method's place in its interface (`mfobjects.h`, `mfreadwrite.h`).
#![allow(non_snake_case, non_upper_case_globals)]

use std::ffi::c_void;

use windows::core::{GUID, HRESULT, IUnknown, Interface, Result};

pub(super) const MF_MT_MAJOR_TYPE: GUID = GUID::from_u128(0x48eba18e_f8c9_4687_bf11_0a74c9f96a8f);
pub(super) const MF_MT_SUBTYPE: GUID = GUID::from_u128(0xf7e34c9a_42e8_4714_b74b_cb29d72c35e5);
pub(super) const MF_MT_AUDIO_NUM_CHANNELS: GUID = GUID::from_u128(0x37e48bf5_645e_4c5b_89de_ada9e29b696a);
pub(super) const MF_MT_AUDIO_SAMPLES_PER_SECOND: GUID = GUID::from_u128(0x5faeeae7_0290_4c31_9e8a_c534f68d9dba);
pub(super) const MF_MT_AUDIO_BITS_PER_SAMPLE: GUID = GUID::from_u128(0xf2deb57f_40fa_4764_aa33_ed4f2d1ff669);
pub(super) const MFMediaType_Audio: GUID = GUID::from_u128(0x73647561_0000_0010_8000_00aa00389b71);
pub(super) const MFAudioFormat_PCM: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);

/// Calls method `$at` of the object.
macro_rules! call {
    ($object:expr, $at:literal, ($($kind:ty),*), $($value:expr),*) => {{
        let this = $object.0.as_raw();
        // SAFETY: a live object, whose method there has this signature, by its interface.
        unsafe {
            let methods = *this.cast::<*const usize>();
            let method: unsafe extern "system" fn(*mut c_void $(, $kind)*) -> HRESULT = std::mem::transmute(*methods.add($at));
            method(this $(, $value)*)
        }
    }};
}

macro_rules! object {
    ($name:ident) => {
        /// Released when dropped.
        pub(super) struct $name(IUnknown);

        impl $name {
            /// # Safety
            /// `raw` is such an object, not null, and its reference is given away.
            pub(super) unsafe fn from_raw(raw: *mut c_void) -> $name {
                // SAFETY: as this function's contract.
                $name(unsafe { IUnknown::from_raw(raw) })
            }

            /// The object of a successful call.
            fn given(raw: *mut c_void) -> Result<$name> {
                if raw.is_null() {
                    // E_POINTER
                    return Err(HRESULT(0x8000_4003_u32 as i32).into());
                }
                // SAFETY: the call gave it, with a reference of ours.
                Ok(unsafe { $name::from_raw(raw) })
            }
        }
    };
}

object!(IMFByteStream);
object!(IMFSourceReader);
object!(IMFMediaType);
object!(IMFSample);
object!(IMFMediaBuffer);

impl IMFByteStream {
    pub(super) fn as_raw(&self) -> *mut c_void {
        self.0.as_raw()
    }
}

impl IMFSourceReader {
    pub(super) fn SetStreamSelection(&self, stream: u32, on: bool) -> Result<()> {
        call!(self, 4, (u32, i32), stream, i32::from(on)).ok()
    }

    pub(super) fn GetCurrentMediaType(&self, stream: u32) -> Result<IMFMediaType> {
        let mut kind = std::ptr::null_mut();
        call!(self, 6, (u32, *mut *mut c_void), stream, &mut kind).ok()?;
        IMFMediaType::given(kind)
    }

    pub(super) fn SetCurrentMediaType(&self, stream: u32, kind: &IMFMediaType) -> Result<()> {
        call!(self, 7, (u32, *const u32, *mut c_void), stream, std::ptr::null(), kind.0.as_raw()).ok()
    }

    /// The next piece of `stream`, none between two, and its flags.
    pub(super) fn ReadSample(&self, stream: u32) -> Result<(u32, Option<IMFSample>)> {
        let (mut flags, mut sample) = (0u32, std::ptr::null_mut());
        call!(
            self,
            9,
            (u32, u32, *mut u32, *mut u32, *mut i64, *mut *mut c_void),
            stream,
            0,
            std::ptr::null_mut(),
            &mut flags,
            std::ptr::null_mut(),
            &mut sample
        )
        .ok()?;
        Ok((flags, IMFSample::given(sample).ok()))
    }
}

impl IMFMediaType {
    pub(super) fn GetUINT32(&self, key: &GUID) -> Result<u32> {
        let mut value = 0;
        call!(self, 7, (*const GUID, *mut u32), key, &mut value).ok().map(|()| value)
    }

    pub(super) fn SetUINT32(&self, key: &GUID, value: u32) -> Result<()> {
        call!(self, 21, (*const GUID, u32), key, value).ok()
    }

    pub(super) fn SetGUID(&self, key: &GUID, value: &GUID) -> Result<()> {
        call!(self, 24, (*const GUID, *const GUID), key, value).ok()
    }
}

impl IMFSample {
    pub(super) fn ConvertToContiguousBuffer(&self) -> Result<IMFMediaBuffer> {
        let mut buffer = std::ptr::null_mut();
        call!(self, 41, (*mut *mut c_void), &mut buffer).ok()?;
        IMFMediaBuffer::given(buffer)
    }
}

impl IMFMediaBuffer {
    /// Its bytes, given to `read`.
    pub(super) fn read(&self, read: impl FnOnce(&[u8])) -> Result<()> {
        let (mut at, mut len) = (std::ptr::null_mut::<u8>(), 0u32);
        call!(self, 3, (*mut *mut u8, *mut u32, *mut u32), &mut at, std::ptr::null_mut(), &mut len).ok()?;
        if !at.is_null() {
            // SAFETY: the buffer is locked until below, `len` bytes long.
            read(unsafe { std::slice::from_raw_parts(at, len as usize) });
        }
        call!(self, 4, (),).ok()
    }
}
