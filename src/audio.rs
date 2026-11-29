//! One shared output device for the soundtrack and short combat cues.
use crate::{
    camera::{self, MapView},
    game::{CombatSound, SoundCue},
    view::{self, ViewState},
};
use bevy::{ecs::system::NonSendMarker, prelude::*};
use rodio::{
    Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source, buffer::SamplesBuffer,
    decoder::LoopedDecoder,
};
use std::{fs::File, io::BufReader, path::PathBuf, time::Duration};

pub const TRACK: &str = "audio/music/bards_tale.wav";
const VOLUME: f32 = 0.22;
const FADE_IN: Duration = Duration::from_secs(2);
type MusicSource = LoopedDecoder<BufReader<File>>;
const EFFECT_PATHS: [&str; 2] = ["audio/effects/arrow.wav", "audio/effects/sword.wav"];
const MAX_VOICES: usize = 4;

#[derive(Resource, Default)]
pub struct GameAudio {
    pub music_loaded: bool,
    pub music_muted: bool,
    pub effects_loaded: bool,
    playback: Option<Playback>,
    clips: [Option<SamplesBuffer>; 2],
    cooldowns: [f32; 2],
    revision: u64,
}

#[derive(Resource, Default)]
pub struct PendingSounds(pub Vec<SoundCue>);

struct Playback {
    music: Option<Player>,
    voices: Vec<Player>,
    // Keep the device alive until the app exits; dropping it stops all playback.
    device: MixerDeviceSink,
}

fn asset_path(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join(path)
}

fn load_loop() -> Result<MusicSource, String> {
    let file = File::open(asset_path(TRACK)).map_err(|error| format!("{TRACK}: {error}"))?;
    Decoder::new_looped(BufReader::new(file)).map_err(|error| format!("{TRACK}: {error}"))
}

fn load_effect(path: &str) -> Result<SamplesBuffer, String> {
    let file = File::open(asset_path(path)).map_err(|error| format!("{path}: {error}"))?;
    let decoder = Decoder::try_from(file).map_err(|error| format!("{path}: {error}"))?;
    let channels = decoder.channels();
    let rate = decoder.sample_rate();
    let samples: Vec<_> = decoder.collect();
    if samples.is_empty() || samples.iter().any(|sample| !sample.is_finite()) {
        return Err(format!("{path}: invalid or empty audio"));
    }
    // Decode once; every voice cheaply clones the buffer's shared samples.
    Ok(SamplesBuffer::new(channels, rate, samples))
}

pub fn setup(mut commands: Commands, opts: Res<crate::RunOptions>, _: NonSendMarker) {
    let source = load_loop()
        .inspect_err(|error| warn!("Background music could not load: {error}"))
        .ok();
    let clips = EFFECT_PATHS.map(|path| {
        load_effect(path)
            .inspect_err(|error| warn!("Sound could not load: {error}"))
            .ok()
    });
    let mut audio = GameAudio {
        music_loaded: source.is_some(),
        effects_loaded: clips.iter().all(Option::is_some),
        clips,
        ..default()
    };
    // Offscreen verification decodes the actual assets without requiring a device.
    if !opts.headless {
        match DeviceSinkBuilder::open_default_sink() {
            Ok(mut device) => {
                device.log_on_drop(false);
                let music = source.map(|source| {
                    let player = Player::connect_new(device.mixer());
                    player.set_volume(VOLUME);
                    // Fade once, outside the repeating decoder.
                    player.append(source.fade_in(FADE_IN));
                    info!("Background music playing: {TRACK}");
                    player
                });
                audio.playback = Some(Playback {
                    music,
                    voices: Vec::new(),
                    device,
                });
            }
            Err(error) => warn!("Audio output unavailable: {error}"),
        }
    }
    commands.insert_resource(audio);
}

