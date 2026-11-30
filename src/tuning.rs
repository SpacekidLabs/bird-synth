//! MTS-ESP client ownership. Registration belongs outside the audio callback;
//! queries use the SDK's shared tuning tables without allocating or locking.
use std::{
    ffi::{c_char, c_void},
    ptr::NonNull,
};

pub(crate) trait TuningSource: Send {
    fn frequency(&mut self, note: u8, channel: u8) -> f64;
    fn should_filter(&mut self, note: u8, channel: u8) -> bool;
    fn connected(&mut self) -> bool;
}

extern "C" {
    fn MTS_RegisterClient() -> *mut c_void;
    fn MTS_DeregisterClient(client: *mut c_void);
    fn MTS_NoteToFrequency(client: *mut c_void, note: c_char, channel: i8) -> f64;
    fn MTS_ShouldFilterNote(client: *mut c_void, note: c_char, channel: i8) -> bool;
    fn MTS_HasMaster(client: *mut c_void) -> bool;
}

pub(crate) struct MtsClient(NonNull<c_void>);

// The client has no thread affinity. Ownership moves into the audio callback;
// all queries require exclusive access and the pointer is never shared with UI.
unsafe impl Send for MtsClient {}

impl MtsClient {
    pub(crate) fn new() -> Option<Self> {
        // SAFETY: SDK constructor returns an owned opaque client.
        NonNull::new(unsafe { MTS_RegisterClient() }).map(Self)
    }
}

impl TuningSource for MtsClient {
    fn frequency(&mut self, note: u8, channel: u8) -> f64 {
        // SAFETY: live, exclusively owned client; engine validates MIDI bounds.
        unsafe { MTS_NoteToFrequency(self.0.as_ptr(), note as c_char, channel as i8) }
    }
    fn should_filter(&mut self, note: u8, channel: u8) -> bool {
        // SAFETY: same ownership and MIDI bounds as frequency().
        unsafe { MTS_ShouldFilterNote(self.0.as_ptr(), note as c_char, channel as i8) }
    }
    fn connected(&mut self) -> bool {
        // SAFETY: live client, accessed only by its owner.
        unsafe { MTS_HasMaster(self.0.as_ptr()) }
    }
}

impl Drop for MtsClient {
    fn drop(&mut self) {
        // SAFETY: this is the sole owner and deregistration happens exactly once.
        unsafe { MTS_DeregisterClient(self.0.as_ptr()) }
    }
}

/// The pitches of one channel of the master's tuning.
pub(crate) struct Scale {
    table: [f32; 128],
    /// Ascending octaves (log2 of Hz).
    pitches: [f32; 128],
    count: usize,
}
impl Scale {
    pub(crate) const EMPTY: Self = Self {
        table: [0.; 128],
        pitches: [0.; 128],
        count: 0,
    };
    pub(crate) fn clear(&mut self) {
        self.count = 0;
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.count == 0
    }
    /// Neither allocates nor locks. Unmapped notes are left out.
    pub(crate) fn read(&mut self, tuning: &mut dyn TuningSource, channel: u8) {
        let mut table = [0.; 128];
        for (note, hz) in table.iter_mut().enumerate() {
            let note = note as u8;
            if !tuning.should_filter(note, channel) {
                *hz = valid_frequency(tuning.frequency(note, channel), note);
            }
        }
        if table == self.table && self.count > 0 {
            return;
        }
        self.table = table;
        self.count = 0;
        for hz in table.into_iter().filter(|hz| *hz > 0.) {
            self.pitches[self.count] = hz.log2();
            self.count += 1;
        }
        self.pitches[..self.count].sort_unstable_by(f32::total_cmp);
    }
    /// The nearest pitch, or the pitch itself outside the scale's range.
    pub(crate) fn nearest(&self, pitch: f32) -> f32 {
        let pitches = &self.pitches[..self.count];
        let above = pitches.partition_point(|p| *p < pitch);
        if above == 0 || above == pitches.len() {
            return pitch;
        }
        let (low, high) = (pitches[above - 1], pitches[above]);
        if pitch - low < high - pitch {
            low
        } else {
            high
        }
    }
}
/// How far a body's partials move toward a scale.
#[derive(Clone, Copy)]
pub(crate) struct Snap<'a> {
    pub(crate) scale: &'a Scale,
    pub(crate) amount: f32,
    /// The body's unmodulated pitch in octaves, so that bends don't change the choice.
    pub(crate) pitch: f32,
}
impl Snap<'_> {
    /// Factor to a partial's frequency.
    pub(crate) fn factor(&self, ratio: f32) -> f32 {
        let partial = self.pitch + ratio.log2();
        ((self.scale.nearest(partial) - partial) * self.amount).exp2()
    }
}

pub(crate) fn equal_temperament(note: u8) -> f32 {
    440. * 2_f32.powf((note as f32 - 69.) / 12.)
}

pub(crate) fn valid_frequency(frequency: f64, note: u8) -> f32 {
    let frequency = frequency as f32;
    if frequency.is_finite() && frequency > 0. {
        frequency
    } else {
        equal_temperament(note)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_master_frequencies_fall_back() {
        for frequency in [f64::NAN, f64::INFINITY, -1., 0., f64::MAX] {
            assert_eq!(valid_frequency(frequency, 69), 440.);
        }
        assert_eq!(valid_frequency(432.123, 69), 432.123_f32);
    }

    #[test]
    fn scale_lookup_leaves_out_unmapped_notes_and_stays_in_range() {
        struct Pentatonic;
        impl TuningSource for Pentatonic {
            fn frequency(&mut self, note: u8, _: u8) -> f64 {
                equal_temperament(note) as f64
            }
            fn should_filter(&mut self, note: u8, _: u8) -> bool {
                ![0, 2, 4, 7, 9].contains(&(note % 12)) || !(24..96).contains(&note)
            }
            fn connected(&mut self) -> bool {
                true
            }
        }
        let mut scale = Scale::EMPTY;
        assert!(scale.is_empty());
        scale.read(&mut Pentatonic, 0);
        let pitch = |note: f32| (440_f32).log2() + (note - 69.) / 12.;
        for (note, nearest) in [
            (61.2, 62.),
            (60.9, 60.),
            (64.4, 64.),
            (65.9, 67.),
            (71.1, 72.),
        ] {
            assert!((scale.nearest(pitch(note)) - pitch(nearest)).abs() < 0.0001);
        }
        for outside in [10., 110.] {
            assert_eq!(scale.nearest(pitch(outside)), pitch(outside));
        }
    }
    #[test]
    fn official_sdk_client_lifecycle_and_queries() {
        // Read-only integration check: does not register or alter a master.
        let mut client = MtsClient::new().expect("MTS client allocation failed");
        for channel in [0, 15] {
            for note in [0, 60, 69, 127] {
                let _ = client.should_filter(note, channel);
                let frequency = client.frequency(note, channel);
                assert!(frequency.is_finite() && frequency > 0.);
            }
        }
    }
}
