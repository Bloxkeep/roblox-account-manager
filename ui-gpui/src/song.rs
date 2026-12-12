//! A song played from a file on Media Foundation's media engine (the Recap's music, a profile's song). Windows' older
//! player (MCI's "mpegvideo") went through DirectShow, which hands the decoding to whatever filters a PC has installed:
//! where LAV Filters are (K-Lite, MPC-HC) its icon came up in the notification area while the song played. Media
//! Foundation decodes MP3 and WAV with Windows' own decoders, the same on every PC.

/// One song, loaded and ready to play; it stops when dropped.
pub struct Song {
    #[cfg(all(windows, any(feature = "core", feature = "shot")))]
    engine: windows::Win32::Media::MediaFoundation::IMFMediaEngine,
}

#[cfg(all(windows, any(feature = "core", feature = "shot")))]
mod imp {
    use super::Song;
    use windows::Win32::Media::MediaFoundation::{
        CLSID_MFMediaEngineClassFactory, IMFAttributes, IMFMediaEngineClassFactory, IMFMediaEngineNotify, IMFMediaEngineNotify_Impl,
        MF_MEDIA_ENGINE_AUDIOONLY, MF_MEDIA_ENGINE_CALLBACK, MFCreateAttributes,
    };
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx};
    use windows::core::{BSTR, implement};

    /// The engine has to be given someone to tell of its events; the song's state is read from the engine itself.
    #[implement(IMFMediaEngineNotify)]
    struct Told;
    impl IMFMediaEngineNotify_Impl for Told_Impl {
        fn EventNotify(&self, _: u32, _: usize, _: u32) -> windows::core::Result<()> {
            Ok(())
        }
    }

    impl Song {
        /// `file` loaded, not yet playing (it starts as soon as it is loaded once `play` is asked). None where Media
        /// Foundation can't be had (Windows N without its media pack).
        pub fn open(file: &str) -> Option<Song> {
            if !crate::video::mf_started() {
                return None;
            }
            // SAFETY: plain calls into Windows; COM is joined on this thread first (S_FALSE or RPC_E_CHANGED_MODE where
            // the thread is in one already, which is fine: the engine works in either kind of apartment).
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let factory: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER).ok()?;
                let mut attributes: Option<IMFAttributes> = None;
                MFCreateAttributes(&mut attributes, 1).ok()?;
                let attributes = attributes?;
                let told: IMFMediaEngineNotify = Told.into();
                attributes.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &told).ok()?;
                let engine = factory.CreateInstance(MF_MEDIA_ENGINE_AUDIOONLY.0 as u32, &attributes).ok()?;
                engine.SetSource(&BSTR::from(file)).ok()?;
                Some(Song { engine })
            }
        }

        /// Plays from where it is (from the start the first time).
        pub fn play(&self) -> bool {
            // SAFETY: a call on the engine this Song holds.
            unsafe { self.engine.Play().is_ok() }
        }

        pub fn pause(&self) -> bool {
            // SAFETY: as above.
            unsafe { self.engine.Pause().is_ok() }
        }

        /// Plays it over and over.
        pub fn set_loop(&self, on: bool) {
            // SAFETY: as above.
            let _ = unsafe { self.engine.SetLoop(on) };
        }

        /// How loud, 0 to 1.
        pub fn set_volume(&self, level: f32) {
            // SAFETY: as above.
            let _ = unsafe { self.engine.SetVolume(level.clamp(0., 1.) as f64) };
        }

        /// To `ms` from the start.
        pub fn seek(&self, ms: u64) {
            // SAFETY: as above.
            let _ = unsafe { self.engine.SetCurrentTime(ms as f64 / 1000.) };
        }

        /// Where it is now, in ms.
        pub fn position(&self) -> u64 {
            // SAFETY: as above.
            let at = unsafe { self.engine.GetCurrentTime() };
            if at.is_finite() && at > 0. { (at * 1000.) as u64 } else { 0 }
        }

        /// Played to its end (a looping song never is).
        pub fn ended(&self) -> bool {
            // SAFETY: as above.
            unsafe { self.engine.IsEnded().as_bool() }
        }

        /// The file couldn't be read or played.
        pub fn failed(&self) -> bool {
            // SAFETY: as above. GetError gives an error object only after one happened.
            unsafe { self.engine.GetError().is_ok() }
        }
    }

    impl Drop for Song {
        fn drop(&mut self) {
            // SAFETY: the engine's own way to let go of the file and its threads; nothing is called on it after.
            let _ = unsafe { self.engine.Shutdown() };
        }
    }
}

#[cfg(not(all(windows, any(feature = "core", feature = "shot"))))]
impl Song {
    pub fn open(_: &str) -> Option<Song> { None }
    pub fn play(&self) -> bool { false }
    pub fn pause(&self) -> bool { false }
    pub fn set_loop(&self, _: bool) {}
    pub fn set_volume(&self, _: f32) {}
    pub fn seek(&self, _: u64) {}
    pub fn position(&self) -> u64 { 0 }
    pub fn ended(&self) -> bool { false }
    pub fn failed(&self) -> bool { false }
}