pub fn control(keys: Res<ButtonInput<KeyCode>>, mut audio: ResMut<GameAudio>) {
    if keys.just_pressed(KeyCode::KeyM) {
        audio.music_muted = !audio.music_muted;
        if let Some(player) = audio
            .playback
            .as_ref()
            .and_then(|playback| playback.music.as_ref())
        {
            player.set_volume(if audio.music_muted { 0. } else { VOLUME });
        }
    }
}

pub fn play_combat(
    time: Res<Time<Real>>,
    view: Res<ViewState>,
    map: Res<MapView>,
    window: Single<&Window, With<bevy::window::PrimaryWindow>>,
    mut pending: ResMut<PendingSounds>,
    mut audio: ResMut<GameAudio>,
) {
    if audio.revision != view.revision {
        if let Some(playback) = &mut audio.playback {
            for voice in playback.voices.drain(..) {
                voice.stop();
            }
        }
        audio.cooldowns = [0.; 2];
        audio.revision = view.revision;
    }
    if let Some(playback) = &mut audio.playback {
        playback.voices.retain(|voice| !voice.empty());
    }
    for cooldown in &mut audio.cooldowns {
        *cooldown = (*cooldown - time.delta_secs()).max(0.);
    }
    // Prefer nearby action when many units attack on the same simulation frame.
    pending.0.sort_by(|a, b| {
        view::iso(a.pos)
            .distance_squared(map.center)
            .total_cmp(&view::iso(b.pos).distance_squared(map.center))
    });
    let half_view = camera::hud_size(window.size()) * map.scale * 0.5;
    for cue in pending.0.drain(..) {
        if view.paused {
            continue;
        }
        let index = match cue.kind {
            CombatSound::Arrow => 0,
            CombatSound::Sword => 1,
        };
        let edge = ((view::iso(cue.pos) - map.center) / half_view)
            .abs()
            .max_element();
        let gain = (1. - ((edge - 0.5) / 0.65).clamp(0., 1.)).powi(2);
        if gain <= 0. || audio.cooldowns[index] > 0. {
            continue;
        }
        let Some(clip) = audio.clips[index].clone() else {
            continue;
        };
        if let Some(playback) = &mut audio.playback {
            if playback.voices.len() >= MAX_VOICES {
                continue;
            }
            let voice = Player::connect_new(playback.device.mixer());
            let base = if index == 0 { 0.32 } else { 0.38 };
            voice.set_volume(base * gain / (1. + playback.voices.len() as f32).sqrt());
            voice.append(clip);
            playback.voices.push(voice);
            audio.cooldowns[index] = 0.075;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supplied_music_decodes_and_repeats_without_missing_samples() {
        let decoder = Decoder::try_from(File::open(asset_path(TRACK)).unwrap()).unwrap();
        let rate = decoder.sample_rate().get();
        let channels = decoder.channels().get();
        assert_eq!(rate, 44_100);
        assert_eq!(channels, 2);
        let samples: Vec<_> = decoder.collect();
        let seconds = samples.len() as f32 / rate as f32 / channels as f32;
        assert!((57. ..59.).contains(&seconds));
        assert!(samples.iter().all(|sample| sample.is_finite()));
        assert!(samples.iter().any(|sample| sample.abs() > 0.01));

        let mut looping = load_loop().unwrap();
        for sample in &samples {
            assert_eq!(looping.next(), Some(*sample));
        }
        // Cross the real 58-second loop boundary, rather than only its header.
        let second_start: Vec<_> = looping.take(4096).collect();
        assert_eq!(second_start, samples[..4096]);
    }

    #[test]
    fn both_supplied_effects_decode_to_short_non_silent_clips() {
        for path in EFFECT_PATHS {
            let mut clip = load_effect(path).unwrap();
            assert!((0.1..2.).contains(&clip.total_duration().unwrap().as_secs_f32()));
            assert!(
                clip.clone().any(|sample| sample.abs() > 0.01),
                "{path} must contain audible samples"
            );
            assert!(clip.all(|sample| sample.is_finite() && sample.abs() <= 1.));
        }
    }
}
