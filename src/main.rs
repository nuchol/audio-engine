use std::thread;
use std::time::Duration;

mod oscillator;
mod adsr;
mod track;
mod synth;
mod processors;
mod engine;

use crate::track::Track;
use crate::synth::{ Synth, Params };
use crate::engine::AudioEngine;

const BLOCK_SIZE: usize = 16;
const MAX_TRACKS: usize = 16;

fn main() {
    let engine = AudioEngine::new(BLOCK_SIZE, MAX_TRACKS);
    let instrument = Synth::new(8, Params::default(), engine.get_sample_rate());
    let track = Track::new(Box::new(instrument), BLOCK_SIZE);

    engine.add_track(Box::new(track));

    engine.note_on(0, 60);
    engine.note_on(0, 64);
    engine.note_on(0, 67);

    thread::sleep(Duration::from_millis(500));

    engine.note_off(0, 60);
    engine.note_off(0, 64);
    engine.note_off(0, 67);

    thread::sleep(Duration::from_millis(500));
}
