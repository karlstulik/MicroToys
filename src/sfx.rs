//! Car sound effects. Everything is synthesised at start-up into in-memory WAV files, so the game
//! needs no audio assets.

use bevy::audio::{AudioSinkPlayback, Volume};
use bevy::prelude::*;
use std::f32::consts::TAU;
use std::sync::Arc;

const RATE: u32 = 22_050;

/// One-off sounds the game logic asks for.
#[derive(Clone, Copy)]
pub enum Sfx {
    /// Car-to-car bump; strength roughly 0..=3+. `vol` is the loudness from distance to the player.
    Crash {
        strength: f32,
        vol: f32,
    },
    Nitro {
        vol: f32,
    },
    Land {
        vol: f32,
    },
}

#[derive(Resource)]
pub struct Sounds {
    engines: [Handle<AudioSource>; 4],
    splash: Handle<AudioSource>,
    crash: Handle<AudioSource>,
    nitro: Handle<AudioSource>,
    land: Handle<AudioSource>,
}

/// The looping engine of car `0`.
#[derive(Component)]
pub struct Engine(pub usize);

/// The looping splash of car `0`, audible only while it is in a puddle.
#[derive(Component)]
pub struct Puddle(pub usize);

fn wav(samples: &[f32]) -> AudioSource {
    let mut b = Vec::with_capacity(44 + samples.len() * 2);
    let data_len = (samples.len() * 2) as u32;
    b.extend(b"RIFF");
    b.extend((36 + data_len).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes()); // PCM
    b.extend(1u16.to_le_bytes()); // mono
    b.extend(RATE.to_le_bytes());
    b.extend((RATE * 2).to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(data_len.to_le_bytes());
    for s in samples {
        b.extend(((s.clamp(-1.0, 1.0) * 32000.0) as i16).to_le_bytes());
    }
    AudioSource {
        bytes: Arc::from(b),
    }
}

struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

/// Engine character: firing rate (Hz) at normal speed, per-cylinder loudness pattern (repeats),
/// how fast the harmonics die away, extra half-rate rumble, and intake/exhaust noise.
struct Voice {
    fire: f32,
    pattern: &'static [f32],
    rolloff: f32,
    rumble: f32,
    noise: f32,
}

/// Four different engines: a hatchback four-pot, a lumpy V8, a screaming high-revver, a rasping two-stroke.
const VOICES: [Voice; 4] = [
    Voice {
        fire: 48.0,
        pattern: &[1.0, 0.92, 0.97, 0.9],
        rolloff: 1.3,
        rumble: 0.25,
        noise: 0.10,
    },
    Voice {
        fire: 34.0,
        pattern: &[1.0, 0.65, 0.85, 0.55, 0.95, 0.6, 0.8, 0.7],
        rolloff: 1.0,
        rumble: 0.6,
        noise: 0.14,
    },
    Voice {
        fire: 105.0,
        pattern: &[1.0, 1.0, 0.98, 1.0, 1.0, 0.97],
        rolloff: 0.7,
        rumble: 0.0,
        noise: 0.08,
    },
    Voice {
        fire: 72.0,
        pattern: &[1.0, 0.8],
        rolloff: 0.55,
        rumble: 0.1,
        noise: 0.28,
    },
];

/// A looping engine note built from firing pulses. Whole firing cycles fit the loop, so it repeats cleanly.
fn engine(v: &Voice, seed: u32) -> AudioSource {
    let secs = 0.6;
    let plen = v.pattern.len();
    let groups = ((v.fire * secs) / plen as f32).round().max(1.0) as usize;
    let cycles = groups * plen;
    let n = (cycles as f32 / v.fire * RATE as f32) as usize;
    let mut rng = Noise(seed);
    let mut lp = 0.0;
    let mut s: Vec<f32> = (0..n)
        .map(|i| {
            let c = i as f32 / n as f32 * cycles as f32;
            let (idx, ph) = (c as usize % plen, c.fract());
            let amp = v.pattern[idx];
            let mut pulse = 0.0;
            for k in 1..=14 {
                let k = k as f32;
                pulse += (TAU * k * ph + 0.6 * k.sqrt()).sin() / k.powf(v.rolloff);
            }
            let sub = (TAU * c / plen as f32).sin() + 0.5 * (TAU * c / plen as f32 * 2.0).sin();
            lp += (rng.next() - lp) * 0.3;
            let rasp = lp * v.noise * 6.0 * (1.0 - ph).powi(2);
            (pulse * 0.28 * amp + sub * v.rumble * 0.3 + rasp) * 0.5
        })
        .collect();
    // Cross-fade the seam so the random noise does not click when the loop restarts.
    let f = 200.min(n / 4);
    for i in 0..f {
        let t = i as f32 / f as f32;
        let tail = s[n - f + i];
        s[i] = s[i] * t + tail * (1.0 - t);
    }
    s.truncate(n - f);
    wav(&s)
}

/// Wet swishing for driving through a puddle: band-passed noise with a slow burble.
fn splash() -> AudioSource {
    let mut rng = Noise(0xC0FF_EE11);
    let n = RATE as usize / 2;
    let (mut a, mut b) = (0.0, 0.0);
    let mut s: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let x = rng.next();
            a += (x - a) * 0.5;
            b += (a - b) * 0.12;
            let band = a - b;
            let burble = 0.6 + 0.4 * (TAU * 6.0 * t).sin() * (TAU * 11.0 * t).cos();
            band * burble * 1.2
        })
        .collect();
    let f = 300.min(n / 4);
    for i in 0..f {
        let t = i as f32 / f as f32;
        let tail = s[n - f + i];
        s[i] = s[i] * t + tail * (1.0 - t);
    }
    s.truncate(n - f);
    wav(&s)
}

