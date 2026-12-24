//! What travels between modules besides audio. 32 bytes, the same on every side.

/// What happens.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum What {
    /// Nothing (also: something newer than this version knows).
    #[default]
    Nothing,
    /// A note begins. Its velocity, 0 to 1.
    On(f32),
    /// A note ends. Release velocity, 0 to 1.
    Off(f32),
    /// Pressure on one note, 0 to 1.
    Pressure(f32),
    /// A parameter of the receiver, by the number it has in the receiver's list, and its value.
    Param(u32, f32),
    /// Pitch bend in semitones.
    Bend(f32),
    /// A MIDI message for a port of the device, packed as `status << 16 | data1 << 8 | data2`.
    Midi(u32),
    /// All notes of the track end now.
    Quiet,
}

/// Something that happens on an exact sample.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Event {
    /// The sample, counted from the start of the period.
    pub frame: u32,
    /// The event port.
    pub port: u8,
    /// MIDI channel, 0 to 15.
    pub channel: u8,
    /// The track it comes from.
    pub track: u16,
    /// MIDI key.
    pub key: u8,
    /// Tells notes of the same key apart. A note's end and pressure carry the number its start had.
    pub note: u32,
    /// What happens.
    pub what: What,
}

impl Event {
    pub(crate) fn pack(&self) -> [u32; 8] {
        let (kind, a, b) = match self.what {
            What::Nothing => (0, 0, 0),
            What::On(v) => (1, v.to_bits(), 0),
            What::Off(v) => (2, v.to_bits(), 0),
            What::Pressure(v) => (3, v.to_bits(), 0),
            What::Param(p, v) => (4, v.to_bits(), p),
            What::Bend(v) => (5, v.to_bits(), 0),
            What::Midi(m) => (6, m, 0),
            What::Quiet => (7, 0, 0),
        };
        [self.frame, kind | (self.port as u32) << 16 | (self.channel as u32) << 24, self.track as u32 | (self.key as u32) << 16, self.note, a, b, 0, 0]
    }
    pub(crate) fn unpack(w: [u32; 8]) -> Event {
        let v = f32::from_bits(w[4]);
        let what = match w[1] as u16 {
            1 => What::On(v),
            2 => What::Off(v),
            3 => What::Pressure(v),
            4 => What::Param(w[5], v),
            5 => What::Bend(v),
            6 => What::Midi(w[4]),
            7 => What::Quiet,
            _ => What::Nothing,
        };
        Event { frame: w[0], port: (w[1] >> 16) as u8, channel: (w[1] >> 24) as u8, track: w[2] as u16, key: (w[2] >> 16) as u8, note: w[3], what }
    }
    /// The order within a period: by sample; on the same sample ends first, then changes, then starts.
    pub fn order(&self) -> (u32, u8) {
        (self.frame, match self.what { What::Off(_) | What::Quiet => 0, What::On(_) => 2, _ => 1 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn there_and_back() {
        for what in [What::On(0.5), What::Off(0.0), What::Pressure(1.0), What::Param(70_000, -2.5), What::Bend(-12.0), What::Midi(0x903C64), What::Quiet, What::Nothing] {
            let e = Event { frame: 1000, port: 7, channel: 15, track: 65_535, key: 127, note: u32::MAX, what };
            assert_eq!(Event::unpack(e.pack()), e);
        }
    }
}