/// Crunchy plastic thump: noise plus a falling low tone.
fn crash() -> AudioSource {
    let mut rng = Noise(0x1234_5678);
    let n = (RATE as f32 * 0.3) as usize;
    let mut lp = 0.0;
    let s: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            lp += (rng.next() - lp) * 0.35;
            let thump = (TAU * (110.0 - 220.0 * t).max(40.0) * t).sin();
            (lp * 0.7 + thump * 0.8) * (-t * 14.0).exp()
        })
        .collect();
    wav(&s)
}

/// A pure gas-release hiss: high-passed white noise, no tone.
fn nitro() -> AudioSource {
    let mut rng = Noise(0x9E37_79B9);
    let n = (RATE as f32 * 0.9) as usize;
    let mut lp = 0.0;
    let s: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let x = rng.next();
            lp += (x - lp) * 0.25;
            let env = (t * 20.0).min(1.0) * (1.0 - t).powf(0.5);
            (x - lp) * env * 0.9
        })
        .collect();
    wav(&s)
}

/// A soft low thud for touching down after a jump.
fn land() -> AudioSource {
    let n = (RATE as f32 * 0.22) as usize;
    let s: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            (TAU * (70.0 - 120.0 * t).max(35.0) * t).sin() * (-t * 18.0).exp() * 0.9
        })
        .collect();
    wav(&s)
}

pub fn setup(mut commands: Commands, mut sources: ResMut<Assets<AudioSource>>, cars: usize) {
    let sounds = Sounds {
        splash: sources.add(splash()),
        engines: std::array::from_fn(|i| {
            sources.add(engine(&VOICES[i], 0x51ED_270B ^ (i as u32 * 7919 + 1)))
        }),
        crash: sources.add(crash()),
        nitro: sources.add(nitro()),
        land: sources.add(land()),
    };
    for i in 0..cars {
        commands.spawn((
            Engine(i),
            AudioPlayer::new(sounds.engines[i % 4].clone()),
            PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
        ));
        commands.spawn((
            Puddle(i),
            AudioPlayer::new(sounds.splash.clone()),
            PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
        ));
    }
    commands.insert_resource(sounds);
}

/// Play the one-shots queued by the game.
pub fn play(commands: &mut Commands, sounds: &Sounds, events: Vec<Sfx>, master: f32) {
    for e in events {
        let (src, vol, speed) = match e {
            Sfx::Crash { strength, vol } => (
                &sounds.crash,
                (0.05 + 0.06 * strength).min(0.2) * vol,
                0.9 + 0.1 * strength.min(2.0),
            ),
            // Squared so a boost across the track is nearly inaudible.
            Sfx::Nitro { vol } => (&sounds.nitro, 0.25 * vol * vol, 1.0),
            Sfx::Land { vol } => (&sounds.land, 0.7 * vol, 1.0),
        };
        let vol = vol * master;
        if vol > 0.01 {
            commands.spawn((
                AudioPlayer::new(src.clone()),
                PlaybackSettings::DESPAWN
                    .with_volume(Volume::Linear(vol))
                    .with_speed(speed),
            ));
        }
    }
}

/// Engine pitch and loudness follow each car's speed (nitro only adds the hiss, not engine pitch).
pub fn set_engine(sink: &mut AudioSink, speed_frac: f32, loudness: f32) {
    let pitch = 0.75 + 1.5 * speed_frac.clamp(0.0, 1.5);
    sink.set_speed(pitch);
    sink.set_volume(Volume::Linear(loudness));
}

pub fn set_splash(sink: &mut AudioSink, speed_frac: f32, loudness: f32) {
    sink.set_speed(0.8 + 0.5 * speed_frac.clamp(0.0, 1.5));
    sink.set_volume(Volume::Linear(loudness));
}

use bevy::audio::AudioSink;
